package vc

import (
	"errors"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

func TestTheCachedBinaryIsPerVersionAndTarget(t *testing.T) {
	cache := filepath.FromSlash("/home/me/.cache")
	for _, c := range []struct{ version, goos, goarch, want string }{
		{"v0.5.0", "darwin", "arm64", "/home/me/.cache/vibranium/vc/v0.5.0/aarch64-apple-darwin/vc"},
		{"v0.5.0-rc.1", "linux", "amd64", "/home/me/.cache/vibranium/vc/v0.5.0-rc.1/x86_64-unknown-linux-musl/vc"},
		{"v1.2.3", "windows", "arm64", "/home/me/.cache/vibranium/vc/v1.2.3/aarch64-pc-windows-msvc/vc.exe"},
		{"v0.0.0-20270101120000-abcdefabcdef", "linux", "amd64", ""},
		{"(devel)", "linux", "amd64", ""},
		{"v0.5.0/../x", "linux", "amd64", ""},
		{"v0.5.0", "freebsd", "amd64", ""},
	} {
		got := cachedBinary(cache, c.version, c.goos, c.goarch)
		if want := filepath.FromSlash(c.want); got != want {
			t.Errorf("%s %s/%s gave %q, want %q", c.version, c.goos, c.goarch, got, want)
		}
	}
	if got := cachedBinary("", "v0.5.0", "linux", "amd64"); got != "" {
		t.Errorf("no cache folder gave %q", got)
	}
}

func TestVIBRANIUM_BINWinsThenTheInstalledBinary(t *testing.T) {
	cache := t.TempDir()
	lookup := binaryLookup{env: []string{"PATH=/bin"}, version: "v0.5.0", cacheDir: cache}
	_, err := lookup.find()
	var sidecar *SidecarError
	if !errors.As(err, &sidecar) || !strings.Contains(err.Error(), "run `go run "+installer+"@v0.5.0`") ||
		!strings.Contains(err.Error(), "never looks on PATH") {
		t.Fatalf("got %v", err)
	}
	installed := cachedBinary(cache, "v0.5.0", runtime.GOOS, runtime.GOARCH)
	if installed == "" {
		t.Skip("this platform has no release archive")
	}
	if err := os.MkdirAll(filepath.Dir(installed), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(installed, []byte("#!/bin/sh\n"), 0o700); err != nil { //nolint:gosec // a fake binary in a temp folder
		t.Fatal(err)
	}
	if got, err := lookup.find(); err != nil || got != installed {
		t.Errorf("got %q %v", got, err)
	}
	lookup.env = []string{"VIBRANIUM_BIN=/opt/vc"}
	if got, _ := lookup.find(); got != "/opt/vc" {
		t.Errorf("VIBRANIUM_BIN gave %q", got)
	}
}

func TestAnInstalledBinaryIsNeverFoundThroughALinkedFolder(t *testing.T) {
	cache, elsewhere := t.TempDir(), t.TempDir()
	planted := cachedBinary(elsewhere, "v0.5.0", runtime.GOOS, runtime.GOARCH)
	if planted == "" {
		t.Skip("this platform has no release archive")
	}
	if err := os.MkdirAll(filepath.Dir(planted), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(planted, []byte("#!/bin/sh\n"), 0o700); err != nil { //nolint:gosec // a fake binary in a temp folder
		t.Fatal(err)
	}
	if err := os.Symlink(filepath.Join(elsewhere, "vibranium"), filepath.Join(cache, "vibranium")); err != nil {
		t.Skip("no symbolic links here")
	}
	got, err := binaryLookup{version: "v0.5.0", cacheDir: cache}.find()
	var sidecar *SidecarError
	if !errors.As(err, &sidecar) || !strings.Contains(err.Error(), "link") {
		t.Errorf("got %q %v", got, err)
	}
}
