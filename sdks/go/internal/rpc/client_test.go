package rpc_test

import (
	"context"
	"encoding/json"
	"errors"
	"math"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/v007m/vc-rs/sdks/go/internal/fakevc"
	"github.com/v007m/vc-rs/sdks/go/internal/rpc"
)

type conn struct {
	client *rpc.Client
	peer   *fakevc.Peer
	sent   chan fakevc.Message
}

func connect(t *testing.T, opts rpc.Options) *conn {
	t.Helper()
	r, w, peer := fakevc.Pipe()
	c := &conn{client: rpc.New(r, w, opts), peer: peer, sent: make(chan fakevc.Message, 256)}
	go func() {
		for {
			m, err := peer.Read()
			if err != nil {
				close(c.sent)
				return
			}
			c.sent <- m
		}
	}()
	t.Cleanup(func() {
		c.client.Fail(errors.New("test over"))
		peer.Close()
	})
	return c
}

func (c *conn) next(t *testing.T) fakevc.Message {
	t.Helper()
	select {
	case m := <-c.sent:
		return m
	case <-time.After(5 * time.Second):
		t.Fatal("the client sent nothing")
		return nil
	}
}

func (c *conn) call(method string, params any, onEvent rpc.EventFunc) <-chan error {
	done := make(chan error, 1)
	go func() {
		_, err := c.client.Call(context.Background(), method, params, onEvent)
		done <- err
	}()
	return done
}

func TestACallGetsItsResult(t *testing.T) {
	c := connect(t, rpc.Options{})
	go func() {
		m := c.next(t)
		_ = c.peer.Reply(m["id"], fakevc.Message{"echo": m["params"], "method": m["method"]})
	}()
	got, err := c.client.Call(context.Background(), "engine/compile", map[string]int{"a": 1}, nil)
	if err != nil || string(got) != `{"echo":{"a":1},"method":"engine/compile"}` {
		t.Errorf("got %s %v", got, err)
	}
}

func TestEngineErrorsNameTheirConnectCode(t *testing.T) {
	c := connect(t, rpc.Options{})
	go func() {
		_ = c.peer.Refuse(c.next(t)["id"], rpc.EngineError, "no run", fakevc.Message{"code": "not_found"})
	}()
	_, err := c.client.Call(context.Background(), "engine/getRun", nil, nil)
	var rpcErr *rpc.Error
	if !errors.As(err, &rpcErr) || rpcErr.ConnectCode() != "not_found" || err.Error() != "no run (-32000)" {
		t.Errorf("got %v", err)
	}
	if (&rpc.Error{Code: rpc.Busy, Data: json.RawMessage(`{"code":"x"}`)}).ConnectCode() != "" {
		t.Error("a busy answer has a Connect code")
	}
}

func TestABusyAnswerIsRetriedFourTimes(t *testing.T) {
	for _, busy := range []int{4, 5} {
		c := connect(t, rpc.Options{})
		go answerBusy(c, busy)
		_, err := c.client.Call(context.Background(), "engine/plan", nil, nil)
		var rpcErr *rpc.Error
		if gotBusy := errors.As(err, &rpcErr) && rpcErr.Code == rpc.Busy; gotBusy != (busy == 5) {
			t.Errorf("%d busy answers: %v", busy, err)
		}
	}
}

// answerBusy answers busy the first times, then ok.
func answerBusy(c *conn, times int) {
	for m := range c.sent {
		if times > 0 {
			times--
			_ = c.peer.Refuse(m["id"], rpc.Busy, "busy", nil)
		} else {
			_ = c.peer.Reply(m["id"], "ok")
		}
	}
}

func TestRunEventsGoToTheirRequestBeforeItsResult(t *testing.T) {
	c := connect(t, rpc.Options{})
	var seen []string
	go func() {
		id := c.next(t)["id"]
		for _, n := range []int{1, 2} {
			_ = c.peer.Send(fakevc.Message{"jsonrpc": "2.0", "method": rpc.RunEvent, "params": fakevc.Message{"id": id, "n": n}})
		}
		_ = c.peer.Send(fakevc.Message{"jsonrpc": "2.0", "method": rpc.RunEvent, "params": fakevc.Message{"id": 999}})
		_ = c.peer.Reply(id, "done")
	}()
	got, err := c.client.Call(context.Background(), "engine/run", nil, func(p json.RawMessage) error {
		seen = append(seen, string(p))
		return nil
	})
	if err != nil || string(got) != `"done"` || strings.Join(seen, " ") != `{"id":1,"n":1} {"id":1,"n":2}` {
		t.Errorf("got %s %v, events %v", got, err, seen)
	}
}

func TestAnEventHandlerErrorFailsOnlyItsRequest(t *testing.T) {
	c := connect(t, rpc.Options{})
	boom := errors.New("boom")
	go func() {
		id := c.next(t)["id"]
		_ = c.peer.Send(fakevc.Message{"jsonrpc": "2.0", "method": rpc.RunEvent, "params": fakevc.Message{"id": id}})
		_ = c.peer.Reply(id, "done")
		_ = c.peer.Reply(c.next(t)["id"], "second")
	}()
	if _, err := c.client.Call(context.Background(), "engine/run", nil, func(json.RawMessage) error { return boom }); !errors.Is(err, boom) {
		t.Errorf("got %v", err)
	}
	if got, err := c.client.Call(context.Background(), "engine/plan", nil, nil); err != nil || string(got) != `"second"` {
		t.Errorf("the connection went down: %s %v", got, err)
	}
}

func TestARefusalWithANullIDIsAWarningAndTheConnectionGoesOn(t *testing.T) {
	refused := make(chan string, 1)
	c := connect(t, rpc.Options{OnRefused: func(m string) { refused <- m }})
	_ = c.peer.Send(fakevc.Message{"jsonrpc": "2.0", "id": nil, "error": fakevc.Message{"code": -32600, "message": "bad"}})
	if got := <-refused; got != "the sidecar refused a message: bad (-32600)" {
		t.Errorf("got %q", got)
	}
	go func() { _ = c.peer.Reply(c.next(t)["id"], 1) }()
	if _, err := c.client.Call(context.Background(), "x", nil, nil); err != nil {
		t.Error(err)
	}
}

func TestALostConnectionFailsEveryRequestAndTellsItsListeners(t *testing.T) {
	for name, breakIt := range map[string]func(p *fakevc.Peer){
		"closed":    func(p *fakevc.Peer) { p.Close() },
		"badframe":  func(p *fakevc.Peer) { _ = p.Raw([]byte("Content-Length: x\r\n\r\n")) },
		"notjson":   func(p *fakevc.Peer) { _ = p.Raw([]byte("Content-Length: 3\r\n\r\nnot")) },
		"notobject": func(p *fakevc.Peer) { _ = p.Raw([]byte("Content-Length: 3\r\n\r\n[1]")) },
	} {
		c := connect(t, rpc.Options{})
		var told atomic.Int32
		c.client.OnFail(func(error) { told.Add(1) })
		waiting := c.call("engine/plan", nil, nil)
		c.next(t)
		breakIt(c.peer)
		var lost *rpc.LostError
		if err := <-waiting; !errors.As(err, &lost) {
			t.Errorf("%s: got %v", name, err)
		}
		<-c.client.Done()
		if _, err := c.client.Call(context.Background(), "x", nil, nil); !errors.As(err, &lost) || c.client.Err() == nil {
			t.Errorf("%s: a later call gave %v", name, err)
		}
		c.client.OnFail(func(error) { told.Add(1) })
		if told.Load() != 2 {
			t.Errorf("%s: listeners told %d times", name, told.Load())
		}
	}
}

func TestPastTheCallSlotsARequestWaitsAndLeavesUnsentWhenItsContextEnds(t *testing.T) {
	c := connect(t, rpc.Options{})
	var held []fakevc.Message
	for range rpc.MostCalls {
		ctx, cancel := context.WithCancel(context.Background())
		go func() { _, _ = c.client.Call(ctx, "engine/run", nil, nil) }()
		held = append(held, c.next(t))
		cancel()
	}
	ctx, cancel := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancel()
	if _, err := c.client.Call(ctx, "engine/plan", nil, nil); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("got %v", err)
	}
	cancelled := c.call("engine/cancel", nil, nil)
	if m := c.next(t); m["method"] != "engine/cancel" {
		t.Errorf("sent %v, want the cancel that takes no slot", m["method"])
	} else {
		_ = c.peer.Reply(m["id"], nil)
	}
	if err := <-cancelled; err != nil {
		t.Errorf("the cancel: %v", err)
	}
	queued := c.call("engine/plan", nil, nil)
	_ = c.peer.Reply(held[0]["id"], nil)
	m := c.next(t)
	_ = c.peer.Reply(m["id"], nil)
	if err := <-queued; err != nil || m["method"] != "engine/plan" {
		t.Errorf("the queued request: %v %v", m["method"], err)
	}
}

func TestTheSidecarsRequestsAreServed(t *testing.T) {
	started := make(chan struct{})
	c := connect(t, rpc.Options{Handlers: map[string]rpc.Handler{
		"callback.invoke": func(_ context.Context, p json.RawMessage) (any, error) { return json.RawMessage(p), nil },
		"fails":           func(context.Context, json.RawMessage) (any, error) { return nil, errors.New("no") },
		"panics":          func(context.Context, json.RawMessage) (any, error) { panic("oh") },
		"notjson":         func(context.Context, json.RawMessage) (any, error) { return math.Inf(1), nil },
		"nothing":         func(context.Context, json.RawMessage) (any, error) { return nil, nil },
		"waits": func(ctx context.Context, _ json.RawMessage) (any, error) {
			close(started)
			<-ctx.Done()
			return "late", nil
		},
	}})
	send := func(id any, method string) {
		_ = c.peer.Send(fakevc.Message{"jsonrpc": "2.0", "id": id, "method": method, "params": fakevc.Message{"x": 1}})
	}
	send("w", "waits")
	<-started
	_ = c.peer.Send(fakevc.Message{"jsonrpc": "2.0", "method": rpc.CancelRequest, "params": fakevc.Message{"id": "w"}})
	want := map[string]string{
		"callback.invoke": `{"result":{"x":1}}`, "fails": `{"error":{"code":-32000,"message":"no"}}`,
		"panics": `{"error":{"code":-32000,"message":"panic: oh"}}`, "nothing": `{"result":null}`,
		"unknown": `{"error":{"code":-32601,"message":"the SDK has no method unknown"}}`,
	}
	for method, body := range want {
		send(method, method)
		m := c.next(t)
		id := m["id"]
		delete(m, "id")
		delete(m, "jsonrpc")
		if got, _ := json.Marshal(m); id != method || string(got) != body {
			t.Errorf("%s: %v %s", method, id, got)
		}
	}
	send(7, "notjson")
	if m := c.next(t); m["id"] != 7.0 || !strings.Contains(m["error"].(map[string]any)["message"].(string), "unsupported value") {
		t.Errorf("a result that is not JSON: %v", m)
	}
}

func TestAStreamOnceSentWaitsForItsAnswerWhateverItsContextDoes(t *testing.T) {
	c := connect(t, rpc.Options{})
	ctx, cancel := context.WithCancel(context.Background())
	sent := make(chan struct{})
	done := make(chan error, 1)
	go func() {
		_, err := c.client.Stream(ctx, "engine/run", nil, nil, func() { close(sent) })
		done <- err
	}()
	m := c.next(t)
	<-sent
	cancel()
	select {
	case err := <-done:
		t.Fatalf("returned before vc answered: %v", err)
	case <-time.After(20 * time.Millisecond):
	}
	_ = c.peer.Reply(m["id"], nil)
	if err := <-done; err != nil {
		t.Errorf("got %v", err)
	}
	if _, err := c.client.Stream(ctx, "engine/run", nil, nil, func() { t.Error("sent with an ended context") }); !errors.Is(err, context.Canceled) {
		t.Errorf("an ended context: %v", err)
	}
}

func TestABusyStreamIsRetriedButTellsOfItsSendOnce(t *testing.T) {
	c := connect(t, rpc.Options{})
	sent := make(chan struct{})
	done := make(chan error, 1)
	go func() {
		_, err := c.client.Stream(context.Background(), "engine/run", nil, nil, func() { close(sent) })
		done <- err
	}()
	_ = c.peer.Refuse(c.next(t)["id"], rpc.Busy, "busy", nil)
	_ = c.peer.Reply(c.next(t)["id"], nil)
	if err := <-done; err != nil {
		t.Errorf("got %v", err)
	}
	<-sent
}

func TestAnEventFailingWhileTheClientFailsIsNoRace(t *testing.T) {
	for range 100 {
		c := connect(t, rpc.Options{})
		failing := func(json.RawMessage) error { return errors.New("bad event") }
		done := make(chan error, 1)
		go func() {
			_, err := c.client.Stream(context.Background(), "engine/run", nil, failing, nil)
			done <- err
		}()
		m := c.next(t)
		_ = c.peer.Send(fakevc.Message{"jsonrpc": "2.0", "method": rpc.RunEvent, "params": fakevc.Message{"id": m["id"]}})
		c.client.Fail(errors.New("closed"))
		if err := <-done; err == nil {
			t.Error("the run did not fail")
		}
	}
}
