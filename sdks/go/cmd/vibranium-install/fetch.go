package main

import (
	"context"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strings"

	"github.com/golang/snappy"
)

// Size limits for what the installer reads from the network.
const (
	maxArchive = 512 << 20
	maxSums    = 1 << 20
	maxAPI     = 32 << 20
)

// httpsOnly refuses a redirect off HTTPS.
func httpsOnly(req *http.Request, via []*http.Request) error {
	if req.URL.Scheme != "https" {
		return fmt.Errorf("refusing a redirect to %s, which is not HTTPS", req.URL.Redacted())
	}
	if len(via) >= 10 {
		return errors.New("too many redirects")
	}
	return nil
}

// get reads a URL, at most limit bytes, with extra headers.
func (c config) get(ctx context.Context, url string, limit int64, header http.Header) ([]byte, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	for key, values := range header {
		req.Header[key] = values
	}
	resp, err := c.client.Do(req)
	if err != nil {
		return nil, err
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return nil, &statusError{url: url, code: resp.StatusCode}
	}
	body, err := io.ReadAll(io.LimitReader(resp.Body, limit+1))
	if err != nil {
		return nil, err
	}
	if int64(len(body)) > limit {
		return nil, fmt.Errorf("%s is over %d bytes", url, limit)
	}
	return body, nil
}

// statusError is a download that did not give 200.
type statusError struct {
	url  string
	code int
}

func (e *statusError) Error() string { return fmt.Sprintf("%s gave HTTP %d", e.url, e.code) }

// checkSums checks the archive's digest against the release's .sha256 beside it and sha256.sum.
func (c config) checkSums(ctx context.Context, base, archive string, digest []byte) error {
	for _, name := range []string{archive + ".sha256", "sha256.sum"} {
		text, err := c.get(ctx, base+name, maxSums, nil)
		if err != nil {
			return err
		}
		if err = matchSum(string(text), archive, digest); err != nil {
			return fmt.Errorf("refusing %s: %s %w", archive, name, err)
		}
	}
	return nil
}

// matchSum checks one checksum file's line for name: `<hex> *<name>` or `<hex>  <name>`.
func matchSum(text, name string, digest []byte) error {
	for line := range strings.Lines(text) {
		fields := strings.Fields(line)
		if len(fields) != 2 || strings.TrimPrefix(fields[1], "*") != name {
			continue
		}
		if !strings.EqualFold(fields[0], hex.EncodeToString(digest)) {
			return fmt.Errorf("gives SHA-256 %s, but the download is %x", fields[0], digest)
		}
		return nil
	}
	return errors.New("does not list it")
}

// attestations are the bundles GitHub holds for the digest.
func (c config) attestations(ctx context.Context, digest []byte) ([][]byte, error) {
	header := http.Header{"Accept": {"application/vnd.github+json"}, "X-Github-Api-Version": {"2022-11-28"}}
	if c.token != "" {
		header.Set("Authorization", "Bearer "+c.token)
	}
	body, err := c.get(ctx, fmt.Sprintf("%s/attestations/sha256:%x", c.api, digest), maxAPI, header)
	var status *statusError
	if errors.As(err, &status) && status.code == http.StatusNotFound {
		return nil, fmt.Errorf("refusing the archive: GitHub has no build attestation for sha256:%x, so the "+
			"release workflow did not build it", digest)
	}
	if err != nil {
		return nil, err
	}
	var answer struct {
		Attestations []attestation `json:"attestations"`
	}
	if err = json.Unmarshal(body, &answer); err != nil {
		return nil, fmt.Errorf("the attestations API's answer does not read: %w", err)
	}
	var bundles [][]byte
	for _, a := range answer.Attestations {
		b, err := c.bundleOf(ctx, a)
		if err != nil {
			return nil, err
		}
		if b != nil {
			bundles = append(bundles, b)
		}
	}
	return bundles, nil
}

// attestation is one entry of the attestations API's answer: the bundle inline, or only where
// it is stored.
type attestation struct {
	Bundle    json.RawMessage `json:"bundle"`
	BundleURL string          `json:"bundle_url"`
}

// bundleOf is an attestation's bundle, fetched when only its URL is given, or nil with neither.
func (c config) bundleOf(ctx context.Context, a attestation) ([]byte, error) {
	switch {
	case len(a.Bundle) > 0 && string(a.Bundle) != "null":
		return a.Bundle, nil
	case a.BundleURL != "":
		return c.storedBundle(ctx, a.BundleURL)
	}
	return nil, nil
}

// storedBundle is a bundle the API gives only a URL for, as `gh attestation` reads it: over
// HTTPS, without the token, snappy-compressed, and at most maxAPI bytes either way.
func (c config) storedBundle(ctx context.Context, rawURL string) ([]byte, error) {
	if u, err := url.Parse(rawURL); err != nil || u.Scheme != "https" {
		return nil, fmt.Errorf("refusing the attestation's bundle_url %q: it is not HTTPS", rawURL)
	}
	compressed, err := c.get(ctx, rawURL, maxAPI, nil)
	if err != nil {
		return nil, err
	}
	if n, lenErr := snappy.DecodedLen(compressed); lenErr != nil || n > maxAPI {
		return nil, fmt.Errorf("the attestation at %s is not a snappy block of at most %d bytes", rawURL, maxAPI)
	}
	bundle, err := snappy.Decode(nil, compressed)
	if err != nil {
		return nil, fmt.Errorf("the attestation at %s does not decompress: %w", rawURL, err)
	}
	return bundle, nil
}
