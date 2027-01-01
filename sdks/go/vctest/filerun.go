package vctest

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"sync"
	"time"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/gen/resultsv1"
	"github.com/v007m/vc-rs/sdks/go/vc"
	"google.golang.org/protobuf/encoding/protojson"
	"google.golang.org/protobuf/proto"
)

// session is one Run call: its project and the inline functions' failures so far.
type session struct {
	opts Options
	p    *vc.Project

	mu     sync.Mutex
	failed []*vc.CallbackError
}

func (s *session) thrown(err error, _ vc.CallbackEntry) {
	var failed *vc.CallbackError
	if errors.As(err, &failed) {
		s.mu.Lock()
		s.failed = append(s.failed, failed)
		s.mu.Unlock()
	}
}

// outcome is an instance's result, or why there is none.
type outcome struct {
	test *resultsv1.Test
	why  string
}

// fileRun is one run of a vc test file's chosen instances; each subtest waits for its own slot.
type fileRun struct {
	s      *session
	f      file
	mu     sync.Mutex
	chosen map[key]bool
	slots  map[key]chan outcome
	run    *vc.Run
	cancel context.CancelFunc
	// waited is the wait that ran out and cancelled the run; 0 while none has.
	waited time.Duration
	// progress is when the run last gave a result, or when it started.
	progress time.Time
}

func newFileRun(s *session, f file) *fileRun {
	return &fileRun{s: s, f: f, chosen: map[key]bool{}, slots: map[key]chan outcome{}}
}

func (fr *fileRun) choose(inst instance) {
	fr.mu.Lock()
	defer fr.mu.Unlock()
	fr.chosen[inst.key] = true
	fr.slots[inst.key] = make(chan outcome, 1)
}

// start starts one unrecorded run of the chosen instances, if -run kept any.
func (fr *fileRun) start() {
	fr.mu.Lock()
	defer fr.mu.Unlock()
	if len(fr.chosen) == 0 {
		return
	}
	ctx, cancel := context.WithCancel(context.Background())
	record := false
	opts := vc.RunOptions{PlanOptions: vc.PlanOptions{Selection: vc.Selection{Select: selectors(fr.f, fr.chosen)}}, Record: &record}
	r, err := fr.s.p.Run(ctx, opts)
	if err != nil {
		cancel()
		fill(fr.slots, err.Error(), 0)
		return
	}
	fr.run, fr.cancel, fr.progress = r, cancel, time.Now()
	waiting := make(map[key]chan outcome, len(fr.slots))
	for k, slot := range fr.slots {
		waiting[k] = slot
	}
	go fr.stream(r, waiting)
}

// settle waits for the instance's result. vc runs a file's instances in one run, so, as
// pytest's per-item wait does, the wait counts from the run's last result (or its start), not
// from when this subtest resumed; when it runs out, the run is cancelled (D1899).
func (fr *fileRun) settle(inst instance, wait time.Duration) outcome {
	fr.mu.Lock()
	slot := fr.slots[inst.key]
	fr.mu.Unlock()
	for {
		left, cancel := fr.left(wait)
		timer := time.NewTimer(left)
		select {
		case o := <-slot:
			timer.Stop()
			return o
		case <-timer.C:
		}
		if again, _ := fr.left(wait); again > 0 {
			continue
		}
		fr.timedOut(wait, cancel)
		return outcome{why: waitText(inst.test, wait)}
	}
}

// left is how much of wait remains since the run's last progress, and the run's cancel.
func (fr *fileRun) left(wait time.Duration) (time.Duration, context.CancelFunc) {
	fr.mu.Lock()
	defer fr.mu.Unlock()
	if fr.progress.IsZero() {
		fr.progress = time.Now()
	}
	return time.Until(fr.progress.Add(wait)), fr.cancel
}

// timedOut records the wait that ran out and cancels the run.
func (fr *fileRun) timedOut(wait time.Duration, cancel context.CancelFunc) {
	fr.mu.Lock()
	if fr.waited == 0 {
		fr.waited = wait
	}
	fr.mu.Unlock()
	if cancel != nil {
		cancel()
	}
}

// cancelledSkip is the skip reason vc gives an instance a cancelled run cut.
const cancelledSkip = "cancelled"

// outcomeOf is a finished test's outcome. Once an instance's wait has run out, the cancel makes
// vc skip the file's unfinished instances as "cancelled"; those get the wait message (D1908).
func (fr *fileRun) outcomeOf(test *resultsv1.Test) outcome {
	fr.mu.Lock()
	waited := fr.waited
	fr.mu.Unlock()
	if waited > 0 && test.GetStatus() == resultsv1.TestStatus_TEST_STATUS_SKIPPED && test.GetSkipReason() == cancelledSkip {
		return outcome{why: waitText(test.GetId(), waited)}
	}
	return outcome{test: test}
}

func waitText(test string, wait time.Duration) string {
	return fmt.Sprintf("vc gave no result for %s within %s: the run was cancelled (Options.Timeout, or go test's -timeout less 5 s)", test, wait)
}

// wait waits for the run's end, so its cleanups finish before the file's subtest does.
func (fr *fileRun) wait() {
	fr.mu.Lock()
	r, cancel := fr.run, fr.cancel
	fr.mu.Unlock()
	if r != nil {
		_, _ = r.Wait()
		cancel()
	}
}

func (fr *fileRun) stream(r *vc.Run, waiting map[key]chan outcome) {
	seen := newSeen()
	for e := range r.Events() {
		test := seen.note(e)
		if test == nil {
			continue
		}
		fr.mu.Lock()
		fr.progress = time.Now()
		fr.mu.Unlock()
		k := keyOf(test.GetId(), test.ExampleRow, test.Cell, test.GetRepeatIndex())
		if slot, ok := waiting[k]; ok {
			slot <- fr.outcomeOf(test)
			delete(waiting, k)
		}
	}
	result, err := r.Wait()
	why := ""
	if err != nil {
		why = err.Error()
	} else {
		why = fmt.Sprintf("vc ended the run (%s) before this test finished", result.Status)
	}
	fr.settleAll(waiting, why)
}

// settleAll gives each slot why the run ended without its result: the wait message when an
// instance's wait ran out and cancelled the run (D1908).
func (fr *fileRun) settleAll(slots map[key]chan outcome, why string) {
	fr.mu.Lock()
	waited := fr.waited
	fr.mu.Unlock()
	fill(slots, why, waited)
}

func fill(slots map[key]chan outcome, why string, waited time.Duration) {
	for k, slot := range slots {
		if waited > 0 {
			slot <- outcome{why: waitText(k.test, waited)}
		} else {
			slot <- outcome{why: why}
		}
	}
}

// seen are the checks and exchanges a run's events gave each instance, which its finished test
// may not repeat. vc redacts exchanges before it sends them (D338).
type seen struct {
	checks    map[uint32][]*resultsv1.Check
	exchanges map[uint32][]*resultsv1.Exchange
}

func newSeen() *seen {
	return &seen{checks: map[uint32][]*resultsv1.Check{}, exchanges: map[uint32][]*resultsv1.Exchange{}}
}

var fromJSON = protojson.UnmarshalOptions{DiscardUnknown: true}

func read(data json.RawMessage, m proto.Message) bool { return fromJSON.Unmarshal(data, m) == nil }

// note keeps what an event says of an instance, and gives the finished test of a testFinished.
func (s *seen) note(e vc.Event) *resultsv1.Test {
	switch e.Type {
	case "checkEvaluated":
		var c enginev1.CheckEvaluated
		if n, ok := ownedBy(e.Data, &c, c.GetOwner); ok {
			s.checks[n] = append(s.checks[n], c.GetCheck())
		}
	case "exchanged":
		var x enginev1.Exchanged
		if n, ok := ownedBy(e.Data, &x, x.GetOwner); ok {
			s.exchanges[n] = append(s.exchanges[n], x.GetExchange())
		}
	case "testFinished":
		var f enginev1.TestFinished
		if read(e.Data, &f) && f.GetTest() != nil {
			return s.finished(&f)
		}
	}
	return nil
}

// ownedBy reads an event whose owner is a test instance, and gives that instance.
func ownedBy(data json.RawMessage, m proto.Message, owner func() *enginev1.Owner) (uint32, bool) {
	if !read(data, m) {
		return 0, false
	}
	instance, ok := owner().GetKind().(*enginev1.Owner_Instance)
	if !ok {
		return 0, false
	}
	return instance.Instance, true
}

func (s *seen) finished(f *enginev1.TestFinished) *resultsv1.Test {
	test := f.GetTest()
	if f.Instance == nil {
		return test
	}
	if len(test.Checks) == 0 {
		test.Checks = s.checks[f.GetInstance()]
	}
	if len(test.Exchanges) == 0 {
		test.Exchanges = s.exchanges[f.GetInstance()]
	}
	delete(s.checks, f.GetInstance())
	delete(s.exchanges, f.GetInstance())
	return test
}
