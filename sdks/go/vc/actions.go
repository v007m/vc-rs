package vc

// Action is one entry of a lifecycle block or of a test's steps: a CallAction or an
// OtherAction.
type Action interface {
	buildable
	action()
}

var actionLead = []string{"id", "call", "test", "script", "command"}

// actionKeys are the keys every action has: an ID, a cache, a loop, the names it saves and
// whether its cleanup runs.
type actionKeys[B any] struct {
	runnable[B]
}

func (actionKeys[B]) action() {}

// ID is the action's ID, to read what it saved, `${var.<id>.…}`, or its response,
// `${step.<id>.…}`.
func (a actionKeys[B]) ID(id string) B { return a.set("id", id, replaceIt) }

// Cache reuses the result across runs for a while, "1h", checked first by verify when given.
func (a actionKeys[B]) Cache(duration string, verify ...Action) B {
	var check any = unset{}
	if len(verify) > 0 {
		check = verify[0]
	}
	return a.set("cache", Obj("for", duration, "verify", check), replaceIt)
}

// ForEach runs the action once per element of a list, a list-valued template or a FileValue.
func (a actionKeys[B]) ForEach(values Valueish) B { return a.set("forEach", values, replaceIt) }

// Parallel is how many loop iterations run at a time.
func (a actionKeys[B]) Parallel(count int) B { return a.set("parallel", count, replaceIt) }

// Saves names what a script or test action saves, for `vc check`; later calls add more.
func (a actionKeys[B]) Saves(names ...string) B { return a.set("saves", listOf(names), appendIt) }

// Cleanup(false) keeps what the call made.
func (a actionKeys[B]) Cleanup(enabled bool) B { return a.set("cleanup", enabled, replaceIt) }

// CallAction is a `call:` action.
type CallAction struct {
	actionKeys[CallAction]
}

func callActionOf(n node) CallAction {
	return CallAction{actionKeys[CallAction]{runnable[CallAction]{request[CallAction]{base[CallAction]{n: n, make: callActionOf}}}}}
}

// OtherAction is a `test:`, `script:` or `command:` action.
type OtherAction struct {
	actionKeys[OtherAction]
}

func otherActionOf(n node) OtherAction {
	return OtherAction{actionKeys[OtherAction]{runnable[OtherAction]{request[OtherAction]{base[OtherAction]{n: n, make: otherActionOf}}}}}
}

// Call calls an api by ID: Call("users#create").Vars(Obj("email", Fake.Email())).
func Call(api string) CallAction {
	return callActionOf(newNode(actionLead, entry{key: "call", value: api}))
}

// APICall calls an api by ID with vars, as generated code does.
func APICall(id string, vars Object) CallAction {
	entries := []entry{{key: "call", value: id}}
	if len(vars.pairs) > 0 || vars.err != nil {
		entries = append(entries, entry{key: "vars", value: vars})
	}
	return callActionOf(newNode(actionLead, entries...))
}

// Reuse runs another test's calls as written: Reuse("shared.flows#logsIn").
func Reuse(testID string) OtherAction {
	return otherActionOf(newNode(actionLead, entry{key: "test", value: testID}))
}

// Fn runs a hook, Hook("/hooks/seed.ts#seedProducts"), or an inline Go function (tier 3, D340)
// as a `script:` action.
func Fn[F Function](f F) OtherAction {
	return otherActionOf(newNode(actionLead, entry{key: "script", value: hookRef(f)}))
}

// CommandOptions are a command's optional keys (D1149).
type CommandOptions struct {
	// Dir is the folder it runs in.
	Dir Valueish
	// Env are variables of its own.
	Env Valueish
	// Background keeps it running after the step, until one ready of port, url or log holds:
	// Obj("ready", Obj("port", 8080), "within", "30s").
	Background Valueish
}

// Command runs a command: a shell line, Command("make seed"), or a program and its arguments
// with no shell, Command([]string{"printf", "%s", "${var.name}"}). Its exitCode, stdout and
// stderr are checked with ExitCode, Stdout and Stderr.
func Command(line Valueish, opts ...CommandOptions) OtherAction {
	text, isText := line.(string)
	if isText && len(opts) == 0 {
		return otherActionOf(newNode(actionLead, entry{key: "command", value: text}))
	}
	var o CommandOptions
	if len(opts) > 0 {
		o = opts[0]
	}
	lead := "args"
	if isText {
		lead = "run"
	}
	step := Obj(lead, line, "dir", orUnset(o.Dir), "env", orUnset(o.Env), "background", orUnset(o.Background))
	return otherActionOf(newNode(actionLead, entry{key: "command", value: step}))
}

// orUnset is nil left out of the file.
func orUnset(value any) any {
	if value == nil {
		return unset{}
	}
	return value
}

// listOf is a Go slice of any element type as a []any.
func listOf[T any](items []T) []any {
	out := make([]any, len(items))
	for i, item := range items {
		out[i] = item
	}
	return out
}

// actionList is actions as a list value.
func actionList(actions []Action) []any {
	return listOf(actions)
}
