package vc

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"time"
)

// here is this file's folder, the root the tests add files under.
func here(t *testing.T) string {
	t.Helper()
	_, file, _, _ := runtime.Caller(0)
	return filepath.Dir(file)
}

func opened(t *testing.T, root string) *Project {
	t.Helper()
	p, err := Open(ProjectOptions{Root: root, Env: fakeEnv(t, "serve"), Profile: []string{"dev"}, Sets: map[string]string{"b": "2", "a": "1"}})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = p.Close() })
	return p
}

func TestOpenNeedsAFolder(t *testing.T) {
	var option *OptionError
	if _, err := Open(ProjectOptions{Root: filepath.Join(t.TempDir(), "gone")}); !errors.As(err, &option) {
		t.Errorf("got %v", err)
	}
	wd, _ := os.Getwd()
	if p, err := Open(ProjectOptions{}); err != nil || p.Root() != wd {
		t.Errorf("the default root: %v %v", p, err)
	}
}

func TestAddPutsEachFileAtTheOverlayItsGoFileGives(t *testing.T) {
	p := opened(t, here(t))
	if err := p.Add(TestFile("Here").Tests(Test("t").Call("a"))); err != nil {
		t.Fatal(err)
	}
	if err := p.Add(APIFile("Users"), "services/users/users.go"); err != nil {
		t.Fatal(err)
	}
	if ids := p.FileIDs(TestKind); len(ids) != 1 || ids[0] != "project" || p.FileIDs(APIKind)[0] != "users" {
		t.Errorf("ids %v", ids)
	}
	files := p.Files()
	if files[".vibranium/build/go/project.test.yaml"] != "name: Here\n\ntests:\n  - id: t\n    call: a\n" ||
		files[".vibranium/build/go/services/users/users.api.yaml"] != "name: Users\n" {
		t.Errorf("files %v", files)
	}
	cases := map[string]error{
		"taken":   p.Add(TestFile("Again")),
		"outside": p.Add(TestFile(""), "../../x_test.go"),
		"notgo":   p.Add(TestFile(""), "x.py"),
		"broken":  p.Add(TestFile("").Tests(Test("t").Call(1))),
	}
	wants := map[string]string{"taken": "two test files map to", "outside": "not inside the project", "notgo": "not a Go file", "broken": "Call takes"}
	for name, err := range cases {
		if err == nil || !strings.Contains(err.Error(), wants[name]) {
			t.Errorf("%s: %v", name, err)
		}
	}
}

func TestCheckMapsDiagnosticsBackToTheBuilderCalls(t *testing.T) {
	p := opened(t, here(t))
	if found, err := p.Check(context.Background()); err != nil || len(found) != 0 {
		t.Fatalf("an empty project: %v %v", found, err)
	}
	_, _, line, _ := runtime.Caller(0)
	_ = p.Add(TestFile("").Tests(Test("t").Call("BROKEN")))
	found, err := p.Check(context.Background())
	if err != nil || len(found) != 1 {
		t.Fatalf("got %v %v", found, err)
	}
	d := found[0]
	if d.Code != "V2001" || d.Site == nil || d.Site.Line != line+1 || d.At.Line != 3 || d.At.Column != 11 {
		t.Errorf("got %+v at %+v, site %+v", d, d.At, d.Site)
	}
	wantLines(t, d.Format(here(t)), "error[V2001]: unknown api BROKEN", "  --> project_test.go:",
		"  (in .vibranium/build/go/project.test.yaml:3:11)", "   = no api has this ID",
		"   = services/users/users.api.yaml:4:3: apis are here", "   = note: IDs are case-sensitive",
		"   = help: call an api that exists", "   = fix: use users#get")
	var compile *CompileError
	if _, err := p.Plan(context.Background(), PlanOptions{}); !errors.As(err, &compile) || !strings.HasPrefix(err.Error(), "the project has 1 error:\n") {
		t.Errorf("a plan of a broken project: %v", err)
	}
}

func TestPlanSendsTheSelectionAndTheProgram(t *testing.T) {
	p := opened(t, here(t))
	opts := PlanOptions{Selection: Selection{Select: []string{"a.b#c"}, Grep: "x"}, Overrides: Overrides{Sets: map[string]string{"k": "v"}}, Repeat: 2}
	plan, err := p.Plan(context.Background(), opts)
	if err != nil || len(plan.Planned) != 2 || plan.Instances != 2 || plan.Planned[1].GetLabel() != "rows [1]" {
		t.Fatalf("got %+v %v", plan, err)
	}
	for _, want := range []string{`"ids":["a.b#c"]`, `"grep":"x"`, `"sets":["k=v"]`, `"repeat":2`} {
		if !strings.Contains(plan.Line, want) || strings.Contains(plan.Line, "program") {
			t.Errorf("the request %s lacks %s", plan.Line, want)
		}
	}
	_ = p.Add(TestFile("").Tests(Test("t").Call("a").Tags("WARN")))
	plan, err = p.Plan(context.Background(), PlanOptions{})
	if err != nil || !strings.Contains(plan.Line, `"program":"p`) || len(plan.Diagnostics) != 1 {
		t.Errorf("with a file: %+v %v", plan, err)
	}
}

func TestExportNamesTheInlineFunctionsItLeftOut(t *testing.T) {
	p := opened(t, here(t))
	_ = p.Add(TestFile("").BeforeAll(Fn(func(context.Context, Input) (any, error) { return nil, nil })))
	out, err := p.Export(context.Background())
	if err != nil || len(out.RunnerOnly) != 1 || len(out.RunnerOnly[0].Callbacks) != 1 {
		t.Fatalf("got %+v %v", out, err)
	}
	entry := out.RunnerOnly[0].Callbacks[0]
	if entry.ID != "cb1" || !strings.HasSuffix(entry.Site.File, "project_test.go") {
		t.Errorf("entry %+v", entry)
	}
}

func TestCallReadsTheResponse(t *testing.T) {
	p := opened(t, t.TempDir())
	res, err := p.Call(context.Background(), "users#create", Map{"b": true, "a": 1}, CallOptions{Keep: true})
	if err != nil || !res.OK || res.Status != 201 || res.Saved[0].Source != "users#create" {
		t.Fatalf("got %+v %v", res, err)
	}
	if body, ok := res.Body.(map[string]any); !ok || body["id"] != "u1" || !strings.Contains(res.Text, `"keep":true,"vars":["a=1","b=true"]`) {
		t.Errorf("body %v, text %s", res.Body, res.Text)
	}
	if res, err := p.Call(context.Background(), "users#fails", nil); err != nil || res.OK || res.Status != 0 || res.Body != nil {
		t.Errorf("a failed call: %+v %v", res, err)
	}
}

func TestTheRunHistoryAndASidecarStartedAgainAfterClose(t *testing.T) {
	p := opened(t, t.TempDir())
	ctx := context.Background()
	if runs, err := p.ListRuns(ctx, ListRunsOptions{Limit: 5, Kind: "run"}); err != nil || len(runs) != 1 || runs[0].GetId() != 7 {
		t.Errorf("runs %v %v", runs, err)
	}
	if run, err := p.GetRun(ctx, "12"); err != nil || run.GetRun().GetId() != 12 {
		t.Errorf("run %v %v", run, err)
	}
	var engineErr *EngineError
	var option *OptionError
	if _, err := p.GetRun(ctx, "404"); !errors.As(err, &engineErr) {
		t.Errorf("404: %v", err)
	}
	if _, err := p.GetRun(ctx, "last"); !errors.As(err, &option) {
		t.Errorf("last: %v", err)
	}
	first := p.VCVersion()
	_ = p.Close()
	if _, err := p.GetRun(ctx, ""); err != nil || p.VCVersion() != first || !strings.Contains(first, `"--profile","dev"`) || !strings.Contains(first, `"a=1","--set","b=2"`) {
		t.Errorf("after Close: %v, version %s", err, p.VCVersion())
	}
}

func wantLines(t *testing.T, text string, lines ...string) {
	t.Helper()
	for _, want := range lines {
		if !strings.Contains(text, want) {
			t.Errorf("missing %q in\n%s", want, text)
		}
	}
}

func TestACompileItsContextGaveUpOnStillReleasesItsPin(t *testing.T) {
	p := opened(t, here(t))
	if _, err := p.Check(context.Background()); err != nil {
		t.Fatal(err)
	}
	_ = p.Add(TestFile("SLOW").Tests(Test("t").Call("a")), "slow_test.go")
	for range MostPinned + 1 {
		ctx, cancel := context.WithTimeout(context.Background(), 5*time.Millisecond)
		_, err := p.Check(ctx)
		cancel()
		if !errors.Is(err, context.DeadlineExceeded) {
			t.Fatalf("got %v", err)
		}
	}
	if _, err := p.Check(context.Background()); err != nil {
		t.Errorf("after the cancelled compiles: %v", err)
	}
}

func TestCallVarsAreWrittenAsTheOtherSDKsWriteThem(t *testing.T) {
	p := opened(t, t.TempDir())
	vars := Map{"big": 1500000.0, "small": 0.5, "i": int32(-7), "u": uint8(3), "on": true, "s": "x y"}
	res, err := p.Call(context.Background(), "users#create", vars)
	if err != nil || !strings.Contains(res.Text, `"vars":["big=1500000","i=-7","on=true","s=x y","small=0.5","u=3"]`) {
		t.Errorf("got %v %v", res, err)
	}
	for _, bad := range []any{nil, Map{"a": 1}, []int{1}} {
		var option *OptionError
		if _, err := p.Call(context.Background(), "users#create", Map{"v": bad}); !errors.As(err, &option) || !strings.Contains(err.Error(), "v") {
			t.Errorf("%v: %v", bad, err)
		}
	}
}

func TestAFileBuiltUnderTrimpathNeedsItsSource(t *testing.T) {
	p := opened(t, here(t))
	f := TestFile("Trimmed")
	f.n.site.File = "example.com/shop/services/users/users_test.go"
	err := p.Add(f)
	if err == nil || !strings.Contains(err.Error(), "-trimpath") || !strings.Contains(err.Error(), "Add(f, source)") {
		t.Errorf("got %v, files %v", err, p.Files())
	}
	if err := p.Add(f, "services/users/users_test.go"); err != nil {
		t.Errorf("with a source: %v", err)
	}
}

func TestARefusedReleaseKeepsTheSidecar(t *testing.T) {
	if got := releaseWarnings(t, "FORGET"); len(got) != 0 {
		t.Errorf("a not_found release warned: %v", got)
	}
	if got := releaseWarnings(t, "GARBLE"); len(got) != 1 || got[0].Code != "VIBRANIUM_RELEASE" || !strings.Contains(got[0].Message, "malformed") {
		t.Errorf("a malformed release answer: %v", got)
	}
	if got := releaseWarnings(t, "SPOIL"); len(got) != 1 || got[0].Code != "VIBRANIUM_RELEASE" || !strings.Contains(got[0].Message, "the release broke") {
		t.Errorf("a refused release: %v", got)
	}
}

// releaseWarnings checks a project whose file the fake vc releases as name says, and gives its
// warnings; the sidecar must outlive the failed release.
func releaseWarnings(t *testing.T, name string) []Warning {
	t.Helper()
	var warned []Warning
	p, err := Open(ProjectOptions{Root: here(t), Env: fakeEnv(t, "serve"), OnWarning: func(w Warning) { warned = append(warned, w) }})
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = p.Close() }()
	if _, err := p.Check(context.Background()); err != nil {
		t.Fatal(err)
	}
	first := p.side
	_ = p.Add(TestFile(name).Tests(Test("t").Call("a")))
	if _, err := p.Check(context.Background()); err != nil || p.side != first {
		t.Errorf("%s: %v, retired %v", name, err, p.side != first)
	}
	return warned
}

func TestAMalformedPinnedCompileStillReleasesItsPin(t *testing.T) {
	p := opened(t, here(t))
	_ = p.Add(TestFile("MANGLE").Tests(Test("t").Call("a")), "mangle_test.go")
	var protocol *ProtocolError
	for range MostPinned + 1 {
		if _, err := p.Check(context.Background()); !errors.As(err, &protocol) {
			t.Fatalf("got %v", err)
		}
	}
	other := opened(t, here(t))
	_ = other.Add(TestFile("NOHANDLE").Tests(Test("t").Call("a")), "nohandle_test.go")
	if _, err := other.Check(context.Background()); !errors.As(err, &protocol) || !strings.Contains(err.Error(), "no program handle") {
		t.Errorf("no handle: %v", err)
	}
}

func TestEachCallerWaitsForTheStartUnderItsOwnContext(t *testing.T) {
	p, err := Open(ProjectOptions{Root: t.TempDir(), Env: fakeEnv(t, "slowstart")})
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = p.Close() }()
	first, cancel := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancel()
	begun := time.Now()
	if _, err := p.Check(first); !errors.Is(err, context.DeadlineExceeded) || time.Since(begun) > 300*time.Millisecond {
		t.Errorf("the first caller: %v after %s", err, time.Since(begun))
	}
	begun = time.Now()
	if v := p.VCVersion(); v != "" || time.Since(begun) > 100*time.Millisecond {
		t.Errorf("VCVersion while starting: %q after %s", v, time.Since(begun))
	}
	if _, err := p.Check(context.Background()); err != nil || p.VCVersion() == "" {
		t.Errorf("the next caller: %v", err)
	}
}

func TestAFailedStartIsTriedAgain(t *testing.T) {
	p, err := Open(ProjectOptions{Root: t.TempDir(), Env: fakeEnv(t, "exit")})
	if err != nil {
		t.Fatal(err)
	}
	var sidecar *SidecarError
	for range 2 {
		if _, err := p.Check(context.Background()); !errors.As(err, &sidecar) {
			t.Errorf("got %v", err)
		}
	}
}
