package vc

import (
	"context"
	"encoding/json"
	"errors"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/rpc"
)

func started(t *testing.T, mode string, args ...string) (*sidecar, string) {
	t.Helper()
	root := t.TempDir()
	s, err := startSidecar(context.Background(), root, append([]string{"sdk", "serve"}, args...), fakeEnv(t, mode), rpc.Options{})
	if err != nil {
		t.Fatalf("start: %v", err)
	}
	t.Cleanup(s.close)
	return s, root
}

func TestTheSidecarStartsInTheRootWithItsArguments(t *testing.T) {
	s, root := started(t, "serve", sidecarArgs([]string{"dev", "eu"}, []string{"a=1"})[2:]...)
	var about struct {
		Argv []string `json:"argv"`
		Cwd  string   `json:"cwd"`
	}
	if err := json.Unmarshal([]byte(s.vcVersion), &about); err != nil {
		t.Fatal(err)
	}
	want, _ := filepath.EvalSymlinks(root)
	got, _ := filepath.EvalSymlinks(about.Cwd)
	if strings.Join(about.Argv, " ") != "sdk serve --profile dev,eu --set a=1" || got != want {
		t.Errorf("argv %v, cwd %s, want %s", about.Argv, got, want)
	}
	s.close()
	if s.cmd.ProcessState == nil || !s.cmd.ProcessState.Success() {
		t.Errorf("the sidecar did not exit cleanly: %v", s.cmd.ProcessState)
	}
}

func TestAFailedStartSaysWhy(t *testing.T) {
	cases := map[string]string{
		"exit":    "sdk serve exited with code 3:\nboom: no project here",
		"major":   "vc speaks engine contract 2.0.0, this SDK speaks 1.0.0",
		"refuse":  "vc speaks engine contract 2.0.0, this SDK speaks 1.0.0",
		"badinit": "malformed vibranium.engine.v1.InitializeResponse",
		"garbage": "sdk serve broke the protocol: the sidecar broke the framing",
	}
	for mode, want := range cases {
		_, err := startSidecar(context.Background(), t.TempDir(), []string{"sdk", "serve"}, fakeEnv(t, mode), rpc.Options{})
		if err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("%s: got %v, want %q", mode, err, want)
		}
	}
	var mismatch *VersionMismatchError
	if _, err := startSidecar(context.Background(), t.TempDir(), nil, fakeEnv(t, "major"), rpc.Options{}); !errors.As(err, &mismatch) || mismatch.VC != "2.0.0" {
		t.Errorf("got %v", err)
	}
}

func TestASidecarThatCannotStartIsASidecarError(t *testing.T) {
	var sidecarErr *SidecarError
	for _, env := range [][]string{{"PATH=/bin"}, {"VIBRANIUM_BIN=" + filepath.Join(t.TempDir(), "no-vc")}} {
		if _, err := startSidecar(context.Background(), t.TempDir(), nil, env, rpc.Options{}); !errors.As(err, &sidecarErr) {
			t.Errorf("%v: got %v", env, err)
		}
	}
}

func TestEngineCallsAreTypedAndTheirErrorsArePublic(t *testing.T) {
	s, _ := started(t, "serve")
	e := engine{rpc: s.client}
	ctx := context.Background()
	compiled, err := e.compile(ctx, map[string]string{"a.test.yaml": "tests: []\n"}, true)
	if err != nil || compiled.GetProgram() != "p1" || compiled.GetChecked() != 1 {
		t.Fatalf("compile: %v %v", compiled, err)
	}
	plan, err := e.plan(ctx, &enginev1.PlanRequest{Program: "p1"})
	check(t, "plan", err, len(plan.GetPlanned()) == 2 && strings.Contains(plan.GetLine(), `"program":"p1"`))
	export, err := e.export(ctx, "p1")
	check(t, "export", err, export.GetFiles()["a.test.yaml"] == "tests: []\n")
	check(t, "release", e.release(ctx, "p1"), true)
	var engineErr *EngineError
	err = e.release(ctx, "p1")
	check(t, "a second release", nil, errors.As(err, &engineErr) && engineErr.ConnectCode == "not_found")
	called, err := e.callAPI(ctx, &enginev1.CallRequest{Api: "users#get"})
	check(t, "call", err, len(called.GetSaved()) == 1 && called.GetSaved()[0].GetValue() == "u1")
	runs, err := e.listRuns(ctx, &enginev1.ListRunsRequest{})
	check(t, "listRuns", err, len(runs.GetRuns()) == 1)
	id := uint64(404)
	_, err = e.getRun(ctx, &enginev1.GetRunRequest{Id: &id})
	check(t, "getRun", nil, errors.As(err, &engineErr) && err.Error() == "no run 404 [not_found]")
}

// check fails the test when err is set or ok is false.
func check(t *testing.T, what string, err error, ok bool) {
	t.Helper()
	if err != nil || !ok {
		t.Errorf("%s: %v", what, err)
	}
}

func TestCloseReturnsWhenAChildOfVcStillHoldsItsStderr(t *testing.T) {
	s, err := startSidecar(context.Background(), t.TempDir(), []string{"sdk", "serve"}, fakeEnv(t, "leaves"), rpc.Options{})
	if err != nil {
		t.Fatal(err)
	}
	closed := make(chan struct{})
	go func() {
		s.close()
		close(closed)
	}()
	select {
	case <-closed:
	case <-time.After(10 * time.Second):
		t.Fatal("close hung on the child's stderr")
	}
}
