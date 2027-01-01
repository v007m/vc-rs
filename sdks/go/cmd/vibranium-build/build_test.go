package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/buildstatus"
)

func TestTheArgumentsAreBuildAndPortable(t *testing.T) {
	for _, c := range []struct {
		args         []string
		portable, ok bool
	}{{[]string{"build"}, false, true}, {[]string{"build", "--portable"}, true, true}, {nil, false, false}, {[]string{"run"}, false, false}} {
		if portable, ok := parseArgs(c.args); portable != c.portable || ok != c.ok {
			t.Errorf("%v gave %v %v", c.args, portable, ok)
		}
	}
	var out strings.Builder
	if run(t.Context(), []string{"nope"}, &out) != buildFailed || !strings.Contains(out.String(), "usage:") {
		t.Errorf("a bad argument gave %q", out.String())
	}
}

func TestTheStatusesFoldIntoVcsExitCodes(t *testing.T) {
	file := buildstatus.Root + "a.test.yaml"
	ok := buildstatus.Status{Written: []string{file, file + ".map.json"}, Lines: []string{"a line"}}
	left := buildstatus.Status{RunnerOnly: 2, Lines: []string{"skipped b"}}
	cases := []struct {
		statuses []buildstatus.Status
		portable bool
		code     int
		says     string
	}{
		{[]buildstatus.Status{ok, left}, false, built, "a line\nskipped b\nbuilt 1 file into .vibranium/build/go/\n"},
		{[]buildstatus.Status{ok, left}, true, runnerOnly, "error: --portable: 2 left out, as only the test runner runs them"},
		{[]buildstatus.Status{ok, {Failed: true, Lines: []string{"error: the code tests do not compile"}}}, false, buildFailed, "do not compile"},
		{[]buildstatus.Status{ok, ok}, false, buildFailed, "error: two build entries write " + file},
		{nil, true, built, "built 0 files"},
	}
	for _, c := range cases {
		var out strings.Builder
		if code := report(c.statuses, c.portable, &out); code != c.code || !strings.Contains(out.String(), c.says) {
			t.Errorf("%+v gave %d:\n%s", c.statuses, code, out.String())
		}
	}
}

func TestALineEveryPackageReportsIsPrintedOnce(t *testing.T) {
	yaml := buildstatus.Status{Failed: true, Lines: []string{"error[V2001] in api.yaml", "error: the project does not compile"}}
	var out strings.Builder
	if code := report([]buildstatus.Status{yaml, yaml}, false, &out); code != buildFailed ||
		out.String() != "error[V2001] in api.yaml\nerror: the project does not compile\n" {
		t.Errorf("exit %d:\n%s", code, out.String())
	}
}

func TestOnlyTheGoBuildFolderIsCleared(t *testing.T) {
	root := t.TempDir()
	built := filepath.Join(root, ".vibranium", "build", "go", "services")
	if err := os.MkdirAll(built, 0o750); err != nil {
		t.Fatal(err)
	}
	keep := filepath.Join(root, ".vibranium", "build", "py")
	if err := os.MkdirAll(keep, 0o750); err != nil {
		t.Fatal(err)
	}
	if err := clearBuild(root); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(filepath.Dir(built)); !os.IsNotExist(err) {
		t.Errorf("the go folder is still there: %v", err)
	}
	if _, err := os.Stat(keep); err != nil {
		t.Errorf("the Python build folder went too: %v", err)
	}
	if err := clearBuild(t.TempDir()); err != nil {
		t.Errorf("a project with no build folder: %v", err)
	}
}

func TestTheBuildFolderIsNeverClearedThroughALink(t *testing.T) {
	root, outside := t.TempDir(), t.TempDir()
	if err := os.MkdirAll(filepath.Join(root, ".vibranium", "build"), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(outside, filepath.Join(root, ".vibranium", "build", "go")); err != nil {
		t.Skip("no symbolic links here")
	}
	if err := clearBuild(root); err == nil || !strings.Contains(err.Error(), ".vibranium/build/go leads outside the project") {
		t.Errorf("a linked go folder gave %v", err)
	}
	linked := t.TempDir()
	if err := os.Symlink(outside, filepath.Join(linked, ".vibranium")); err != nil {
		t.Fatal(err)
	}
	if err := clearBuild(linked); err == nil || !strings.Contains(err.Error(), ".vibranium leads outside the project") {
		t.Errorf("a linked .vibranium gave %v", err)
	}
}

func TestCallsThatGiveANewValueEachTimeAreFoundOutsideInlineFunctions(t *testing.T) {
	root := t.TempDir()
	files := map[string]string{
		"services/users/signup_test.go": `package users

import (
	"context"
	mrand "math/rand/v2"
	"time"

	"github.com/google/uuid"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

var stamp = time.Now().Unix()

var signup = vc.TestFile("Sign-up").Vars(vc.Obj("n", mrand.IntN(9), "id", uuid.NewString(), "d", time.Second)).Tests(
	vc.Test("ok").Before(vc.Fn(func(context.Context, vc.Input) (any, error) { return time.Now(), nil })),
)
`,
		"services/users/plain_test.go":    "package users\n\nimport \"time\"\n\nvar other = time.Now()\n",
		"testdata/skipped_test.go":        "package x\n\nimport (\n\t\"time\"\n\n\t\"github.com/v007m/vc-rs/sdks/go/vc\"\n)\n\nvar a, b = time.Now(), vc.Obj()\n",
		"services/users/broken_test.go":   "package users\n\nfunc {\n",
		"services/users/notatest_util.go": "package users\n",
	}
	write(t, root, files)
	var got []string
	for _, f := range frozen(root) {
		got = append(got, fmt.Sprintf("%s:%d %s", f.file, f.line, f.call))
	}
	want := "services/users/signup_test.go:12 time.Now,services/users/signup_test.go:14 math/rand/v2.IntN," +
		"services/users/signup_test.go:14 github.com/google/uuid.NewString"
	if strings.Join(got, ",") != want {
		t.Errorf("found %v, want %s", got, want)
	}
}

// write puts each file at its slash path under root.
func write(t *testing.T, root string, files map[string]string) {
	t.Helper()
	for path, text := range files {
		full := filepath.Join(root, filepath.FromSlash(path))
		if err := os.MkdirAll(filepath.Dir(full), 0o750); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
}
