package vc

import (
	"encoding/json"
	"errors"
	"iter"
	"strconv"
	"sync"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/gen/resultsv1"
)

// ErrCancelled is a run that its context cancelled; the error Wait gives wraps it and the
// context's cause.
var ErrCancelled = errors.New("the run was cancelled")

type (
	// SummaryResult is a summarised test's summary (D1323).
	SummaryResult = resultsv1.Summary
	// Conversation is a looped call's conversation (D1368).
	Conversation = enginev1.Conversed
)

// RunOptions are a run's selection and overrides, and the `vc run` flags it takes.
type RunOptions struct {
	PlanOptions
	// Seed is the run's seed, a decimal uint64; "" lets vc choose.
	Seed        string
	Concurrency int
	Bail        bool
	// Failed reruns the last run's failures; it cannot go with added files.
	Failed  bool
	NoCache bool
	Strict  bool
	// Record is nil for the engine's default, which records.
	Record  *bool
	Reports []string
	Out     string
}

// Event is one run event, as `vc run --reporter json` streams it: its kind ("testFinished",
// "checkEvaluated", …), its number and its data as protobuf JSON (D1054).
type Event struct {
	Type string
	Seq  uint64
	Data json.RawMessage
}

// RunStatus is how a run ended: "passed", "failed", "cancelled" or "unknown".
type RunStatus string

var statuses = map[resultsv1.RunStatus]RunStatus{
	resultsv1.RunStatus_RUN_STATUS_PASSED: "passed", resultsv1.RunStatus_RUN_STATUS_FAILED: "failed",
	resultsv1.RunStatus_RUN_STATUS_CANCELLED: "cancelled",
}

// Totals count a run's tests by outcome; SummariesFailed counts summaries whose gates failed.
type Totals struct {
	Passed, Failed, Blocked, Flaky, Skipped, AllowedFailures, SummariesFailed int
}

// RunResult is how a run ended, with the compile's warnings, summaries and conversations.
type RunResult struct {
	Status        RunStatus
	OK            bool
	Totals        Totals
	Diagnostics   []Diagnostic
	Summaries     []*SummaryResult
	Conversations []*Conversation
}

// Run is a run going on in the background.
type Run struct {
	// Handle is the name vc knows the run by (sdk-<n>).
	Handle string

	mu       sync.Mutex
	events   []Event
	changed  chan struct{}
	finished *enginev1.RunFinished
	result   RunResult
	done     chan struct{}
	err      error
}

func newRun(handle string) *Run {
	return &Run{Handle: handle, changed: make(chan struct{}), done: make(chan struct{})}
}

// push keeps an event and what the result needs from it.
func (r *Run) push(e *enginev1.RunEvent) {
	kind := e.ProtoReflect().WhichOneof(e.ProtoReflect().Descriptor().Oneofs().ByName("kind"))
	if kind == nil {
		return
	}
	data, _ := toJSON.Marshal(e.ProtoReflect().Get(kind).Message().Interface())
	r.mu.Lock()
	defer r.mu.Unlock()
	if f := e.GetRunFinished(); f != nil {
		r.finished = f
	}
	if s := e.GetSummaryFinished(); s != nil {
		r.result.Summaries = append(r.result.Summaries, s.GetSummary())
	}
	if c := e.GetConversed(); c != nil {
		r.result.Conversations = append(r.result.Conversations, c)
	}
	r.events = append(r.events, Event{Type: kind.JSONName(), Seq: e.GetSeq(), Data: data})
	close(r.changed)
	r.changed = make(chan struct{})
}

// settle ends the run with its result or error.
func (r *Run) settle(diagnostics []Diagnostic, err error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.result.Diagnostics, r.err = diagnostics, err
	if f := r.finished; f != nil {
		status, ok := statuses[f.GetStatus()]
		if !ok {
			status = "unknown"
		}
		t := f.GetTotals()
		r.result.Status, r.result.OK = status, status == "passed"
		r.result.Totals = Totals{int(t.GetPassed()), int(t.GetFailed()), int(t.GetBlocked()), int(t.GetFlaky()),
			int(t.GetSkipped()), int(t.GetAllowedFailures()), int(t.GetSummariesFailed())}
	} else {
		r.result.Status = "unknown"
	}
	close(r.done)
}

// Done is closed once the run has ended.
func (r *Run) Done() <-chan struct{} { return r.done }

// Wait waits for the run to end: its result, or what stopped it (an error wrapping ErrCancelled
// once its context was cancelled and vc stopped it).
func (r *Run) Wait() (*RunResult, error) {
	<-r.done
	if r.err != nil {
		return nil, r.err
	}
	result := r.result
	return &result, nil
}

// Events are every event of the run from its start, then each as it comes; they end with the run.
func (r *Run) Events() iter.Seq[Event] {
	return func(yield func(Event) bool) {
		for seen, more := 0, true; more; {
			var items []Event
			items, more = r.next(seen)
			if !yieldAll(items, yield) {
				return
			}
			seen += len(items)
		}
	}
}

func yieldAll(items []Event, yield func(Event) bool) bool {
	for _, e := range items {
		if !yield(e) {
			return false
		}
	}
	return true
}

// next are the events after the first seen, waiting for one when there are none yet; more is
// false once the run has ended and every event was given.
func (r *Run) next(seen int) ([]Event, bool) {
	for {
		r.mu.Lock()
		items, wait := r.events[seen:], r.changed
		r.mu.Unlock()
		if len(items) > 0 {
			return items, true
		}
		select {
		case <-wait:
		case <-r.done:
			if r.drained(seen) {
				return nil, false
			}
		}
	}
}

func (r *Run) drained(seen int) bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	return seen >= len(r.events)
}

func runRequest(opts RunOptions, program, handle string) (*enginev1.RunRequest, error) {
	plan := planRequest(opts.PlanOptions, program)
	req := &enginev1.RunRequest{Selection: plan.Selection, Profiles: plan.Profiles, Sets: plan.Sets, Repeat: plan.Repeat,
		Program: program, Handle: handle, Bail: opts.Bail, Failed: opts.Failed, NoCache: opts.NoCache, Strict: opts.Strict,
		Record: opts.Record, Reports: opts.Reports, Out: opts.Out}
	if opts.Seed != "" {
		seed, err := strconv.ParseUint(opts.Seed, 10, 64)
		if err != nil {
			return nil, &OptionError{Option: "Seed", Message: opts.Seed + " is not a decimal uint64"}
		}
		req.Seed = &seed
	}
	if opts.Concurrency > 0 {
		n := uint32(opts.Concurrency) //nolint:gosec // a concurrency, far below 2^32
		req.Concurrency = &n
	}
	return req, nil
}
