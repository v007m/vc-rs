package vc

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

// fakeEnv is an environment whose VIBRANIUM_BIN is this test binary acting as the fake vc in mode.
func fakeEnv(t *testing.T, mode string) []string {
	t.Helper()
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	// A race-enabled child otherwise sleeps a second before it exits.
	return append(os.Environ(), "VIBRANIUM_BIN="+self, fakevc.Env+"="+mode, "GORACE=atexit_sleep_ms=0")
}
