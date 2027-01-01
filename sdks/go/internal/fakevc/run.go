package fakevc

import (
	"encoding/json"
	"os"
	"slices"
)

// Summary is the summary a run of `summarised` reduces: one cell whose gate failed.
var Summary = Message{"test": "a.b#summarised", "status": "SUMMARY_STATUS_FAILED",
	"cells": []any{Message{"label": "", "gates": []any{Message{"target": "scores.fits.passRate", "verdict": "GATE_VERDICT_FAIL"}}}}}

// Conversed is the conversation a run of `looped` reports.
var Conversed = Message{"action": Message{"index": 3, "label": "chat"}, "owner": Message{"label": "a.b#asks"},
	"transcript": Message{"stopped": "answered", "opening": "where is 4411"}}

// run answers engine/run. Selected IDs steer it: hang waits for a cancel, rejects answers an
// error, malformed sends an event vc would never send, empty sends notes with no event,
// summarised and looped send a summary and a conversation, fails fails the run.
func (s *Server) run(id any, p map[string]any) {
	if p["program"] != nil {
		if _, err := s.known(p); err != nil {
			_ = s.peer.Send(Message{"jsonrpc": "2.0", "id": id, "error": err.(*refusal).body})
			return
		}
	}
	ids := selected(p)
	event := func(seq int, body Message) {
		body["seq"] = seq
		_ = s.peer.Send(Message{"jsonrpc": "2.0", "method": "engine/runEvent",
			"params": Message{"handle": p["handle"], "id": id, "event": Message{"event": body}}})
	}
	if slices.Contains(ids, "empty") {
		_ = s.peer.Send(Message{"jsonrpc": "2.0", "method": "engine/runEvent", "params": Message{"id": id}})
	}
	line, _ := json.Marshal(p)
	event(1, Message{"warned": Message{"warning": Message{"message": string(line)}}})
	if slices.Contains(ids, "hang") {
		s.hang(id, p, event)
		return
	}
	event(2, secondEvent(ids))
	status, totals := "RUN_STATUS_PASSED", Message{"passed": 2}
	if slices.Contains(ids, "fails") || slices.Contains(ids, "summarised") {
		status = "RUN_STATUS_FAILED"
	}
	event(3, Message{"runFinished": Message{"status": status, "totals": totals}})
	s.finish(id, ids, event)
}

func (s *Server) finish(id any, ids []string, event func(int, Message)) {
	if slices.Contains(ids, "malformed") {
		event(4, Message{"runStarted": Message{"run": "not a number"}})
	}
	if slices.Contains(ids, "rejects") {
		_ = s.peer.Refuse(id, -32000, "no test rejects", Message{"code": "invalid_argument"})
		return
	}
	_ = s.peer.Reply(id, nil)
}

func (s *Server) hang(id any, p map[string]any, event func(int, Message)) {
	handle, _ := p["handle"].(string)
	s.mu.Lock()
	defer s.mu.Unlock()
	s.hanging[handle] = func() {
		event(3, Message{"runFinished": Message{"status": "RUN_STATUS_CANCELLED", "totals": Message{}}})
		_ = s.peer.Reply(id, nil)
	}
}

func (s *Server) cancel(p map[string]any) (any, error) {
	handle, _ := p["run"].(string)
	s.mu.Lock()
	finish, ok := s.hanging[handle]
	delete(s.hanging, handle)
	s.mu.Unlock()
	if !ok {
		return nil, engineError("not_found", "no run `"+handle+"` is running")
	}
	go finish()
	if code := os.Getenv("FAKE_VC_CANCEL_ERROR"); code != "" {
		return nil, engineError(code, "cancel refused: "+code)
	}
	return Message{}, nil
}

func selected(p map[string]any) []string {
	sel, _ := p["selection"].(map[string]any)
	raw, _ := sel["ids"].([]any)
	out := make([]string, 0, len(raw))
	for _, id := range raw {
		if text, ok := id.(string); ok {
			out = append(out, text)
		}
	}
	return out
}

func secondEvent(ids []string) Message {
	switch {
	case slices.Contains(ids, "summarised"):
		return Message{"summaryFinished": Message{"summary": Summary}}
	case slices.Contains(ids, "looped"):
		return Message{"conversed": Conversed}
	}
	return Message{"futureKind": Message{"x": 1}}
}
