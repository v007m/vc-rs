package main

import (
	"context"
	"fmt"
	"io"
	"os"
	"os/exec"
	"strings"

	"github.com/v007m/vc-rs/sdks/go/internal/buildstatus"
)

// say writes one line of the build's report; a report that cannot be written is not the build's
// failure.
func say(out io.Writer, format string, args ...any) {
	_, _ = fmt.Fprintf(out, format+"\n", args...)
}

// build clears the Go build folder, runs the build entries and reports what they wrote.
func build(ctx context.Context, root string, portable bool, out io.Writer) int {
	if err := clearBuild(root); err != nil {
		say(out, "error: %v", err)
		return buildFailed
	}
	for _, f := range frozen(root) {
		say(out, "warning: %s:%d calls %s while the tests load, so the build freezes its value; "+
			"use vc.Fake.* for a value per run, or ${now} for the time", f.file, f.line, f.call)
	}
	packages, err := entries(ctx, root)
	if err != nil {
		say(out, "error: %v", err)
		return buildFailed
	}
	if len(packages) == 0 {
		return report(nil, portable, out)
	}
	dir, err := os.MkdirTemp("", "vibranium-build-")
	if err != nil {
		say(out, "error: %v", err)
		return buildFailed
	}
	defer func() { _ = os.RemoveAll(dir) }()
	if said, testErr := goTest(ctx, root, dir); testErr != nil {
		say(out, "%s\nerror: go test did not build the code tests: %v", said, testErr)
		return buildFailed
	}
	statuses, err := buildstatus.Read(dir)
	if err != nil {
		say(out, "error: %v", err)
		return buildFailed
	}
	return report(statuses, portable, out)
}

// goTest runs the build entries, the test functions named TestVibranium…, in every package.
func goTest(ctx context.Context, root, dir string) (string, error) {
	cmd := exec.CommandContext(ctx, "go", "test", "-count=1", "-run", "^TestVibranium", "./...")
	cmd.Dir = root
	cmd.Env = append(os.Environ(), buildstatus.Env+"="+dir)
	said, err := cmd.CombinedOutput()
	return strings.TrimRight(string(said), "\n"), err
}

// tally is what the build entries did, all told.
type tally struct {
	failed     bool
	files      int
	runnerOnly int
	seen       map[string]bool
	said       map[string]bool
}

// report prints each build's lines and folds their statuses into the exit code.
func report(statuses []buildstatus.Status, portable bool, out io.Writer) int {
	t := tally{seen: map[string]bool{}, said: map[string]bool{}}
	for _, s := range statuses {
		t.print(s.Lines, out)
		t.add(s, out)
	}
	switch {
	case t.failed:
		return buildFailed
	case portable && t.runnerOnly > 0:
		say(out, "error: --portable: %d left out, as only the test runner runs them", t.runnerOnly)
		say(out, "built %d file%s into %s", t.files, plural(t.files), buildstatus.Root)
		return runnerOnly
	}
	say(out, "built %d file%s into %s", t.files, plural(t.files), buildstatus.Root)
	return built
}

// print writes each line once: every package's build compiles the whole project, so an error in
// a YAML file comes back from each of them.
func (t *tally) print(lines []string, out io.Writer) {
	for _, line := range lines {
		if !t.said[line] {
			t.said[line] = true
			say(out, "%s", line)
		}
	}
}

// add counts one build's status; a path two builds wrote fails the build.
func (t *tally) add(s buildstatus.Status, out io.Writer) {
	t.failed = t.failed || s.Failed
	t.runnerOnly += s.RunnerOnly
	for _, path := range s.Written {
		if t.seen[path] {
			say(out, "error: two build entries write %s; add each file in one TestVibranium function", path)
			t.failed = true
		}
		t.seen[path] = true
		if !strings.HasSuffix(path, ".map.json") {
			t.files++
		}
	}
}

func plural(n int) string {
	if n == 1 {
		return ""
	}
	return "s"
}
