// Command vibranium-install puts the vc binary of its own version in the user's cache, where the
// Go SDK finds it when VIBRANIUM_BIN is not set (D1894, D1910):
//
//	go run github.com/v007m/vc-rs/sdks/go/cmd/vibranium-install@vX.Y.Z
//
// It downloads that release's vc-cli-<target> archive from GitHub and installs vc only when the
// archive matches the release's .sha256 and sha256.sum and its GitHub build attestation verifies
// through Sigstore as made by v007m/vc-rs's release.yml for the tag vX.Y.Z. It prints the path.
// It is a module of its own, so its Sigstore dependencies never reach a project's module graph
// through the SDK.
package main

import (
	"context"
	"fmt"
	"net/http"
	"os"
	"os/signal"
	"runtime"
	"runtime/debug"
	"time"
)

func main() {
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt)
	path, err := install(ctx, defaults())
	stop()
	if err != nil {
		_, _ = fmt.Fprintln(os.Stderr, "error:", err)
		os.Exit(1)
	}
	_, _ = fmt.Println(path)
}

// defaults is the configuration of a real install: this build's version and platform, the user's
// cache folder, and GitHub.
func defaults() config {
	version := ""
	if info, ok := debug.ReadBuildInfo(); ok {
		version = info.Main.Version
	}
	cacheDir, err := os.UserCacheDir()
	if err != nil {
		cacheDir = ""
	}
	client := &http.Client{Timeout: 10 * time.Minute, CheckRedirect: httpsOnly}
	return config{
		version: version, goos: runtime.GOOS, goarch: runtime.GOARCH, cacheDir: cacheDir,
		client: client, releases: releasesURL, api: apiURL, token: token(),
		check: sigstoreCheck(cacheDir),
		log:   os.Stderr,
	}
}

// token is a GitHub token from the environment, sent only to the attestations API to lift its
// rate limit, or "".
func token() string {
	for _, name := range []string{"GH_TOKEN", "GITHUB_TOKEN"} {
		if value := os.Getenv(name); value != "" {
			return value
		}
	}
	return ""
}
