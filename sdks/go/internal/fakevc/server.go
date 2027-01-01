package fakevc

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"maps"
	"os"
	"os/exec"
	"regexp"
	"slices"
	"strings"
	"sync"
	"time"
)

// Env is the variable that makes the SDK's test binary act as the fake vc, with its mode:
// "serve" answers as `vc sdk serve` does; "callback" runs invoke the program's callbacks; "runner" plans and runs the program's tests; "leaves" serves after starting a child that holds its stderr; "slowstart" serves after 500 ms; "exit", "major", "refuse", "badinit" and "garbage"
// break the start in their own ways.
const Env = "FAKE_VC"

// MostPinned is how many programs the fake keeps pinned at once, as vc does (D1046).
const MostPinned = 64

var callbackID = regexp.MustCompile(`callback:([A-Za-z0-9_.-]+)`)

// refusal is an error answer.
type refusal struct{ body Message }

func (r *refusal) Error() string { return fmt.Sprint(r.body["message"]) }

func engineError(code, text string) error {
	return &refusal{Message{"code": -32000, "message": text, "data": Message{"code": code}}}
}

// Server is the fake's state: its programs and what each compile sent.
type Server struct {
	mode     string
	peer     *Peer
	mu       sync.Mutex
	programs map[string]bool
	overlays map[string]map[string]string
	hanging  map[string]func()
	awaiting map[string]chan Message
	next     int
}

// NewServer is a fake vc in mode over peer.
func NewServer(mode string, peer *Peer) *Server {
	return &Server{mode: mode, peer: peer, programs: map[string]bool{}, overlays: map[string]map[string]string{}, hanging: map[string]func(){},
		awaiting: map[string]chan Message{}}
}

// Main runs the fake on stdin and stdout, as the test binary does when Env is set.
func Main() int {
	mode := os.Getenv(Env)
	if mode == "exit" {
		fmt.Fprintln(os.Stderr, "boom: no project here")
		return 3
	}
	switch mode {
	case "slowstart":
		time.Sleep(500 * time.Millisecond)
	case "lingering":
		time.Sleep(20 * time.Second)
		return 0
	case "leaves":
		leaveChild()
	}
	peer := &Peer{frames: nil, w: os.Stdout, r: os.Stdin}
	if mode == "garbage" {
		_, _ = os.Stdout.WriteString("Content-Length: nope\r\n\r\n{}")
		_, _ = io.Copy(io.Discard, os.Stdin)
		return 0
	}
	peer.frames = newFrames(os.Stdin)
	NewServer(mode, peer).Serve()
	return 0
}

// leaveChild starts a copy of this binary that outlives the fake and holds its stderr, as a
// background `command` of vc's can.
func leaveChild() {
	self, err := os.Executable()
	if err != nil {
		return
	}
	child := exec.Command(self) //nolint:gosec // this test binary
	child.Env, child.Stderr = append(os.Environ(), Env+"=lingering"), os.Stderr
	_ = child.Start()
}

// Serve answers the client's requests until its input ends.
func (s *Server) Serve() {
	for {
		m, err := s.peer.Read()
		if err != nil {
			return
		}
		if method, ok := m["method"].(string); ok {
			s.handle(m["id"], method, m["params"])
		} else {
			s.answered(m)
		}
	}
}

func (s *Server) handle(id any, method string, params any) {
	p, _ := params.(map[string]any)
	switch method {
	case "initialize":
		s.initialize(id, p)
		return
	case "engine/run":
		s.startRun(id, p)
		return
	case "engine/plan":
		if s.mode == "runner" {
			s.answer(id, p, (*Server).runnerPlan)
			return
		}
	}
	handler, ok := handlers[method]
	if !ok {
		_ = s.peer.Refuse(id, -32601, "unknown method "+method, nil)
		return
	}
	s.answer(id, p, handler)
}

func (s *Server) startRun(id any, p map[string]any) {
	switch s.mode {
	case "callback":
		go s.invokeAll(id, p)
	case "runner":
		go s.runnerRun(id, p)
	default:
		s.run(id, p)
	}
}

func (s *Server) answer(id any, p map[string]any, handler func(*Server, map[string]any) (any, error)) {
	result, err := handler(s, p)
	var refused *refusal
	if errors.As(err, &refused) {
		_ = s.peer.Send(Message{"jsonrpc": "2.0", "id": id, "error": refused.body})
		return
	}
	_ = s.peer.Reply(id, result)
}

func (s *Server) initialize(id any, p map[string]any) {
	switch s.mode {
	case "refuse":
		data := Message{"kind": "contractVersion", "server": "2.0.0", "client": p["contractVersion"]}
		_ = s.peer.Refuse(id, -32602, "their major versions differ", data)
	case "badinit":
		_ = s.peer.Reply(id, "not an object")
	default:
		version := "1.0.0"
		if s.mode == "major" {
			version = "2.0.0"
		}
		cwd, _ := os.Getwd()
		about, _ := json.Marshal(Message{"argv": os.Args[1:], "cwd": cwd})
		_ = s.peer.Reply(id, Message{"contractVersion": version, "vcVersion": string(about)})
	}
}

var handlers = map[string]func(s *Server, p map[string]any) (any, error){
	"engine/compile":  (*Server).compile,
	"engine/release":  (*Server).release,
	"engine/plan":     (*Server).plan,
	"engine/export":   (*Server).export,
	"engine/call":     func(_ *Server, p map[string]any) (any, error) { return call(p), nil },
	"engine/listRuns": func(*Server, map[string]any) (any, error) { return Message{"runs": []any{Message{"id": "7"}}}, nil },
	"engine/getRun":   getRun,
	"engine/cancel":   (*Server).cancel,
}

func (s *Server) compile(p map[string]any) (any, error) {
	overlay := map[string]string{}
	if given, ok := p["overlay"].(map[string]any); ok {
		for path, text := range given {
			overlay[path] = fmt.Sprint(text)
		}
	}
	for _, text := range overlay {
		if strings.Contains(text, "SLOW") {
			time.Sleep(20 * time.Millisecond)
		}
	}
	diagnostics, failed := diagnosticsFor(overlay)
	program := ""
	if !failed {
		var err error
		if program, err = s.keep(p["pin"] == true); err != nil {
			return nil, err
		}
		s.mu.Lock()
		s.overlays[program] = overlay
		s.mu.Unlock()
	}
	joined := strings.Join(slices.Collect(maps.Values(overlay)), "\n")
	switch {
	case strings.Contains(joined, "MANGLE"):
		return Message{"program": program, "diagnostics": "not a list"}, nil
	case strings.Contains(joined, "NOHANDLE"):
		return "not an object", nil
	}
	return Message{"program": program, "diagnostics": diagnostics, "checked": len(overlay)}, nil
}

func (s *Server) keep(pin bool) (string, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	for handle, pinned := range s.programs {
		if !pinned {
			delete(s.programs, handle)
		}
	}
	if pin && len(s.programs) >= MostPinned {
		return "", engineError("resource_exhausted", fmt.Sprintf("the session holds %d pinned programs", MostPinned))
	}
	s.next++
	handle := fmt.Sprintf("p%d", s.next)
	s.programs[handle] = pin
	return handle, nil
}

func (s *Server) known(p map[string]any) (string, error) {
	handle := fmt.Sprint(p["program"])
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, ok := s.programs[handle]; !ok {
		return "", engineError("not_found", "this session holds no program `"+handle+"`")
	}
	return handle, nil
}

func (s *Server) release(p map[string]any) (any, error) {
	s.mu.Lock()
	overlay := strings.Join(slices.Collect(maps.Values(s.overlays[fmt.Sprint(p["program"])])), "\n")
	s.mu.Unlock()
	if strings.Contains(overlay, "FORGET") {
		return nil, engineError("not_found", "this session holds no program")
	}
	if strings.Contains(overlay, "SPOIL") {
		return nil, engineError("internal", "the release broke")
	}
	if strings.Contains(overlay, "GARBLE") {
		return "not an object", nil
	}
	handle, err := s.known(p)
	if err == nil {
		s.mu.Lock()
		delete(s.programs, handle)
		s.mu.Unlock()
	}
	return Message{}, err
}

func (s *Server) plan(p map[string]any) (any, error) {
	if p["program"] != nil {
		if _, err := s.known(p); err != nil {
			return nil, err
		}
	}
	line, _ := json.Marshal(p)
	planned := []any{Message{"instance": 1, "test": "users.ok#ok", "label": "ok"},
		Message{"instance": 2, "test": "users.ok#rows", "label": "rows [1]", "exampleRow": 1}}
	return Message{"line": string(line), "tree": "ok\nrows [1]\n", "instances": 2, "notices": []any{"a notice"}, "planned": planned}, nil
}

func (s *Server) export(p map[string]any) (any, error) {
	handle, err := s.known(p)
	if err != nil {
		return nil, err
	}
	s.mu.Lock()
	overlay := s.overlays[handle]
	s.mu.Unlock()
	files, runnerOnly := Message{}, []any{}
	for path, text := range overlay {
		found := callbackID.FindAllStringSubmatch(text, -1)
		if len(found) == 0 {
			files[path] = text
			continue
		}
		ids := make([]any, len(found))
		for i, match := range found {
			ids[i] = match[1]
		}
		runnerOnly = append(runnerOnly, Message{"path": path, "test": "", "callbacks": ids})
	}
	return Message{"files": files, "runnerOnly": runnerOnly}, nil
}

func call(p map[string]any) Message {
	fails := p["api"] == "users#fails"
	params, _ := json.Marshal(p)
	response := `{"status":201,"headers":{},"body":{"id":"u1"},"timing":{"total":1}}`
	exit := 0
	if fails {
		exit, response = 1, "not json"
	}
	return Message{"exit": exit, "text": fmt.Sprintf("called %v with %s", p["api"], params), "responseJson": response,
		"saved": []any{Message{"name": "userId", "from": "users#create", "value": "u1"}}, "notices": []any{"a notice"}}
}

func getRun(_ *Server, p map[string]any) (any, error) {
	if p["id"] == "404" {
		return nil, engineError("not_found", "no run 404")
	}
	id := "1"
	if p["id"] != nil {
		id = fmt.Sprint(p["id"])
	}
	return Message{"run": Message{"id": id}}, nil
}

// diagnosticsFor is a V2001 at each BROKEN in an overlay, in the api file on disk for a
// YAMLFAILS, and in another package's built file for a FOREIGN (which a check finds, so the
// compile still gives a program), and a V4001 warning for a WARN; a compile with an error in an
// overlay or on disk has no program.
func diagnosticsFor(overlay map[string]string) ([]any, bool) {
	var out []any
	failed := false
	for file, text := range overlay {
		for i, line := range strings.Split(text, "\n") {
			if at := strings.Index(line, "BROKEN"); at >= 0 {
				out = append(out, broken(file, i+1, at+1))
				failed = true
			}
		}
		elsewhere, fails := outside(text)
		out, failed = append(out, elsewhere...), failed || fails
		if strings.Contains(text, "WARN") {
			out = append(out, Message{"code": "V4001", "severity": "SEVERITY_WARNING", "message": "a convention",
				"primary": Message{"span": Message{"file": file, "startLine": 1, "startColumn": 1}}})
		}
	}
	return out, failed
}

// outside are the diagnostics an overlay's markers put in other files, and whether one stops the
// compile.
func outside(text string) ([]any, bool) {
	var out []any
	if strings.Contains(text, "FOREIGN") {
		out = append(out, broken(".vibranium/build/go/other/x.test.yaml", 1, 1))
	}
	if strings.Contains(text, "YAMLFAILS") {
		return append(out, broken("services/users/users.api.yaml", 2, 1)), true
	}
	return out, false
}

func broken(file string, line, column int) Message {
	span := Message{"file": file, "startLine": line, "startColumn": column, "endLine": line, "endColumn": column + 6}
	return Message{
		"code": "V2001", "severity": "SEVERITY_ERROR", "message": "unknown api BROKEN",
		"primary":   Message{"span": span, "text": "no api has this ID"},
		"secondary": []any{Message{"span": Message{"file": "services/users/users.api.yaml", "startLine": 4, "startColumn": 3}, "text": "apis are here"}},
		"notes":     []any{"IDs are case-sensitive"}, "help": []any{"call an api that exists"},
		"fixes": []any{Message{"title": "use users#get", "certain": true,
			"edits": []any{Message{"file": file, "start": 1, "end": 2, "newText": "users#get"}}}},
	}
}
