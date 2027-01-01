package vctest

import (
	"os"
	"strings"
	"testing"
	"time"

	"github.com/v007m/vc-rs/sdks/go/vc"
)

// TestScenario is run in a child test binary by the tests below, one scenario each.
func TestScenario(t *testing.T) {
	opts := Options{Root: here(t), Env: fakeEnv(t, "runner")}
	switch os.Getenv(scenarioEnv) {
	case "":
		t.Skip("run by the scenario tests")
	case "users":
		opts.Files = []vc.File{users}
	case "orders":
		opts.Files, opts.Timeout = []vc.File{orders}, time.Second
	case "queued":
		opts.Files, opts.Timeout = []vc.File{queued}, time.Second
	case "empty":
		opts.Files = []vc.File{empty}
	case "broken":
		opts.Files = []vc.File{broken}
	}
	Run(t, opts)
}

func TestEachInstanceIsASubtestWithItsOutcome(t *testing.T) {
	out := scenario(t, "users")
	wantIn(t, out, "--- PASS: TestScenario/users/passes", "--- PASS: TestScenario/users/rowsPass_[row_1]",
		"--- PASS: TestScenario/users/rowsPass_[row_2]", "--- FAIL: TestScenario/users/itFails",
		"users#itFails: 1 check failed [V5101] (in call)", "  ✕ status: expected 200, got 500",
		"      - 200", "    --> users_test.go:13\n", "exchanges (redacted):", "  GET http://api.test/users/1 → 500",
		"    > authorization: [redacted]", `    < {"error":"boom"}`,
		"--- FAIL: TestScenario/users/getsBlocked", "users#getsBlocked: blocked by users.ok#ok",
		"--- SKIP: TestScenario/users/itSkips", "users#itSkips: skipped: not today (users_test.go:15)",
		"--- PASS: TestScenario/users/isFlaky", "users#isFlaky is flaky", "--- PASS: TestScenario/users/isAllowed",
		"--- PASS: TestScenario/users/crossesModels_[cell_1]", "--- PASS: TestScenario/users/crossesModels_[cell_2]",
		"--- FAIL: TestScenario/users/panics", "users#panics: inline function cb1 (users_test.go:19) failed: panic: no shop",
		"inline function cb1 (users_test.go:19): panic: no shop", "vctest/users_test.go:19")
}

func TestRunHonoursTheRunFlag(t *testing.T) {
	out := scenario(t, "users", "^TestScenario$/^users$/^rowsPass_\\[row_2\\]$")
	wantIn(t, out, "--- PASS: TestScenario/users/rowsPass_[row_2]", "\nPASS")
	for _, not := range []string{"row_1]", "itFails", "passes"} {
		if strings.Contains(out, "TestScenario/users/"+not) {
			t.Errorf("%s ran:\n%s", not, out)
		}
	}
}

func TestAnInstanceThatTakesTooLongFailsAndTheRunIsCancelled(t *testing.T) {
	out := scenario(t, "orders")
	wantIn(t, out, "--- FAIL: TestScenario/orders/itHangs", "orders#itHangs: vc gave no result for orders#itHangs within 1s",
		"--- FAIL: TestScenario/orders/getsLost", "orders#getsLost: vc gave no result for orders#getsLost within 1s: the run was cancelled (Options.Timeout")
}

func TestAFileWithNoTestsIsSkippedAndACompileErrorFailsOnce(t *testing.T) {
	wantIn(t, scenario(t, "empty"), "--- SKIP: TestScenario/empty", "has no vc tests")
	out := scenario(t, "broken")
	wantIn(t, out, "--- FAIL: TestScenario ", "error[V2001]: unknown api BROKEN", "  --> empty_test.go:", "error: the tests do not compile")
	if strings.Contains(out, "TestScenario/broken") {
		t.Errorf("subtests of a broken project:\n%s", out)
	}
}

func TestSelectorsNameTheWholeFileWholeTestsOrInstances(t *testing.T) {
	f := grouped(planned("a#x", "a#y", "a#y"))[0]
	all := map[key]bool{}
	for _, inst := range f.instances {
		all[inst.key] = true
	}
	if got := selectors(f, all); len(got) != 1 || got[0] != "a" {
		t.Errorf("all: %v", got)
	}
	some := map[key]bool{f.instances[0].key: true, f.instances[2].key: true}
	if got := selectors(f, some); len(got) != 2 || got[0] != "a#x" || got[1] != "a#y:2" {
		t.Errorf("some: %v", got)
	}
}

func planned(tests ...string) []*vc.PlannedInstance {
	var out []*vc.PlannedInstance
	for i, test := range tests {
		row := uint32(i) //nolint:gosec // a small index
		out = append(out, &vc.PlannedInstance{Test: test, Label: test, ExampleRow: &row})
	}
	return out
}

func TestAnInstanceWaitsFromTheFilesLastResultNotFromItsResume(t *testing.T) {
	out := scenario(t, "queued")
	wantIn(t, out, "--- PASS: TestScenario/queued/isSlowA", "--- PASS: TestScenario/queued/isSlowD", "\nPASS")
}
