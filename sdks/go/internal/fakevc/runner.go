package fakevc

import (
	"encoding/base64"
	"encoding/json"
	"fmt"
	"slices"
	"sort"
	"strings"
	"time"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlin"
	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

// instance is one test instance of a program's files, as the "runner" mode plans it.
type instance struct {
	test, path, text string
	row, cell        *int
	repeat, ordinal  int
	item             yamlout.Map
}

func (f instance) label() string {
	var marks []string
	if f.row != nil {
		marks = append(marks, fmt.Sprintf("row %d", *f.row+1))
	}
	if f.cell != nil {
		marks = append(marks, fmt.Sprintf("cell %d", *f.cell+1))
	}
	if f.repeat > 0 {
		marks = append(marks, fmt.Sprintf("repeat %d", f.repeat+1))
	}
	if len(marks) == 0 {
		return f.test
	}
	return f.test + " [" + strings.Join(marks, ", ") + "]"
}

func (f instance) planned(n int) Message {
	out := Message{"instance": n, "test": f.test, "label": f.label(), "repeatIndex": f.repeat}
	if f.row != nil {
		out["exampleRow"] = *f.row
	}
	if f.cell != nil {
		out["cell"] = *f.cell
	}
	return out
}

// fileIDOf is a test file's ID from its overlay path, as vc derives it.
func fileIDOf(path string) string {
	path = strings.TrimPrefix(path, ".vibranium/build/go/")
	path = strings.TrimPrefix(path, "services/")
	return strings.ReplaceAll(strings.TrimSuffix(path, ".test.yaml"), "/", ".")
}

// instances are the test instances of a program's files, in path order.
func (s *Server) instances(program string) []instance {
	s.mu.Lock()
	overlay := s.overlays[program]
	s.mu.Unlock()
	paths := make([]string, 0, len(overlay))
	for path := range overlay {
		paths = append(paths, path)
	}
	sort.Strings(paths)
	var out []instance
	for _, path := range paths {
		out = append(out, fileInstances(path, overlay[path])...)
	}
	return out
}

func fileInstances(path, text string) []instance {
	tree, _ := yamlin.Load(text)
	file, _ := tree.(yamlout.Map)
	tests, _ := file.Get("tests")
	items, _ := tests.([]any)
	var out []instance
	for _, raw := range items {
		item, _ := raw.(yamlout.Map)
		id, _ := item.Get("id")
		ordinal := 0
		for _, row := range rows(item) {
			for _, cell := range cells(item) {
				ordinal++
				out = append(out, instance{test: fileIDOf(path) + "#" + fmt.Sprint(id), path: path, text: text, row: row, cell: cell, ordinal: ordinal, item: item})
			}
		}
	}
	return out
}

// rows are a test's example rows; nil for no examples.
func rows(item yamlout.Map) []*int {
	examples, _ := item.Get("examples")
	list, _ := examples.([]any)
	if len(list) == 0 {
		return []*int{nil}
	}
	out := make([]*int, len(list))
	for i := range list {
		out[i] = &i
	}
	return out
}

// cells are a test's matrix cells, one per value of its first matrix key; nil for no matrix.
func cells(item yamlout.Map) []*int {
	matrix, _ := item.Get("matrix")
	axes, _ := matrix.(yamlout.Map)
	if len(axes) == 0 {
		return []*int{nil}
	}
	values, _ := axes[0].Value.([]any)
	out := make([]*int, len(values))
	for i := range values {
		out[i] = &i
	}
	return out
}

func (s *Server) runnerPlan(p map[string]any) (any, error) {
	planned, ids := []any{}, selected(p)
	for n, f := range s.instances(fmt.Sprint(p["program"])) {
		if chosen(f, ids) {
			planned = append(planned, f.planned(n+1))
		}
	}
	line, _ := json.Marshal(p)
	return Message{"line": string(line), "tree": "", "instances": len(planned), "notices": []any{}, "planned": planned}, nil
}

func chosen(f instance, ids []string) bool {
	owner, _, _ := strings.Cut(f.test, "#")
	return len(ids) == 0 || slices.Contains(ids, owner) || slices.Contains(ids, f.test) ||
		slices.Contains(ids, fmt.Sprintf("%s:%d", f.test, f.ordinal))
}

// runnerRun answers engine/run in the "runner" mode: each chosen instance finishes as its test
// ID says (Fails, Blocked, Skips, Flaky, Allowed; Hangs waits for a cancel; Lost never
// finishes; Slow takes 400 ms), after its inline functions are invoked. The run's line is its first warning.
func (s *Server) runnerRun(id any, p map[string]any) {
	seq := 0
	event := func(body Message) {
		seq++
		body["seq"] = seq
		_ = s.peer.Send(Message{"jsonrpc": "2.0", "method": "engine/runEvent",
			"params": Message{"handle": p["handle"], "id": id, "event": Message{"event": body}}})
	}
	line, _ := json.Marshal(p)
	event(Message{"warned": Message{"warning": Message{"message": string(line)}}})
	ids := selected(p)
	all := s.instances(fmt.Sprint(p["program"]))
	for n, f := range all {
		if !chosen(f, ids) {
			continue
		}
		if strings.Contains(f.test, "Hangs") {
			s.hang(id, p, func(_ int, body Message) {
				skipCancelled(all[n:], n+1, ids, event)
				event(body)
			})
			return
		}
		s.finishInstance(f, n+1, event)
	}
	event(Message{"runFinished": Message{"status": "RUN_STATUS_PASSED", "totals": Message{}}})
	_ = s.peer.Reply(id, nil)
}

// skipCancelled reports the chosen instances a cancel cut as skipped, "cancelled", as vc's
// executor does once a run is cancelled.
func skipCancelled(left []instance, first int, ids []string, event func(Message)) {
	for i, f := range left {
		if !chosen(f, ids) {
			continue
		}
		test := Message{"id": f.test, "label": f.label(), "repeatIndex": f.repeat, "status": "TEST_STATUS_SKIPPED", "skipReason": "cancelled"}
		event(Message{"testFinished": Message{"test": test, "instance": first + i}})
	}
}

func (s *Server) finishInstance(f instance, n int, event func(Message)) {
	test := Message{"id": f.test, "label": f.label(), "repeatIndex": f.repeat}
	if f.row != nil {
		test["exampleRow"] = *f.row
	}
	if f.cell != nil {
		test["cell"] = *f.cell
	}
	result := s.outcome(f)
	if result == nil {
		return
	}
	if strings.Contains(f.test, "Slow") {
		time.Sleep(400 * time.Millisecond)
	}
	if strings.Contains(f.test, "Fails") {
		owner := Message{"label": f.label(), "instance": n}
		event(Message{"exchanged": Message{"owner": owner, "exchange": exchange()}})
		event(Message{"checkEvaluated": Message{"owner": owner, "check": Message{"kind": "CHECK_KIND_HEADER", "target": "etag", "passed": true}}})
		event(Message{"checkEvaluated": Message{"owner": owner, "check": failingCheck(f)}})
	}
	for key, value := range result {
		test[key] = value
	}
	event(Message{"testFinished": Message{"test": test, "instance": n}})
}

func (s *Server) outcome(f instance) Message {
	text, _ := json.Marshal(f.item)
	for _, match := range callbackID.FindAllStringSubmatch(string(text), -1) {
		if answer, ok := s.invoke(match[1], 0, false).(Message); ok && answer["error"] != nil {
			e, _ := answer["error"].(map[string]any)
			return Message{"status": "TEST_STATUS_FAILED", "failure": Message{"message": e["message"]}}
		}
	}
	words := []struct {
		word   string
		result Message
	}{
		{"Lost", nil},
		{"Fails", Message{"status": "TEST_STATUS_FAILED", "failure": Message{"message": "1 check failed", "code": "V5101", "action": "call"}}},
		{"Blocked", Message{"status": "TEST_STATUS_BLOCKED", "blockedBy": "users.ok#ok"}},
		{"Skips", Message{"status": "TEST_STATUS_SKIPPED", "skipReason": "not today"}},
		{"Flaky", Message{"status": "TEST_STATUS_FLAKY"}},
		{"Allowed", Message{"status": "TEST_STATUS_ALLOWED_FAILURE"}},
	}
	for _, w := range words {
		if strings.Contains(f.test, w.word) {
			return w.result
		}
	}
	return Message{"status": "TEST_STATUS_PASSED"}
}

func failingCheck(f instance) Message {
	line := 1
	for i, text := range strings.Split(f.text, "\n") {
		if strings.HasSuffix(text, "id: "+strings.SplitN(f.test, "#", 2)[1]) {
			line = i + 1
			break
		}
	}
	span := Message{"file": f.path, "startLine": line, "startColumn": 5}
	return Message{"kind": "CHECK_KIND_STATUS", "origin": "expect", "span": span, "passed": false,
		"expected": "200", "actual": "500", "diff": "- 200\n+ 500"}
}

func exchange() Message {
	return Message{"action": "call", "method": "GET", "url": "http://api.test/users/1", "status": 500,
		"requestHeaders":  []any{Message{"name": "authorization", "value": "[redacted]"}},
		"responseHeaders": []any{Message{"name": "content-type", "value": "application/json"}},
		"responseBody":    base64.StdEncoding.EncodeToString([]byte(`{"error":"boom"}`))}
}
