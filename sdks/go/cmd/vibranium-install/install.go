package main

import (
	"context"
	"crypto/sha256"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
)

// The release's home (D1894): the archives and their checksums, and the attestations API.
const (
	releasesURL = "https://github.com/v007m/vc-rs/releases/download"
	apiURL      = "https://api.github.com/repos/v007m/vc-rs"
)

// targets are the release archives' targets by GOOS/GOARCH; Linux gets the static musl build,
// which runs on any distribution. The SDK's vc/binary.go holds the same table.
var targets = map[string]string{
	"darwin/arm64":  "aarch64-apple-darwin",
	"darwin/amd64":  "x86_64-apple-darwin",
	"linux/arm64":   "aarch64-unknown-linux-musl",
	"linux/amd64":   "x86_64-unknown-linux-musl",
	"windows/arm64": "aarch64-pc-windows-msvc",
	"windows/amd64": "x86_64-pc-windows-msvc",
}

// releaseVersion is a vX.Y.Z tag with an optional pre-release of letters, digits and dots, as
// the SDK's is, so no pseudo-version or path reaches a URL or the cache.
var releaseVersion = regexp.MustCompile(`^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.]+)?$`).MatchString

// config is one install: what to install, where from, and how the archive is authenticated.
type config struct {
	version, goos, goarch, cacheDir string
	client                          *http.Client
	releases, api, token            string
	// check verifies the archive's attestations (bundles, JSON) against its name and digest.
	check func(bundles [][]byte, want subject, version string) error
	log   io.Writer
}

// asset is a platform's release archive and the binary in it.
type asset struct{ target, archive, binary string }

func (c config) asset() (asset, error) {
	if !releaseVersion(c.version) {
		return asset{}, fmt.Errorf("this installer is version %q, not a release: run it as `go run "+
			"github.com/v007m/vc-rs/sdks/go/cmd/vibranium-install@vX.Y.Z` with the SDK's version", c.version)
	}
	target, ok := targets[c.goos+"/"+c.goarch]
	if !ok {
		return asset{}, fmt.Errorf("vc has no release for %s/%s; build it from source and set VIBRANIUM_BIN", c.goos, c.goarch)
	}
	if c.goos == "windows" {
		return asset{target, "vc-cli-" + target + ".zip", "vc.exe"}, nil
	}
	return asset{target, "vc-cli-" + target + ".tar.xz", "vc"}, nil
}

// install puts vc in the cache, unless it is there already, and gives its path.
func install(ctx context.Context, c config) (string, error) {
	a, err := c.asset()
	if err != nil {
		return "", err
	}
	if c.cacheDir == "" {
		return "", errors.New("there is no user cache folder (set HOME, or XDG_CACHE_HOME or LocalAppData)")
	}
	dir, err := cacheFolder(c.cacheDir, "vibranium", "vc", c.version, a.target)
	if err != nil {
		return "", err
	}
	dest := filepath.Join(dir, a.binary)
	if installed, lerr := installedAt(dest); installed || lerr != nil {
		return dest, lerr
	}
	binary, err := c.fetchVerified(ctx, a)
	if err != nil {
		return "", err
	}
	return dest, place(dir, a.binary, binary)
}

// fetchVerified downloads the archive, checks it, and gives the binary in it.
func (c config) fetchVerified(ctx context.Context, a asset) ([]byte, error) {
	base := c.releases + "/" + c.version + "/"
	_, _ = fmt.Fprintf(c.log, "downloading %s%s\n", base, a.archive)
	archive, err := c.get(ctx, base+a.archive, maxArchive, nil)
	if err != nil {
		return nil, err
	}
	sum := sha256.Sum256(archive)
	if err = c.checkSums(ctx, base, a.archive, sum[:]); err != nil {
		return nil, err
	}
	bundles, err := c.attestations(ctx, sum[:])
	if err != nil {
		return nil, err
	}
	if err = c.check(bundles, subject{name: a.archive, digest: sum[:]}, c.version); err != nil {
		return nil, fmt.Errorf("refusing %s: %w", a.archive, err)
	}
	return extract(archive, a.archive, a.binary)
}

// installedAt reports whether vc is at dest already; anything there but a regular file is
// refused.
func installedAt(dest string) (bool, error) {
	info, err := os.Lstat(dest)
	if errors.Is(err, fs.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	if !info.Mode().IsRegular() {
		return false, fmt.Errorf("refusing %s: it is not a regular file; remove it and run again", dest)
	}
	return true, nil
}
