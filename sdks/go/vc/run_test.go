package vc

import (
	"context"
	"errors"
	"strings"
	"testing"
	"time"
)

func runOf(t *testing.T, p *Project, ctx context.Context, opts RunOptions) (*Run, *RunResult, error) {
	t.Helper()
	r, err := p.Run(ctx, opts)
	if err != nil {
		t.Fatalf("Run: %v", err)
	}
	result, err := r.Wait()
	return r, result, err
}

func selecting(ids ...string) RunOptions {
	return RunOptions{PlanOptions: PlanOptions{Selection: Selection{Select: ids}}}
}

func types(r *Run) string {
	var out []string
	for e := range r.Events() {
		out = append(out, e.Type)
	}
	return strings.Join(out, " ")
}

func TestARunStreamsItsEventsAndEndsWithItsResult(t *testing.T) {
	p := opened(t, t.TempDir())
	opts := selecting("ok", "empty")
	opts.Seed, opts.Concurrency, opts.Reports, opts.Bail = "7", 3, []string{"ctrf"}, true
	r, result, err := runOf(t, p, context.Background(), opts)
	if err != nil || !result.OK || result.Status != "passed" || result.Totals.Passed != 2 {
		t.Fatalf("got %+v %v", result, err)
	}
	if got := types(r); got != "warned runFinished" {
		t.Errorf("events %s", got)
	}
	var first Event
	for e := range r.Events() {
		first = e
		break
	}
	for _, want := range []string{`\"handle\":\"sdk-1\"`, `\"seed\":\"7\"`, `\"concurrency\":3`, `\"reports\":[\"ctrf\"]`, `\"bail\":true`} {
		if !strings.Contains(string(first.Data), want) || first.Seq != 1 {
			t.Errorf("the first event %d %s lacks %s", first.Seq, first.Data, want)
		}
	}
}

func TestARunKeepsItsSummariesAndConversations(t *testing.T) {
	p := opened(t, t.TempDir())
	_, failed, err := runOf(t, p, context.Background(), selecting("summarised"))
	if err != nil || failed.OK || failed.Status != "failed" || len(failed.Summaries) != 1 || failed.Summaries[0].GetTest() != "a.b#summarised" {
		t.Errorf("summarised: %+v %v", failed, err)
	}
	r, looped, err := runOf(t, p, context.Background(), selecting("looped"))
	if err != nil || len(looped.Conversations) != 1 || looped.Conversations[0].GetAction().GetLabel() != "chat" || r.Handle != "sdk-2" {
		t.Errorf("looped: %+v %v", looped, err)
	}
}

func TestARunOfAddedFilesRunsTheirProgram(t *testing.T) {
	p := opened(t, here(t))
	_ = p.Add(TestFile("").Tests(Test("t").Call("a").Tags("WARN")))
	r, result, err := runOf(t, p, context.Background(), selecting("ok"))
	if err != nil || len(result.Diagnostics) != 1 {
		t.Fatalf("got %+v %v", result, err)
	}
	for e := range r.Events() {
		if !strings.Contains(string(e.Data), `\"program\":\"p`) {
			t.Errorf("the run was not of the program: %s", e.Data)
		}
		break
	}
	var option *OptionError
	if _, err := p.Run(context.Background(), RunOptions{Failed: true}); !errors.As(err, &option) || option.Option != "Failed" {
		t.Errorf("Failed with files: %v", err)
	}
	if _, err := p.Run(context.Background(), RunOptions{Seed: "-1"}); !errors.As(err, &option) || option.Option != "Seed" {
		t.Errorf("a bad seed: %v", err)
	}
}

func TestRunErrorsArePublic(t *testing.T) {
	p := opened(t, t.TempDir())
	var engineErr *EngineError
	if _, _, err := runOf(t, p, context.Background(), selecting("rejects")); !errors.As(err, &engineErr) || engineErr.ConnectCode != "invalid_argument" {
		t.Errorf("rejects: %v", err)
	}
	var protocol *ProtocolError
	if _, _, err := runOf(t, p, context.Background(), selecting("malformed")); !errors.As(err, &protocol) || !strings.Contains(err.Error(), "malformed") {
		t.Errorf("malformed: %v", err)
	}
}

func TestCancellingTheContextStopsTheRunOnceVcHasStoppedIt(t *testing.T) {
	p := opened(t, t.TempDir())
	ctx, cancel := context.WithCancel(context.Background())
	r, err := p.Run(ctx, selecting("hang"))
	if err != nil {
		t.Fatal(err)
	}
	for range r.Events() {
		break
	}
	cancel()
	if _, waited := r.Wait(); !errors.Is(waited, ErrCancelled) || !errors.Is(waited, context.Canceled) {
		t.Errorf("got %v", waited)
	}
	if got := types(r); got != "warned runFinished" {
		t.Errorf("events %s", got)
	}
	_, _, err = runOf(t, p, ctx, selecting("ok"))
	if !errors.Is(err, ErrCancelled) {
		t.Errorf("a run with an ended context: %v", err)
	}
}

func TestARefusedCancelIsAWarning(t *testing.T) {
	warned := make(chan Warning, 1)
	p, err := Open(ProjectOptions{Root: t.TempDir(), Env: append(fakeEnv(t, "serve"), "FAKE_VC_CANCEL_ERROR=internal"),
		OnWarning: func(w Warning) { warned <- w }})
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = p.Close() }()
	ctx, cancel := context.WithCancel(context.Background())
	r, _ := p.Run(ctx, selecting("hang"))
	for range r.Events() {
		break
	}
	cancel()
	_, _ = r.Wait()
	select {
	case w := <-warned:
		if w.Code != "VIBRANIUM_CANCEL" || !strings.Contains(w.Message, "vc could not cancel run sdk-1: cancel refused") {
			t.Errorf("got %+v", w)
		}
	case <-time.After(5 * time.Second):
		t.Error("no warning")
	}
}

func TestEventsHaveTypedReaders(t *testing.T) {
	p := opened(t, t.TempDir())
	r, _, _ := runOf(t, p, context.Background(), selecting("summarised"))
	if got := countEvents(r, func(e Event) bool { s, ok := e.Summary(); return ok && s.GetTest() == "a.b#summarised" }); got != 1 {
		t.Errorf("summaries %d", got)
	}
	if got := countEvents(r, func(e Event) bool { _, ok := e.Conversation(); return ok }); got != 0 {
		t.Errorf("conversations in a summarised run %d", got)
	}
	r, _, _ = runOf(t, p, context.Background(), selecting("looped"))
	if got := countEvents(r, func(e Event) bool { c, ok := e.Conversation(); return ok && c.GetAction().GetLabel() == "chat" }); got != 1 {
		t.Errorf("chats %d", got)
	}
	if got := countEvents(r, func(e Event) bool { _, ok := e.Test(); return ok }); got != 0 {
		t.Errorf("tests %d", got)
	}
	finished := Event{Type: "testFinished", Data: []byte(`{"test":{"id":"a#b","status":"TEST_STATUS_PASSED"}}`)}
	if test, ok := finished.Test(); !ok || test.GetId() != "a#b" {
		t.Errorf("got %v %v", test, ok)
	}
}

func countEvents(r *Run, match func(Event) bool) int {
	n := 0
	for e := range r.Events() {
		if match(e) {
			n++
		}
	}
	return n
}
