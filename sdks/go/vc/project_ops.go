package vc

import (
	"context"
	"errors"
	"fmt"
	"strconv"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/yamlin"
)

// program is a compiled program's handle ("" when the compile built none) and its diagnostics.
type program struct {
	handle      string
	diagnostics []Diagnostic
}

// withProgram compiles the added files under a pinned handle, uses it, and releases it; with
// needed, a compile that builds no program is a *CompileError.
func (p *Project) withProgram(ctx context.Context, needed bool, use func(program, engine) error) error {
	select {
	case p.pins <- struct{}{}:
		defer func() { <-p.pins }()
	case <-ctx.Done():
		return ctx.Err()
	}
	e, err := p.engine(ctx)
	if err != nil {
		return err
	}
	texts, sites := p.overlays()
	resp, err := e.compile(ctx, texts, true)
	if err != nil {
		return err
	}
	prog := program{handle: resp.GetProgram(), diagnostics: mapDiagnostics(resp.GetDiagnostics(), sites)}
	if prog.handle != "" {
		defer p.releaseProgram(e, prog.handle)
	}
	if err := ctx.Err(); err != nil {
		return err
	}
	if needed && prog.handle == "" {
		return &CompileError{Diagnostics: prog.diagnostics}
	}
	return use(prog, e)
}

// releaseProgram drops a handle. Only a lost connection retires the sidecar: a handle vc no
// longer holds is quiet, and any other refusal is a VIBRANIUM_RELEASE warning, so one failed
// release cannot end the runs, calls and callbacks that share the sidecar.
func (p *Project) releaseProgram(e engine, handle string) {
	err := e.release(context.Background(), handle)
	var lost *ConnectionLostError
	var engineErr *EngineError
	switch {
	case err == nil:
	case errors.As(err, &lost):
		p.retire(e.rpc)
	case errors.As(err, &engineErr) && engineErr.ConnectCode == "not_found":
	default:
		p.warn("VIBRANIUM_RELEASE", fmt.Sprintf("vc could not release program %s: %v", handle, err))
	}
}

func (p *Project) hasFiles() bool {
	p.mu.Lock()
	defer p.mu.Unlock()
	return len(p.files) > 0
}

// Check compiles the project with the added files, as `vc check` does, and gives every
// diagnostic.
func (p *Project) Check(ctx context.Context) ([]Diagnostic, error) {
	if !p.hasFiles() {
		e, err := p.engine(ctx)
		if err != nil {
			return nil, err
		}
		resp, err := e.compile(ctx, map[string]string{}, false)
		if err != nil {
			return nil, err
		}
		return mapDiagnostics(resp.GetDiagnostics(), nil), nil
	}
	var out []Diagnostic
	err := p.withProgram(ctx, false, func(prog program, _ engine) error {
		out = prog.diagnostics
		return nil
	})
	return out, err
}

// Plan is the test instances a run with these options would run, in order; a *CompileError when
// the added files do not compile.
func (p *Project) Plan(ctx context.Context, opts PlanOptions) (*Plan, error) {
	var out *Plan
	plan := func(prog program, e engine) error {
		resp, err := e.plan(ctx, planRequest(opts, prog.handle))
		out = planOf(resp, prog.diagnostics)
		return err
	}
	if p.hasFiles() {
		return out, p.withProgram(ctx, true, plan)
	}
	e, err := p.engine(ctx)
	if err != nil {
		return nil, err
	}
	return out, plan(program{}, e)
}

// Export is the added files as `vc` would format them, and the work only this process can run.
func (p *Project) Export(ctx context.Context) (*Export, error) {
	var out *Export
	err := p.withProgram(ctx, true, func(prog program, e engine) error {
		resp, err := e.export(ctx, prog.handle)
		if err != nil {
			return err
		}
		out = &Export{Files: resp.GetFiles(), Diagnostics: prog.diagnostics}
		for _, cut := range resp.GetRunnerOnly() {
			out.RunnerOnly = append(out.RunnerOnly, p.runnerOnly(cut))
		}
		return nil
	})
	return out, err
}

func (p *Project) runnerOnly(cut *enginev1.RunnerOnly) RunnerOnly {
	out := RunnerOnly{Path: cut.GetPath(), Test: cut.GetTest()}
	for _, id := range cut.GetCallbacks() {
		if entry, ok := p.callbacks.get(id); ok {
			out.Callbacks = append(out.Callbacks, entry)
		}
	}
	return out
}

// Call sends one api as `vc call` does, with vars as its `name=value` vars.
func (p *Project) Call(ctx context.Context, api string, vars Map, opts ...CallOptions) (*CallResult, error) {
	var o CallOptions
	if len(opts) > 0 {
		o = opts[0]
	}
	list, err := varList(vars)
	if err != nil {
		return nil, err
	}
	e, err := p.engine(ctx)
	if err != nil {
		return nil, err
	}
	req := &enginev1.CallRequest{Api: api, Vars: list, Keep: o.Keep, Profiles: o.Profile, Sets: setList(o.Sets)}
	resp, err := e.callAPI(ctx, req)
	if err != nil {
		return nil, err
	}
	return callResult(resp), nil
}

// ListRuns is the run history, newest first.
func (p *Project) ListRuns(ctx context.Context, opts ListRunsOptions) ([]*RunSummary, error) {
	e, err := p.engine(ctx)
	if err != nil {
		return nil, err
	}
	req := &enginev1.ListRunsRequest{Limit: uint32(max(opts.Limit, 0)), Kind: optionalText(opts.Kind), //nolint:gosec // a count
		Profile: optionalText(opts.Profile), Branch: optionalText(opts.Branch), Schedule: optionalText(opts.Schedule)}
	resp, err := e.listRuns(ctx, req)
	if err != nil {
		return nil, err
	}
	return resp.GetRuns(), nil
}

// GetRun is one run of the history with its tests; the last run when id is "".
func (p *Project) GetRun(ctx context.Context, id string) (*RunDetail, error) {
	req := &enginev1.GetRunRequest{}
	if id != "" {
		n, err := strconv.ParseUint(id, 10, 64)
		if err != nil {
			return nil, &OptionError{Option: "id", Message: id + " is not a run number"}
		}
		req.Id = &n
	}
	e, err := p.engine(ctx)
	if err != nil {
		return nil, err
	}
	return e.getRun(ctx, req)
}

// SourceMap is the `.map.json` text (D1081) of the added file at path, the overlay path Export
// names it by, for the text Export gave it: its lines mapped to the builder calls in its Go file
// that wrote them, so a diagnostic on the built file points at the Go line. False when no added
// file is at path.
func (p *Project) SourceMap(path, text string) (string, bool, error) {
	p.mu.Lock()
	added, ok := p.files[path]
	p.mu.Unlock()
	if !ok {
		return "", false, nil
	}
	exported, err := yamlin.Load(text)
	if err != nil {
		return "", true, fmt.Errorf("%s: %w", path, err)
	}
	lines, err := mapLines(text, exported, added.built.Tree, added.built.Sites.within(p.inFile(added.source)))
	if err != nil {
		return "", true, fmt.Errorf("%s: %w", path, err)
	}
	mapped, err := mapJSON(added.source, lines)
	return mapped, true, err
}

// inFile reports whether a call site lies in the Go file at the project path source, each file
// resolved once.
func (p *Project) inFile(source string) func(CallSite) bool {
	seen := map[string]bool{}
	return func(site CallSite) bool {
		in, ok := seen[site.File]
		if !ok {
			rel, err := p.inside(site.File)
			in = err == nil && rel == source
			seen[site.File] = in
		}
		return in
	}
}
