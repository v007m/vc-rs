package vctest

import (
	"bufio"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// module is a scratch Go module that uses the SDK through a replace: a users package with a
// passing, a failing and a skipped test and a Go test of its own, and a slow package that hangs.
var module = map[string]string{
	"vibranium.config.yaml": "name: shop\n",
	"services/users/signup_test.go": `package users_test

import (
	"testing"

	"github.com/v007m/vc-rs/sdks/go/vc"
	"github.com/v007m/vc-rs/sdks/go/vctest"
)

var signup = vc.TestFile("Sign-up").Tests(vc.Test("passes").Call("a"), vc.Test("itFails").Call("a"), vc.Test("itSkips").Call("a"))

func TestVibranium(t *testing.T) { vctest.Run(t, vctest.Options{Files: []vc.File{signup}}) }

func TestFirstUser(t *testing.T) {
	res, err := vctest.Project(t, vctest.Options{}).Call(t.Context(), "users#create", nil)
	if err != nil || res.Status != 201 {
		t.Fatal(res, err)
	}
}
`,
	"services/slow/slow_test.go": `package slow_test

import (
	"testing"

	"github.com/v007m/vc-rs/sdks/go/vc"
	"github.com/v007m/vc-rs/sdks/go/vctest"
)

var slow = vc.TestFile("Slow").Tests(vc.Test("itHangs").Call("a"))

func TestVibranium(t *testing.T) { vctest.Run(t, vctest.Options{Files: []vc.File{slow}}) }
`,
}

// scratch writes module to a temporary folder and gives its path.
func scratch(t *testing.T) string {
	t.Helper()
	if testing.Short() {
		t.Skip("builds a scratch module")
	}
	if _, err := exec.LookPath("go"); err != nil {
		t.Skip("no go on PATH")
	}
	dir, sdk := t.TempDir(), filepath.Dir(here(t))
	files := map[string]string{"go.mod": "module example.com/shop\n\ngo 1.26\n\nrequire github.com/v007m/vc-rs/sdks/go v0.0.0\n\nreplace github.com/v007m/vc-rs/sdks/go => " + sdk + "\n"}
	sum, err := os.ReadFile(filepath.Join(sdk, "go.sum")) //nolint:gosec // the SDK's own go.sum
	if err != nil {
		t.Fatal(err)
	}
	files["go.sum"] = string(sum)
	for path, text := range module {
		files[path] = text
	}
	for path, text := range files {
		full := filepath.Join(dir, filepath.FromSlash(path))
		if err := os.MkdirAll(filepath.Dir(full), 0o750); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	return dir
}

// goTest runs `go test -json` in dir and gives each test's last action and its output.
func goTest(t *testing.T, dir string, args ...string) (map[string]string, string) {
	t.Helper()
	cmd := exec.CommandContext(t.Context(), "go", append([]string{"test", "-json"}, args...)...) //nolint:gosec // go itself
	cmd.Dir = dir
	cmd.Env = append(fakeEnv(t, "runner"), "GOFLAGS=-mod=mod", "GOPROXY=off", "GOWORK=off", "GOTOOLCHAIN=local")
	out, _ := cmd.Output()
	actions, text := map[string]string{}, &strings.Builder{}
	lines := bufio.NewScanner(strings.NewReader(string(out)))
	lines.Buffer(nil, 1<<20)
	for lines.Scan() {
		var e struct{ Action, Test, Output string }
		if json.Unmarshal(lines.Bytes(), &e) != nil {
			continue
		}
		text.WriteString(e.Output)
		if e.Test != "" && e.Action != "output" && e.Action != "run" && e.Action != "pause" && e.Action != "cont" {
			actions[e.Test] = e.Action
		}
	}
	return actions, text.String()
}

func TestGoTestRunsTheInstancesAsSubtests(t *testing.T) {
	dir := scratch(t)
	actions, out := goTest(t, dir, "-count=1", "./services/users")
	want := map[string]string{"TestVibranium/users.signup/passes": "pass", "TestVibranium/users.signup/itFails": "fail",
		"TestVibranium/users.signup/itSkips": "skip", "TestFirstUser": "pass", "TestVibranium": "fail"}
	for test, action := range want {
		if actions[test] != action {
			t.Errorf("%s: %q, want %q\n%s", test, actions[test], action, out)
		}
	}
	wantIn(t, out, "users.signup#itFails: 1 check failed [V5101]", "--> services/users/signup_test.go:")
	actions, out = goTest(t, dir, "-count=2", "-run", "TestVibranium/users.signup/passes$", "./services/users")
	if actions["TestVibranium/users.signup/passes"] != "pass" || actions["TestVibranium/users.signup/itFails"] != "" || strings.Count(out, "--- PASS: TestVibranium/users.signup/passes") != 2 {
		t.Errorf("-run and -count: %v\n%s", actions, out)
	}
}

func TestGoTestsTimeoutFailsTheInstanceBeforeGoPanics(t *testing.T) {
	actions, out := goTest(t, scratch(t), "-count=1", "-timeout=8s", "./services/slow")
	if actions["TestVibranium/slow.slow/itHangs"] != "fail" || strings.Contains(out, "panic: test timed out") {
		t.Errorf("%v\n%s", actions, out)
	}
	wantIn(t, out, "slow.slow#itHangs: vc gave no result for slow.slow#itHangs within")
}
