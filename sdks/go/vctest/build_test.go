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

// built runs Run in build mode over files and gives the one status it wrote; the build folder
// it writes in this package is removed when t ends.
func built(t *testing.T, files ...vc.File) buildstatus.Status {
	t.Helper()
	dir := t.TempDir()
	t.Setenv(buildstatus.Env, dir)
	t.Cleanup(func() { _ = os.RemoveAll(filepath.Join(here(t), ".vibranium")) })
	skipped := false
	t.Run("build", func(bt *testing.T) {
		defer func() { skipped = bt.Skipped() }()
		Run(bt, Options{Root: here(t), Env: fakeEnv(t, "serve"), Files: files})
	})
	found, err := buildstatus.Read(dir)
	if err != nil || len(found) != 1 || !skipped {
		t.Fatalf("statuses %+v %v, skipped %v", found, err, skipped)
	}
	return found[0]
}

func TestBuildModeWritesEachFileWithItsMapAndSkips(t *testing.T) {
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
