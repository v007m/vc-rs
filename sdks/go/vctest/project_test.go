package vctest

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/v007m/vc-rs/sdks/go/vc"
)

func TestProjectIsOpenedWithItsFiles(t *testing.T) {
	p := Project(t, Options{Root: here(t), Files: []vc.File{users}, Env: fakeEnv(t, "serve")})
	if ids := p.FileIDs(vc.TestKind); len(ids) != 1 || ids[0] != "users" {
		t.Errorf("ids %v", ids)
	}
	if found, err := p.Check(t.Context()); err != nil || len(found) != 0 {
		t.Errorf("check: %v %v", found, err)
	}
}

func TestTheRootIsTheNearestFolderWithTheConfig(t *testing.T) {
	root, err := filepath.EvalSymlinks(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	deep := filepath.Join(root, "services", "users")
	if err := os.MkdirAll(deep, 0o750); err != nil {
		t.Fatal(err)
	}
	t.Chdir(deep)
	if _, err := rootOf(""); err == nil || !strings.Contains(err.Error(), "no vibranium.config.yaml at or above") {
		t.Errorf("no config: %v", err)
	}
	if err := os.WriteFile(filepath.Join(root, Config), []byte("name: shop\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if got, err := rootOf(""); err != nil || got != root {
		t.Errorf("got %s %v", got, err)
	}
	if got, _ := rootOf("elsewhere"); got != "elsewhere" {
		t.Errorf("a given root: %s", got)
	}
}

func TestAnInstanceWaitsItsTimeoutCutToTheDeadline(t *testing.T) {
	if got := (Options{Timeout: 2 * time.Second}).wait(t); got != 2*time.Second {
		t.Errorf("got %s", got)
	}
	deadline, ok := t.Deadline()
	want := DefaultTimeout
	if ok {
		want = min(want, time.Until(deadline)-5*time.Second)
	}
	if got := (Options{}).wait(t); got > want || got < want-time.Second {
		t.Errorf("got %s, want about %s", got, want)
	}
}
