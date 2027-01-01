package main

import (
	"os"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/fakevc"
)

// TestMain makes the test binary the fake vc when the sidecar starts it with fakevc.Env set.
func TestMain(m *testing.M) {
	if os.Getenv(fakevc.Env) != "" {
		os.Exit(fakevc.Main())
	}
	os.Exit(m.Run())
}
