package vc

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"regexp"
	"runtime"
	"runtime/debug"
	"strings"
)

// modulePath is the SDK's module path, which its version is read under.
const modulePath = "github.com/v007m/vc-rs/sdks/go"

// installer is the command that puts `vc` in the cache (D1894).
const installer = "github.com/v007m/vc-rs/sdks/go/cmd/vibranium-install"

// targets are the release archives' targets by GOOS/GOARCH: Linux gets the static musl build,
// which runs on any distribution. cmd/vibranium-install holds the same table, which its test
// checks against this one.
var targets = map[string]string{
	"darwin/arm64":  "aarch64-apple-darwin",
	"darwin/amd64":  "x86_64-apple-darwin",
	"linux/arm64":   "aarch64-unknown-linux-musl",
	"linux/amd64":   "x86_64-unknown-linux-musl",
	"windows/arm64": "aarch64-pc-windows-msvc",
	"windows/amd64": "x86_64-pc-windows-msvc",
}

// lookupEnv is a variable of an environment list, the last one winning as exec does.
func lookupEnv(env []string, name string) string {
	found := ""
	for _, entry := range env {
		if key, value, ok := strings.Cut(entry, "="); ok && key == name {
			found = value
		}
	}
	return found
}

// binaryLookup is where the sidecar's `vc` may be: the environment, the SDK's version, and the
// user's cache folder ("" when there is none).
type binaryLookup struct {
	env      []string
	version  string
	cacheDir string
}

// vcBinary is the `vc` the sidecar runs: VIBRANIUM_BIN, else the one vibranium-install put in the
// cache for this SDK version. The SDK never looks on PATH and never downloads (D1082, D1894).
func vcBinary(env []string) (string, error) {
	cacheDir, err := os.UserCacheDir()
	if err != nil {
		cacheDir = ""
	}
	return binaryLookup{env: env, version: sdkVersion(), cacheDir: cacheDir}.find()
}

func (l binaryLookup) find() (string, error) {
	if bin := lookupEnv(l.env, "VIBRANIUM_BIN"); bin != "" {
		return bin, nil
	}
	cached := cachedBinary(l.cacheDir, l.version, runtime.GOOS, runtime.GOARCH)
	if cached == "" {
		return "", &SidecarError{Message: missing(cached, l.version)}
	}
	found, err := noLinkBelow(l.cacheDir, cached)
	switch {
	case err != nil:
		return "", &SidecarError{Message: "cannot use the installed vc at " + cached + ": " + err.Error()}
	case found:
		return cached, nil
	}
	return "", &SidecarError{Message: missing(cached, l.version)}
}

// noLinkBelow reports whether path, under base, is a regular file reached through no link: each
// folder vibranium-install made must be a folder, as it refuses links when it writes there.
func noLinkBelow(base, path string) (bool, error) {
	rel, err := filepath.Rel(base, path)
	if err != nil {
		return false, err
	}
	at := base
	for _, part := range strings.Split(rel, string(filepath.Separator)) {
		at = filepath.Join(at, part)
		info, err := os.Lstat(at)
		switch {
		case errors.Is(err, fs.ErrNotExist):
			return false, nil
		case err != nil:
			return false, err
		case at == path:
			return info.Mode().IsRegular(), nil
		case !info.IsDir():
			return false, fmt.Errorf("%s is a link or not a folder", at)
		}
	}
	return false, nil
}

// missing says where the SDK looked and how to install vc.
func missing(cached, version string) string {
	at := "set VIBRANIUM_BIN to the path of the vc binary (the SDK never looks on PATH)"
	if cached == "" {
		return "VIBRANIUM_BIN is not set: " + at
	}
	return "VIBRANIUM_BIN is not set and vc " + version + " is not installed at " + cached + ": run `go run " +
		installer + "@" + version + "`, or " + at
}

// cachedBinary is where vibranium-install puts vc for an SDK version and platform, or "" when
// there is no release version or cache folder, or the platform has no release archive:
// <cache>/vibranium/vc/<version>/<target>/vc[.exe].
func cachedBinary(cacheDir, version, goos, goarch string) string {
	target, ok := targets[goos+"/"+goarch]
	if cacheDir == "" || !releaseVersion(version) || !ok {
		return ""
	}
	name := "vc"
	if goos == "windows" {
		name = "vc.exe"
	}
	return filepath.Join(cacheDir, "vibranium", "vc", version, target, name)
}

// sdkVersion is the SDK's module version in the running binary, "" when it is not a release (a
// replace, a workspace or the SDK's own tests).
func sdkVersion() string {
	info, ok := debug.ReadBuildInfo()
	if !ok {
		return ""
	}
	for _, dep := range info.Deps {
		if dep.Path == modulePath && dep.Replace == nil {
			return dep.Version
		}
	}
	return ""
}

// releaseVersion is a vX.Y.Z tag with an optional pre-release of letters, digits and dots. A
// pseudo-version, with a second hyphen, is not one, so it is never put in a path or a URL.
var releaseVersion = regexp.MustCompile(`^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.]+)?$`).MatchString
