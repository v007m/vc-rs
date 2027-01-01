package fakevc

import (
	"encoding/json"
	"fmt"
	"slices"
	"sort"
	"time"
)

// invokeAll answers engine/run in the "callback" mode: it invokes each callback the program's
// files name, in order, and reports the answers as the run's one warning. With timeout selected
// it gives up on each after 50 ms with $/cancelRequest, as vc does when a callback's wait ends.
func (s *Server) invokeAll(id any, p map[string]any) {
	ids := selected(p)
	var answers []any
	for n, name := range s.callbackIDs(p) {
		answers = append(answers, s.invoke(name, n, slices.Contains(ids, "timeout")))
	}
	text, _ := json.Marshal(answers)
	send := func(seq int, body Message) {
		body["seq"] = seq
		_ = s.peer.Send(Message{"jsonrpc": "2.0", "method": "engine/runEvent",
			"params": Message{"handle": p["handle"], "id": id, "event": Message{"event": body}}})
	}
	send(1, Message{"warned": Message{"warning": Message{"message": string(text)}}})
	send(2, Message{"runFinished": Message{"status": "RUN_STATUS_PASSED", "totals": Message{}}})
	_ = s.peer.Reply(id, nil)
}

// callbackIDs are the callbacks the program's files name, each once, sorted by path.
func (s *Server) callbackIDs(p map[string]any) []string {
	s.mu.Lock()
	overlay := s.overlays[fmt.Sprint(p["program"])]
	s.mu.Unlock()
	paths := make([]string, 0, len(overlay))
	for path := range overlay {
		paths = append(paths, path)
	}
	sort.Strings(paths)
	var out []string
	for _, path := range paths {
		for _, match := range callbackID.FindAllStringSubmatch(overlay[path], -1) {
			if !slices.Contains(out, match[1]) {
				out = append(out, match[1])
			}
		}
	}
	if len(out) == 0 {
		out = []string{"missing"}
	}
	return out
}

func (s *Server) invoke(name string, n int, timeout bool) any {
	s.mu.Lock()
	s.next++
	request := fmt.Sprintf("vc:%d", s.next)
	answer := make(chan Message, 1)
	s.awaiting[request] = answer
	s.mu.Unlock()
	_ = s.peer.Send(Message{"jsonrpc": "2.0", "id": request, "method": "callback.invoke",
		"params": Message{"id": name, "input": Message{"vars": Message{"n": n}}}})
	if !timeout {
		return <-answer
	}
	time.Sleep(50 * time.Millisecond)
	s.mu.Lock()
	delete(s.awaiting, request)
	s.mu.Unlock()
	_ = s.peer.Send(Message{"jsonrpc": "2.0", "method": "$/cancelRequest", "params": Message{"id": request}})
	return Message{"cancelled": name}
}

// answered hands the client's answer to the invoke waiting for it.
func (s *Server) answered(m Message) {
	key := fmt.Sprint(m["id"])
	s.mu.Lock()
	answer, ok := s.awaiting[key]
	delete(s.awaiting, key)
	s.mu.Unlock()
	if !ok {
		return
	}
	out := Message{"result": m["result"]}
	if e, failed := m["error"]; failed {
		out = Message{"error": e}
	}
	answer <- out
}
