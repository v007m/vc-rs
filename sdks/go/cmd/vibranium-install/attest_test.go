package main

import (
	"encoding/hex"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"github.com/sigstore/sigstore-go/pkg/root"
)

// The attestation GitHub holds for v0.4.1's vc-cli-aarch64-apple-darwin.tar.xz, with Sigstore's
// public-good trust root as TUF gave it, so the check runs offline.
const (
	fixtureDigest  = "d050e8d746a334278f5bbbdf46f9096bd1ccea2cea45b1f0fb217c4ee6bb7f45"
	fixtureName    = "vc-cli-aarch64-apple-darwin.tar.xz"
	fixtureVersion = "v0.4.1"
)

func fixture(t *testing.T) (root.TrustedMaterial, [][]byte, []byte) {
	t.Helper()
	trusted, err := root.NewTrustedRootFromPath("testdata/trusted_root.json")
	if err != nil {
		t.Fatal(err)
	}
	bundle, err := os.ReadFile("testdata/v0.4.1-aarch64-apple-darwin.sigstore.json")
	if err != nil {
		t.Fatal(err)
	}
	digest, err := hex.DecodeString(fixtureDigest)
	if err != nil {
		t.Fatal(err)
	}
	return trusted, [][]byte{bundle}, digest
}

func TestAReleaseArchivesAttestationVerifiesForItsOwnTag(t *testing.T) {
	trusted, bundles, digest := fixture(t)
	if err := verifyBundles(trusted, bundles, subject{fixtureName, digest}, fixtureVersion); err != nil {
		t.Fatal(err)
	}
}

func TestAnAttestationForAnotherTagDigestOrNoneIsRefused(t *testing.T) {
	trusted, bundles, digest := fixture(t)
	other := append([]byte(nil), digest...)
	other[0] ^= 1
	good := subject{fixtureName, digest}
	for name, c := range map[string]struct {
		bundles [][]byte
		want    subject
		version string
		says    string
	}{
		"another tag":    {bundles, good, "v0.4.0", `expected SAN value "https://github.com/v007m/vc-rs/.github/workflows/release.yml@refs/tags/v0.4.0"`},
		"another digest": {bundles, subject{fixtureName, other}, fixtureVersion, "artifact digest does not match"},
		"another archive's name": {bundles, subject{"vc-cli-aarch64-unknown-linux-gnu.tar.xz", digest}, fixtureVersion,
			"names no vc-cli-aarch64-unknown-linux-gnu.tar.xz with sha256:d050e8d7"},
		"another file of the archive's digest": {bundles, subject{"vc", digest}, fixtureVersion, "names no vc with sha256:"},
		"none":                                 {nil, good, fixtureVersion, "no attestation"},
		"not a bundle":                         {[][]byte{[]byte(`{"mediaType":"nope"}`)}, good, fixtureVersion, "does not verify"},
	} {
		err := verifyBundles(trusted, c.bundles, c.want, c.version)
		if err == nil || !strings.Contains(err.Error(), c.says) {
			t.Errorf("%s: got %v", name, err)
		}
	}
}

func TestTheTrustRootIsNeverCachedThroughALinkOrAnOpenFolder(t *testing.T) {
	cache, elsewhere := t.TempDir(), t.TempDir()
	if err := os.Symlink(elsewhere, filepath.Join(cache, "vibranium")); err != nil {
		t.Skip("no symbolic links here")
	}
	err := sigstoreCheck(cache)(nil, subject{}, fixtureVersion)
	if err == nil || !strings.Contains(err.Error(), "is a link or not a folder") {
		t.Errorf("got %v", err)
	}
	if entries, _ := os.ReadDir(elsewhere); len(entries) != 0 {
		t.Errorf("TUF wrote through the link: %v", entries)
	}
	open := t.TempDir()
	if err = os.Mkdir(filepath.Join(open, "vibranium"), 0o755); err != nil { //nolint:gosec // the open folder under test
		t.Fatal(err)
	}
	dir, err := cacheFolder(open, "vibranium", "sigstore-tuf")
	if err != nil {
		t.Fatal(err)
	}
	for _, folder := range []string{filepath.Dir(dir), dir} {
		if info, _ := os.Stat(folder); runtime.GOOS != "windows" && info.Mode().Perm() != 0o700 {
			t.Errorf("%s is %v", folder, info.Mode())
		}
	}
}
