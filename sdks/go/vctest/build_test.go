package vctest

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/buildstatus"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// builtEach runs Run in build mode once per file set, all in one test function, and gives the
// statuses they wrote; the build folder it writes in this package is removed when t ends.
func builtEach(t *testing.T, sets ...[]vc.File) []buildstatus.Status {
	t.Helper()
	dir := t.TempDir()
	t.Setenv(buildstatus.Env, dir)
	t.Cleanup(func() { _ = os.RemoveAll(filepath.Join(here(t), ".vibranium")) })
	ran, skipped := 0, false
	t.Run("build", func(bt *testing.T) {
		defer func() { skipped = bt.Skipped() }()
		for _, files := range sets {
			Run(bt, Options{Root: here(t), Env: fakeEnv(t, "serve"), Files: files})
			ran++
		}
	})
	found, err := buildstatus.Read(dir)
	if err != nil || len(found) != len(sets) || ran != len(sets) || skipped {
		t.Fatalf("statuses %+v %v, %d of %d Runs returned, the test skipped: %v", found, err, ran, len(sets), skipped)
	}
	return found
}

// built runs Run in build mode over files and gives the one status it wrote.
func built(t *testing.T, files ...vc.File) buildstatus.Status {
	t.Helper()
	return builtEach(t, files)[0]
}

func TestEveryRunInATestVibraniumFunctionIsBuilt(t *testing.T) {
	statuses := builtEach(t, []vc.File{orders}, []vc.File{users})
	written, left := len(statuses[0].Written)+len(statuses[1].Written), statuses[0].RunnerOnly+statuses[1].RunnerOnly
	if statuses[0].Failed || statuses[1].Failed || written != 2 || left != 1 {
		t.Errorf("statuses %+v", statuses)
	}
}

func TestBuildModeFailsWhenTheProjectsYAMLDoesNotCompile(t *testing.T) {
	status := built(t, vc.TestFile("YAMLFAILS").Tests(vc.Test("listsUsers").Call("users#list")))
	said := strings.Join(status.Lines, "\n")
	if !status.Failed || len(status.Written) != 0 || !strings.Contains(said, "services/users/users.api.yaml:2:1") ||
		!strings.Contains(said, "error: the project does not compile") {
		t.Errorf("status %+v", status)
	}
}

func TestBuildModeReportsOnlyItsOwnFilesDiagnostics(t *testing.T) {
	status := built(t, vc.TestFile("FOREIGN").Tests(vc.Test("listsUsers").Call("users#list")))
	if status.Failed || len(status.Written) != 2 || strings.Contains(strings.Join(status.Lines, "\n"), "other/x.test.yaml") {
		t.Errorf("another package's file counted as this one's: %+v", status)
	}
}

func TestBuiltFilesAreReplacedWholeNeverWrittenInPlace(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "a", "b.test.yaml")
	if err := writeFile(path, "old"); err != nil {
		t.Fatal(err)
	}
	if err := os.Chmod(path, 0o400); err != nil {
		t.Fatal(err)
	}
	if err := writeFile(path, "new"); err != nil {
		t.Fatalf("a read-only file is replaced, not opened for writing: %v", err)
	}
	entries, _ := os.ReadDir(filepath.Dir(path))
	if text, _ := os.ReadFile(path); string(text) != "new" || len(entries) != 1 { //nolint:gosec // the test's own temp file
		t.Errorf("%q, %d entries", text, len(entries))
	}
}

func TestBuildModeWritesEachFileWithItsMap(t *testing.T) {
	status := built(t, orders)
	path := buildstatus.Root + "orders.test.yaml"
	if status.Failed || strings.Join(status.Written, ",") != path+","+path+".map.json" {
		t.Fatalf("status %+v", status)
	}
	text, err := os.ReadFile(filepath.Join(here(t), filepath.FromSlash(path)))
	if err != nil || !strings.HasPrefix(string(text), "name: Orders\n") {
		t.Errorf("wrote %q %v", text, err)
	}
	raw, err := os.ReadFile(filepath.Join(here(t), filepath.FromSlash(path+".map.json")))
	var mapped struct {
		Source string   `json:"source"`
		Lines  [][3]int `json:"lines"`
	}
	if err != nil || json.Unmarshal(raw, &mapped) != nil || mapped.Source != "orders_test.go" || len(mapped.Lines) == 0 {
		t.Errorf("map %s %v", raw, err)
	}
}

func TestBuildModeListsRunnerOnlyFilesAndFailsOnACompileError(t *testing.T) {
	status := built(t, users)
	if status.Failed || status.RunnerOnly != 1 || len(status.Written) != 0 ||
		!strings.Contains(strings.Join(status.Lines, "\n"), "(the whole file): it runs only in the test runner (inline function at users_test.go:19)") {
		t.Errorf("status %+v", status)
	}
	status = built(t, broken)
	if !status.Failed || !strings.Contains(strings.Join(status.Lines, "\n"), "error: the code tests do not compile") {
		t.Errorf("status %+v", status)
	}
}

func TestBuildPathsMustLieUnderTheGoBuildFolder(t *testing.T) {
	for _, path := range []string{"services/a.test.yaml", buildstatus.Root + "../a.test.yaml", buildstatus.Root + `a\b.test.yaml`, buildstatus.Root + "a//b.test.yaml"} {
		if _, err := buildPath("/root", path); err == nil {
			t.Errorf("%s was accepted", path)
		}
	}
}
