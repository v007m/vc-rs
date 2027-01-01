package vc

// base is what every builder holds: its node, and how a new node becomes the builder again, so
// the shared setters return the caller's own builder type.
type base[B any] struct {
	n    node
	make func(node) B
}

func (b base[B]) set(key string, value any, how combine) B {
	return b.make(b.n.with(key, value, how))
}

func (b base[B]) vcBuild(ctx buildCtx) (any, error) {
	return b.n.vcBuild(ctx)
}

// origin is where the builder was started.
func (b base[B]) origin() CallSite { return b.n.site }

// Raw sets keys as written, for anything the builders have no method for: a Map or an Object.
func (b base[B]) Raw(keys Valueish) B {
	return b.make(b.n.raw(keys))
}

// request holds the keys a request shares: vars, auth, headers, query, body, expect, save,
// timeout, exchange and tools.
type request[B any] struct {
	base[B]
}

// Vars merges vars into the earlier ones.
func (r request[B]) Vars(vars Valueish) B { return r.set("vars", vars, mergeIt) }

// Auth is an auth by name, "demoLogin", or written out as a map.
func (r request[B]) Auth(auth Valueish) B { return r.set("auth", auth, replaceIt) }

// AuthWith is an auth by name with vars for it: `auth: {use: name, vars: …}`.
func (r request[B]) AuthWith(name string, vars Valueish) B {
	return r.set("auth", Obj("use", name, "vars", vars), replaceIt)
}

// Headers merges headers into the earlier ones.
func (r request[B]) Headers(headers Valueish) B { return r.set("headers", headers, mergeIt) }

// Query merges query parameters into the earlier ones.
func (r request[B]) Query(query Valueish) B { return r.set("query", query, mergeIt) }

// Body is the request body.
func (r request[B]) Body(body Valueish) B { return r.set("body", body, replaceIt) }

// Expect adds checks to the earlier ones: Expect(Status(200), Body("$.id").Exists()).
func (r request[B]) Expect(checks ...Check) B {
	return r.set("expect", expectation{checks: checks}, mergeIt)
}

// Save merges values to save as vars: Save(Obj("userId", Body("$.id"))).
func (r request[B]) Save(values Valueish) B { return r.set("save", values, mergeIt) }

// Timeout is how long the request may take: "5s".
func (r request[B]) Timeout(duration string) B { return r.set("timeout", duration, replaceIt) }

// Exchange is the messages of a stream or socket, from Send and Receive.
func (r request[B]) Exchange(items ...Valueish) B { return r.set("exchange", items, replaceIt) }

// Tools merges how a looped call answers the model's tools, by name (D1357).
func (r request[B]) Tools(tools Valueish) B { return r.set("tools", tools, mergeIt) }

// Send is an exchange item that sends a message.
func Send(message Valueish) Object { return Obj("send", message) }

// Receive is an exchange item that waits for one message, or several in order.
func Receive(expected ...Valueish) Object {
	if len(expected) == 1 {
		return Obj("receive", expected[0])
	}
	return Obj("receive", expected)
}

// Polling repeats a request until its checks pass.
type Polling struct {
	// Until are the checks that end the polling.
	Until []Check
	// Every is the pause between tries: "1s"; left out when empty, as Until is.
	Every string
	// Timeout is how long polling may take; left out when empty.
	Timeout string
}

// LoopOptions talk with an api's model in turns, answering its tools from Tools (D1350).
type LoopOptions struct {
	// Max is the most turns; left out when 0.
	Max int
	// Until are checks that end the conversation early.
	Until []Check
	// User is a simulated user that answers each reply (D1371): SimUser(…).
	User Valueish
}

// runnable adds the keys a test and an action share: retry, poll, repeat and loop.
type runnable[B any] struct {
	request[B]
}

// Retry is a count, Retry(3), or Retry(Obj("max", 3, "delay", "1s")).
func (r runnable[B]) Retry(retry Valueish) B { return r.set("retry", retry, replaceIt) }

// Poll repeats the request until the checks pass.
func (r runnable[B]) Poll(p Polling) B {
	return r.set("poll", Obj("until", checksOrUnset(p.Until), "every", optional(p.Every), "timeout", optional(p.Timeout)), replaceIt)
}

// checksOrUnset are checks as an expectation, left out when there are none.
func checksOrUnset(checks []Check) any {
	if len(checks) == 0 {
		return unset{}
	}
	return expectation{checks: checks}
}

// Repeat runs the request times times.
func (r runnable[B]) Repeat(times int) B { return r.set("repeat", times, replaceIt) }

// Loop talks with the api's model in turns (D1350).
func (r runnable[B]) Loop(l LoopOptions) B {
	until := checksOrUnset(l.Until)
	return r.set("loop", Obj("max", optional(l.Max), "until", until, "user", orUnset(l.User)), replaceIt)
}

// optional is the zero value left out of the file.
func optional[T comparable](value T) any {
	var zero T
	if value == zero {
		return unset{}
	}
	return value
}

// reasonUntil is a reason on its own, or with the date it stops applying.
func reasonUntil(reason string, until []string) any {
	if len(until) == 0 {
		return reason
	}
	return Obj("reason", reason, "until", until[0])
}
