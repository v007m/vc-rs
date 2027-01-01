package main

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/fakevc"
)

// project is a scratch module, example.com/shop, that requires this SDK through a replace.
var project = map[string]string{
	"vibranium.config.yaml": "syntaxVersion: 2\n",
	"services/users/signup_test.go": `package users

import (
	"testing"
	"time"

	"github.com/v007m/vc-rs/sdks/go/vc"
	"github.com/v007m/vc-rs/sdks/go/vctest"
)

var signup = vc.TestFile("Sign-up").Vars(vc.Obj("day", time.Now().Weekday().String())).Tests(vc.Test("listsUsers").Call("users#list"))

func TestVibranium(t *testing.T) {
	vctest.Run(t, vctest.Options{Files: []vc.File{signup}})
}

func TestOther(t *testing.T) { t.Fatal("not a build entry") }
`,
	"services/orders/totals_test.go": `package orders

import (
	"context"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/vc"
	"github.com/v007m/vc-rs/sdks/go/vctest"
)

var totals = vc.TestFile("Totals").Tests(vc.Test("adds").Before(vc.Fn(func(context.Context, vc.Input) (any, error) { return nil, nil })).Call("orders#create"))

func TestVibraniumOrders(t *testing.T) {
	vctest.Run(t, vctest.Options{Files: []vc.File{totals}})
}
`,
}

// scratch writes files to a new module and gives its folder.
func scratch(t *testing.T, files map[string]string) string {
	t.Helper()
	if testing.Short() {
		t.Skip("builds a scratch module")
	}
	if _, err := exec.LookPath("go"); err != nil {
		t.Skip("no go on PATH")
	}
	_, here, _, _ := runtime.Caller(0)
	dir, sdk := t.TempDir(), filepath.Join(filepath.Dir(here), "..", "..")
	sum, err := os.ReadFile(filepath.Join(sdk, "go.sum")) //nolint:gosec // the SDK's own go.sum
	if err != nil {
		t.Fatal(err)
	}
	all := map[string]string{"go.sum": string(sum), "go.mod": "module example.com/shop\n\ngo 1.26\n\n" +
		"require github.com/v007m/vc-rs/sdks/go v0.0.0\n\nreplace github.com/v007m/vc-rs/sdks/go => " + sdk + "\n"}
	for path, text := range files {
		all[path] = text
	}
	write(t, dir, all)
	return dir
}

// vcBuild runs the entry as vc does, in dir, with this test binary as the fake vc.
func vcBuild(t *testing.T, dir string, args ...string) (int, string) {
	t.Helper()
	return vcBuildIn(t, dir, "-mod=mod", args...)
}

// vcBuildIn is vcBuild with GOFLAGS set to goflags.
func vcBuildIn(t *testing.T, dir, goflags string, args ...string) (int, string) {
	t.Helper()
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	cmd := exec.CommandContext(t.Context(), "go", append([]string{"run", "github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build"}, args...)...) //nolint:gosec // go itself
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "VIBRANIUM_BIN="+self, fakevc.Env+"=serve", "GOFLAGS="+goflags, "GOPROXY=off", "GOWORK=off", "GOTOOLCHAIN=local")
	out, _ := cmd.CombinedOutput()
	var code int
	at := strings.LastIndex(string(out), "vibranium-build: exit")
	if at < 0 {
		t.Fatalf("no exit line in\n%s", out)
	}
	if _, err := fmt.Sscanf(string(out[at:]), exitLine, &code); err != nil {
		t.Fatalf("exit line: %v\n%s", err, out)
	}
	return code, string(out)
}

func TestTheEntryBuildsEachTestVibraniumFunctionsFiles(t *testing.T) {
	dir := scratch(t, project)
	code, out := vcBuild(t, dir, "build")
	if code != built {
		t.Fatalf("exit %d:\n%s", code, out)
	}
	for _, want := range []string{
		"warning: services/users/signup_test.go:11 calls time.Now while the tests load",
		"skipped " + ".vibranium/build/go/services/orders/totals.test.yaml (the whole file): it runs only in the test runner (inline function at services/orders/totals_test.go:11)",
		"built 1 file into .vibranium/build/go/",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("missing %q in\n%s", want, out)
		}
	}
	for _, path := range []string{"signup.test.yaml", "signup.test.yaml.map.json"} {
		if _, err := os.Stat(filepath.Join(dir, ".vibranium/build/go/services/users", path)); err != nil {
			t.Errorf("%s: %v", path, err)
		}
	}
	if code, out = vcBuild(t, dir, "build", "--portable"); code != runnerOnly || !strings.Contains(out, "--portable: 1 left out") {
		t.Errorf("--portable exit %d:\n%s", code, out)
	}
}

func TestAPackageThatDoesNotBuildFailsTheBuild(t *testing.T) {
	entry := "\n\nimport \"testing\"\n\nfunc TestVibranium(t *testing.T) {}\n"
	for name, text := range map[string]string{
		"a type error":   "package broken\n\nvar x int = \"text\"" + entry,
		"a syntax error": "package broken\n\nfunc {" + entry,
	} {
		dir := scratch(t, map[string]string{"vibranium.config.yaml": "syntaxVersion: 2\n", "broken/broken_test.go": text})
		if code, out := vcBuild(t, dir, "build"); code != buildFailed || !strings.Contains(out, "error: go test did not build the code tests") {
			t.Errorf("%s: exit %d:\n%s", name, code, out)
		}
	}
}

func TestAVendoredModuleBuildsOfflineWithTheEntryAsATool(t *testing.T) {
	files := map[string]string{"vibranium.config.yaml": project["vibranium.config.yaml"],
		"services/users/signup_test.go": project["services/users/signup_test.go"]}
	dir := scratch(t, files)
	mod := filepath.Join(dir, "go.mod")
	text, err := os.ReadFile(mod) //nolint:gosec // the test's own scratch module
	if err != nil {
		t.Fatal(err)
	}
	if err = os.WriteFile(mod, append(text, "\ntool github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build\n"...), 0o600); err != nil { //nolint:gosec // the scratch module's go.mod
		t.Fatal(err)
	}
	// Setting up the vendor folder may download (tidy also wants the deps' test imports); only
	// the build itself runs offline.
	for _, step := range []string{"tidy", "vendor"} {
		cmd := exec.CommandContext(t.Context(), "go", "mod", step) //nolint:gosec // go itself
		cmd.Dir, cmd.Env = dir, append(os.Environ(), "GOFLAGS=-mod=mod", "GOWORK=off", "GOTOOLCHAIN=local")
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("go mod %s: %v\n%s", step, err, out)
		}
	}
	if code, out := vcBuildIn(t, dir, "-mod=vendor", "build"); code != built || !strings.Contains(out, "built 1 file") {
		t.Errorf("exit %d:\n%s", code, out)
	}
}

func TestAProjectWithNoBuildEntriesBuildsNothingAndPasses(t *testing.T) {
	for name, files := range map[string]map[string]string{
		"no Go packages": {"vibranium.config.yaml": "syntaxVersion: 2\n", "services/users/users.api.yaml": "apis: []\n"},
		"no TestVibranium": {"vibranium.config.yaml": "syntaxVersion: 2\n", "util/util.go": "package util\n\nfunc One() int { return 1 }\n",
			"util/util_test.go": "package util\n\nimport \"testing\"\n\nfunc TestOne(t *testing.T) { t.Fatal(\"not a build entry\") }\n"},
	} {
		dir := scratch(t, files)
		if code, out := vcBuild(t, dir, "build"); code != built || !strings.Contains(out, "built 0 files") {
			t.Errorf("%s: exit %d:\n%s", name, code, out)
		}
	}
}

func TestOnlyTheEntryPackagesRunAndTheirStatusesDecide(t *testing.T) {
	files := map[string]string{
		"vibranium.config.yaml":         project["vibranium.config.yaml"],
		"services/users/signup_test.go": project["services/users/signup_test.go"],
		"services/users/main_test.go": "package users\n\nimport (\n\t\"fmt\"\n\t\"os\"\n\t\"testing\"\n)\n\n" +
			"func TestMain(m *testing.M) {\n\tm.Run()\n\t_ = fmt.Sprintf(\"%d\", \"vet says no\")\n\tos.Exit(1)\n}\n",
		"other/other_test.go":   "package other\n\nimport (\n\t\"os\"\n\t\"testing\"\n)\n\nfunc TestMain(m *testing.M) { os.Exit(3) }\n",
		"vetted/vetted_test.go": "package vetted\n\nimport (\n\t\"fmt\"\n\t\"testing\"\n)\n\nfunc TestIt(t *testing.T) { t.Log(fmt.Sprintf(\"%d\", \"x\")) }\n",
	}
	dir := scratch(t, files)
	if code, out := vcBuild(t, dir, "build"); code != built || !strings.Contains(out, "built 1 file") {
		t.Errorf("exit %d:\n%s", code, out)
	}
}
