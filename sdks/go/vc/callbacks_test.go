package vc

import (
	"context"
	"encoding/json"
	"errors"
	"math"
	"strings"
	"sync"
	"testing"
	"time"
)

// callbackRun adds a file whose hooks are fns, runs it against the fake vc's callback mode,
// and gives the answers vc got, in the order the file names them.
func callbackRun(t *testing.T, onError func(error, CallbackEntry), ids []string, fns ...InlineFunc) []map[string]any {
	t.Helper()
	p, err := Open(ProjectOptions{Root: here(t), Env: fakeEnv(t, "callback"), OnCallbackError: onError})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = p.Close() })
	actions := make([]Action, len(fns))
	for i, fn := range fns {
		actions[i] = Fn(fn)
	}
	if added := p.Add(TestFile("").BeforeAll(actions...)); added != nil {
		t.Fatal(added)
	}
	r, err := p.Run(context.Background(), selecting(ids...))
	if err != nil {
		t.Fatal(err)
	}
	if _, waited := r.Wait(); waited != nil {
		t.Fatal(waited)
	}
	var answers []map[string]any
	for e := range r.Events() {
		var warned struct {
			Warning struct{ Message string }
		}
		_ = json.Unmarshal(e.Data, &warned)
		_ = json.Unmarshal([]byte(warned.Warning.Message), &answers)
		break
	}
	return answers
}

func TestAnInlineFunctionRunsWithItsInputAndAnswersItsResult(t *testing.T) {
	double := func(_ context.Context, in Input) (any, error) {
		vars, _ := in["vars"].(map[string]any)
		return map[string]any{"twice": vars["n"].(float64) * 2}, nil
	}
	answers := callbackRun(t, nil, nil, double, func(context.Context, Input) (any, error) { return []int{1}, nil })
	if len(answers) != 2 || answers[0]["result"].(map[string]any)["twice"] != 0.0 || answers[1]["result"].([]any)[0] != 1.0 {
		t.Errorf("got %v", answers)
	}
}

func TestAFailedInlineFunctionIsAnErrorAnswerAndToldToOnCallbackError(t *testing.T) {
	var mu sync.Mutex
	var told []*CallbackError
	onError := func(err error, entry CallbackEntry) {
		var failed *CallbackError
		if errors.As(err, &failed) && failed.Entry.ID == entry.ID {
			mu.Lock()
			told = append(told, failed)
			mu.Unlock()
		}
	}
	answers := callbackRun(t, onError, nil,
		func(context.Context, Input) (any, error) { return nil, errors.New("no shop") },
		func(context.Context, Input) (any, error) { panic("boom") },
		func(context.Context, Input) (any, error) { return math.NaN(), nil })
	wants := []string{"failed: no shop", "failed: panic: boom", "its result is not JSON"}
	for i, want := range wants {
		if i >= len(answers) || !strings.Contains(answers[i]["error"].(map[string]any)["message"].(string), want) {
			t.Errorf("answer %d: %v lacks %q", i, answers, want)
		}
	}
	mu.Lock()
	defer mu.Unlock()
	if len(told) != 3 || told[0].Stack != nil || !strings.Contains(string(told[1].Stack), "callbacks.go") || !strings.HasSuffix(told[2].Entry.Site.File, "callbacks_test.go") {
		t.Errorf("told %v", told)
	}
}

func TestAnInlineFunctionVcGivesUpOnSeesItsContextEnd(t *testing.T) {
	ended := make(chan error, 1)
	wait := func(ctx context.Context, _ Input) (any, error) {
		select {
		case <-ctx.Done():
			ended <- ctx.Err()
		case <-time.After(5 * time.Second):
			ended <- nil
		}
		return nil, ctx.Err()
	}
	answers := callbackRun(t, nil, []string{"timeout"}, wait)
	if len(answers) != 1 || answers[0]["cancelled"] != "cb1" {
		t.Errorf("got %v", answers)
	}
	if err := <-ended; !errors.Is(err, context.Canceled) {
		t.Errorf("the function's context: %v", err)
	}
}

func TestAnUnknownCallbackIsAnErrorAnswer(t *testing.T) {
	answers := callbackRun(t, nil, nil)
	if len(answers) != 1 || !strings.Contains(answers[0]["error"].(map[string]any)["message"].(string), "no inline function missing") {
		t.Errorf("got %v", answers)
	}
}
