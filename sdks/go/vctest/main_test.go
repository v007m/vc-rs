package vctest

import (
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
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

// scenarioEnv names the scenario TestScenario runs in a child test binary.
const scenarioEnv = "VCTEST_SCENARIO"

// fakeEnv is an environment whose VIBRANIUM_BIN is this test binary acting as the fake vc in mode.
func fakeEnv(t testing.TB, mode string) []string {
	t.Helper()
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	return append(os.Environ(), "VIBRANIUM_BIN="+self, fakevc.Env+"="+mode, "GORACE=atexit_sleep_ms=0")
}

// here is this package's folder, the root the scenarios add their files under.
func here(t testing.TB) string {
	t.Helper()
	_, file, _, _ := runtime.Caller(0)
	return filepath.Dir(file)
}

// scenario runs TestScenario in a child test binary and gives its verbose output.
func scenario(t *testing.T, name string, args ...string) string {
	t.Helper()
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	run := "^TestScenario$"
	if len(args) > 0 {
		run, args = args[0], args[1:]
	}
	cmd := exec.CommandContext(t.Context(), self, append([]string{"-test.run", run, "-test.v"}, args...)...) //nolint:gosec // the test binary itself
	cmd.Env = append(os.Environ(), scenarioEnv+"="+name, "GORACE=atexit_sleep_ms=0")
	out, _ := cmd.CombinedOutput()
	return string(out)
}

func wantIn(t *testing.T, text string, lines ...string) {
	t.Helper()
	for _, want := range lines {
		if !strings.Contains(text, want) {
			t.Errorf("missing %q in\n%s", want, text)
		}
	}
}
