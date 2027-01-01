package vc

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
)

// Run starts a run in the background. Cancelling ctx stops it as one Ctrl-C does, and Wait gives
// an error wrapping ErrCancelled once vc has stopped it. Options that cannot go together are an
// *OptionError at once.
func (p *Project) Run(ctx context.Context, opts RunOptions) (*Run, error) {
	if opts.Failed && p.hasFiles() {
		return nil, &OptionError{Option: "Failed", Message: "it reruns the tests that failed in the last run of the files " +
			"on disk, which the builders' files may not match, so it cannot be used once Add has added files: rerun " +
			"failures with Select (their test IDs), or from a project with no code files"}
	}
	if _, err := runRequest(opts, "", ""); err != nil {
		return nil, err
	}
	p.mu.Lock()
	p.runs++
	r := newRun(fmt.Sprintf("sdk-%d", p.runs))
	p.mu.Unlock()
	go func() {
		diagnostics, err := p.execute(ctx, r, opts)
		if err == nil && ctx.Err() != nil {
			err = cancelled(ctx)
		}
		r.settle(diagnostics, err)
	}()
	return r, nil
}

func cancelled(ctx context.Context) error {
	return fmt.Errorf("%w: %w", ErrCancelled, context.Cause(ctx))
}

// execute compiles the added files, when there are any, and runs them.
func (p *Project) execute(ctx context.Context, r *Run, opts RunOptions) ([]Diagnostic, error) {
	var diagnostics []Diagnostic
	run := func(prog program, e engine) error {
		diagnostics = prog.diagnostics
		req, err := runRequest(opts, prog.handle, r.Handle)
		if err != nil {
			return err
		}
		return p.stream(ctx, e, req, r)
	}
	var err error
	if p.hasFiles() {
		err = p.withProgram(ctx, true, run)
	} else {
		var e engine
		if e, err = p.engine(ctx); err == nil {
			err = run(program{}, e)
		}
	}
	if errors.Is(err, context.Canceled) || errors.Is(err, context.DeadlineExceeded) {
		err = cancelled(ctx)
	}
	return diagnostics, err
}

// stream sends the run and hands each event to r until vc answers. Once sent, a cancelled ctx,
// an event that cannot be read, sends engine/cancel for the run (D1062, D1064–D1068).
func (p *Project) stream(ctx context.Context, e engine, req *enginev1.RunRequest, r *Run) error {
	params, err := toJSON.Marshal(req)
	if err != nil {
		return err
	}
	sent, finished := make(chan struct{}), make(chan struct{})
	defer close(finished)
	stop := func() { go p.stop(e, req.GetHandle()) }
	go func() {
		select {
		case <-sent:
		case <-finished:
			return
		}
		select {
		case <-ctx.Done():
			stop()
		case <-finished:
		}
	}()
	onEvent := func(raw json.RawMessage) error {
		failed := readEvent(raw, r)
		if failed != nil {
			stop()
		}
		return failed
	}
	_, err = e.rpc.Stream(ctx, "engine/run", json.RawMessage(params), onEvent, func() { close(sent) })
	return public(err)
}

// readEvent reads one engine/runEvent notification into r; a note with no event is skipped, and
// a kind this SDK does not know (a newer vc) is dropped (D1054).
func readEvent(raw json.RawMessage, r *Run) error {
	var note struct {
		Event json.RawMessage `json:"event"`
	}
	if err := json.Unmarshal(raw, &note); err != nil || len(note.Event) == 0 || string(note.Event) == "null" {
		return nil
	}
	resp := &enginev1.RunResponse{}
	if err := decode(note.Event, resp); err != nil {
		return err
	}
	if e := resp.GetEvent(); e != nil {
		r.push(e)
	}
	return nil
}

// stop cancels a run by its handle. A run vc no longer knows, or a lost sidecar, has ended;
// any other refusal is a VIBRANIUM_CANCEL warning (D1109, D1116).
func (p *Project) stop(e engine, handle string) {
	err := e.call(context.Background(), "engine/cancel",
		&enginev1.CancelRequest{Run: handle, Level: enginev1.CancelLevel_CANCEL_LEVEL_STOP}, &enginev1.CancelResponse{})
	var lost *ConnectionLostError
	var engineErr *EngineError
	switch {
	case err == nil, errors.As(err, &lost):
	case errors.As(err, &engineErr) && engineErr.ConnectCode == "not_found":
	default:
		p.warn("VIBRANIUM_CANCEL", fmt.Sprintf("vc could not cancel run %s: %v", handle, err))
	}
}
