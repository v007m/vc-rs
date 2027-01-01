package vc

import (
	"context"
	"strconv"
	"sync"
)

// Hook names a function in a hook file, "/hooks/fixtures.ts#seedShop" (tier 2): it runs
// everywhere, `vc run` included, in the engine's QuickJS (D340).
type Hook string

// Input is what the engine passes an inline function.
type Input = map[string]any

// InlineFunc is a Go function where a hook goes (tier 3, D340): it runs in this process, so only
// under the Go test runner. Its result must be JSON.
type InlineFunc = func(ctx context.Context, input Input) (any, error)

// Function is a hook or an inline Go function, checked at compile time (D1889).
type Function interface {
	Hook | func(context.Context, Input) (any, error)
}

// callback is an inline function where a hook reference goes, written `callback:<id>` (D1070).
type callback struct {
	fn   InlineFunc
	site CallSite
}

func (c *callback) vcBuild(ctx buildCtx) (any, error) {
	ctx.record(c.site)
	if ctx.namer == nil {
		return nil, ctx.failf("this build has no place for inline functions")
	}
	id, err := ctx.namer.name(c, c.site)
	if err != nil {
		return nil, ctx.failf("%v", err)
	}
	return "callback:" + id, nil
}

// hookRef is a hook's reference as written, or an inline function as a callback.
func hookRef[F Function](f F) any {
	switch v := any(f).(type) {
	case Hook:
		return string(v)
	case func(context.Context, Input) (any, error):
		if v == nil {
			return invalid{misuse("an inline function must not be nil")}
		}
		return &callback{fn: v, site: captureSite()}
	}
	return invalid{misuse("%T is neither a Hook nor an inline function", f)}
}

// CallbackEntry is one registered inline function: the ID vc knows it by and the builder call
// that wrote it.
type CallbackEntry struct {
	ID   string
	Site CallSite
	fn   InlineFunc
}

// callbackRegistry gives each inline function an ID, `cb1`, `cb2`, …, the same each time the
// same builder value is built.
type callbackRegistry struct {
	mu      sync.Mutex
	ids     map[*callback]string
	entries map[string]CallbackEntry
}

func newCallbackRegistry() *callbackRegistry {
	return &callbackRegistry{ids: map[*callback]string{}, entries: map[string]CallbackEntry{}}
}

func (r *callbackRegistry) name(function any, site CallSite) (string, error) {
	c, ok := function.(*callback)
	if !ok {
		return "", &BuildError{Site: site, Message: "not an inline function"}
	}
	r.mu.Lock()
	defer r.mu.Unlock()
	if id, known := r.ids[c]; known {
		return id, nil
	}
	id := "cb" + strconv.Itoa(len(r.entries)+1)
	r.ids[c] = id
	r.entries[id] = CallbackEntry{ID: id, Site: site, fn: c.fn}
	return id, nil
}

// get is the entry registered under id.
func (r *callbackRegistry) get(id string) (CallbackEntry, bool) {
	r.mu.Lock()
	defer r.mu.Unlock()
	entry, ok := r.entries[id]
	return entry, ok
}
