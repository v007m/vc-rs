package vctest

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/v007m/vc-rs/sdks/go/vc"
)

// Config is the file that marks a project's root.
const Config = "vibranium.config.yaml"

// DefaultTimeout is how long one test instance may take when Options.Timeout is 0 (D1123).
const DefaultTimeout = 300 * time.Second

// Options are the project a test drives and what Run runs of it.
type Options struct {
	// Root is where vibranium.config.yaml is; when empty, the nearest folder at or above the
	// package's folder that holds one.
	Root string
	// Files are code files to add, each at the overlay its Go file gives.
	Files []vc.File
	// Select are the CLI's selectors; by default the Files' IDs, or the whole project when
	// Files is empty.
	Select  []string
	Tags    []string
	Profile []string
	Sets    map[string]string
	// Env is the sidecar's environment, VIBRANIUM_BIN included; nil means os.Environ().
	Env []string
	// Timeout is how long each instance may take; 0 means DefaultTimeout. It is cut to end 5 s
	// before the test binary's -timeout.
	Timeout time.Duration
}

// Project is the project opts name, with its Files added, closed when tb ends.
func Project(tb testing.TB, opts Options) *vc.Project {
	tb.Helper()
	p, err := open(opts, nil)
	if err != nil {
		tb.Fatal(err)
	}
	tb.Cleanup(func() { _ = p.Close() })
	return p
}

func open(opts Options, onError func(error, vc.CallbackEntry)) (*vc.Project, error) {
	root, err := rootOf(opts.Root)
	if err != nil {
		return nil, err
	}
	p, err := vc.Open(vc.ProjectOptions{Root: root, Profile: opts.Profile, Sets: opts.Sets, Env: opts.Env, OnCallbackError: onError})
	if err != nil {
		return nil, err
	}
	for _, f := range opts.Files {
		if err := p.Add(f); err != nil {
			return nil, errors.Join(err, p.Close())
		}
	}
	return p, nil
}

// rootOf is root, or the nearest folder at or above the working directory with Config.
func rootOf(root string) (string, error) {
	if root != "" {
		return root, nil
	}
	start, err := os.Getwd()
	if err != nil {
		return "", err
	}
	for dir := start; ; dir = filepath.Dir(dir) {
		if info, err := os.Stat(filepath.Join(dir, Config)); err == nil && !info.IsDir() {
			return dir, nil
		}
		if filepath.Dir(dir) == dir {
			return "", fmt.Errorf("no %s at or above %s: set Options.Root", Config, start)
		}
	}
}

// wait is how long an instance may take: the timeout, cut to end 5 s before t's deadline.
func (o Options) wait(t *testing.T) time.Duration {
	wait := o.Timeout
	if wait <= 0 {
		wait = DefaultTimeout
	}
	if deadline, ok := t.Deadline(); ok {
		wait = min(wait, time.Until(deadline)-5*time.Second)
	}
	return max(wait, time.Second)
}
