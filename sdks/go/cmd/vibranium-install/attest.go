package main

import (
	"encoding/hex"
	"errors"
	"fmt"
	"strings"

	"github.com/sigstore/sigstore-go/pkg/bundle"
	"github.com/sigstore/sigstore-go/pkg/fulcio/certificate"
	"github.com/sigstore/sigstore-go/pkg/root"
	"github.com/sigstore/sigstore-go/pkg/tuf"
	"github.com/sigstore/sigstore-go/pkg/verify"
)

// The signer a release archive's attestation must name (D1910): GitHub Actions' OIDC issuer,
// this repository, and its release workflow run for the installer's own version tag.
const (
	issuer     = "https://token.actions.githubusercontent.com"
	repository = "https://github.com/v007m/vc-rs"
	workflow   = repository + "/.github/workflows/release.yml"
	provenance = "https://slsa.dev/provenance/v1"
)

// signer is the certificate identity of the release workflow run for the tag version.
func signer(version string) (verify.CertificateIdentity, error) {
	ref := "refs/tags/" + version
	san, err := verify.NewSANMatcher(workflow+"@"+ref, "")
	if err != nil {
		return verify.CertificateIdentity{}, err
	}
	iss, err := verify.NewIssuerMatcher(issuer, "")
	if err != nil {
		return verify.CertificateIdentity{}, err
	}
	return verify.NewCertificateIdentity(san, iss, certificate.Extensions{
		SourceRepositoryURI: repository,
		SourceRepositoryRef: ref,
		BuildConfigURI:      workflow + "@" + ref,
		RunnerEnvironment:   "github-hosted",
	})
}

// sigstoreCheck verifies bundles against Sigstore's public-good trust root, which TUF fetches
// and keeps in the cache folder, whose folders are checked as the binary's are first.
func sigstoreCheck(cacheDir string) func([][]byte, subject, string) error {
	return func(bundles [][]byte, want subject, version string) error {
		dir, err := cacheFolder(cacheDir, "vibranium", "sigstore-tuf")
		if err != nil {
			return err
		}
		opts := tuf.DefaultOptions().WithCachePath(dir)
		trusted, err := root.FetchTrustedRootWithOptions(opts)
		if err != nil {
			return fmt.Errorf("cannot fetch Sigstore's trust root: %w", err)
		}
		return verifyBundles(trusted, bundles, want, version)
	}
}

// subject is what an attestation must name: the archive's file name, with its SHA-256 digest.
type subject struct {
	name   string
	digest []byte
}

// verifyBundles passes when one bundle is a SLSA provenance attestation of want, logged in
// Rekor with a signed timestamp, and signed by the release workflow for version.
func verifyBundles(trusted root.TrustedMaterial, bundles [][]byte, want subject, version string) error {
	verifier, err := verify.NewVerifier(trusted, verify.WithSignedCertificateTimestamps(1),
		verify.WithTransparencyLog(1), verify.WithObserverTimestamps(1))
	if err != nil {
		return err
	}
	identity, err := signer(version)
	if err != nil {
		return err
	}
	policy := verify.NewPolicy(verify.WithArtifactDigest("sha256", want.digest), verify.WithCertificateIdentity(identity))
	errs := []error{errors.New("no attestation")}
	for _, raw := range bundles {
		var b bundle.Bundle
		if err = b.UnmarshalJSON(raw); err != nil {
			errs = append(errs, err)
			continue
		}
		result, verr := verifier.Verify(&b, policy)
		switch {
		case verr != nil:
			errs = append(errs, verr)
		case result.Statement == nil || result.Statement.GetPredicateType() != provenance:
			errs = append(errs, errors.New("an attestation is not SLSA build provenance"))
		case !names(result.Statement.GetSubject(), want):
			errs = append(errs, fmt.Errorf("an attestation names no %s with sha256:%x, so it is of another archive of the run",
				want.name, want.digest))
		default:
			return nil
		}
	}
	return fmt.Errorf("its build attestation does not verify as made by %s for %s: %w", workflow, version,
		errors.Join(errs[min(1, len(errs)-1):]...))
}

// namedDigest is an in-toto subject: a file name and its digests by algorithm.
type namedDigest interface {
	GetName() string
	GetDigest() map[string]string
}

// names is whether the statement's subjects include want's file name with want's digest: one
// release run attests every target's archive, so the digest alone would let another target's
// archive, with its own checksums, pass for this one.
func names[S namedDigest](subjects []S, want subject) bool {
	digest := hex.EncodeToString(want.digest)
	for _, s := range subjects {
		if s.GetName() == want.name && strings.EqualFold(s.GetDigest()["sha256"], digest) {
			return true
		}
	}
	return false
}
