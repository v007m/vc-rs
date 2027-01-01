package vc

import (
	"context"
	"encoding/json"
	"fmt"
	"path/filepath"
	"runtime/debug"
)

// CallbackError is an inline function that failed: its error, or the panic it raised with the
// stack, and the entry it was registered as. Its message names the Go file without its folder. OnCallbackError is given it; vc is answered with
// its message alone, which vc cuts to 4096 characters.
type CallbackError struct {
	Entry CallbackEntry
	Err   error
	// Stack is the goroutine's stack when the function panicked; nil when it returned an error.
	Stack []byte
}

func (e *CallbackError) Error() string {
	site := e.Entry.Site
	site.File = filepath.Base(site.File)
	return fmt.Sprintf("inline function %s (%s) failed: %v", e.Entry.ID, FormatSite(site, ""), e.Err)
}

func (e *CallbackError) Unwrap() error { return e.Err }

// invokeParams are callback.invoke's parameters: the callback's ID and its input.
type invokeParams struct {
	ID    string `json:"id"`
	Input Input  `json:"input"`
}

// invoke answers callback.invoke: it runs the inline function the ID names with its input (D1072).
// ctx ends on $/cancelRequest or when the connection closes (D1073).
func (p *Project) invoke(ctx context.Context, params json.RawMessage) (any, error) {
	var req invokeParams
	if err := json.Unmarshal(params, &req); err != nil {
		return nil, fmt.Errorf("callback.invoke's parameters: %w", err)
	}
	entry, ok := p.callbacks.get(req.ID)
	if !ok {
		return nil, fmt.Errorf("this project has no inline function %s", req.ID)
	}
	result, err := call(ctx, entry, req.Input)
	if err != nil && p.opts.OnCallbackError != nil {
		p.opts.OnCallbackError(err, entry)
	}
	if err != nil {
		return nil, err
	}
	return result, nil
}

// call runs one inline function; a panic, or a result that is not JSON, is a *CallbackError.
func call(ctx context.Context, entry CallbackEntry, input Input) (result json.RawMessage, err error) {
	defer func() {
		if r := recover(); r != nil {
			err = &CallbackError{Entry: entry, Err: fmt.Errorf("panic: %v", r), Stack: debug.Stack()}
		}
	}()
	value, err := entry.fn(ctx, input)
	if err != nil {
		return nil, &CallbackError{Entry: entry, Err: err}
	}
	result, err = json.Marshal(value)
	if err != nil {
		return nil, &CallbackError{Entry: entry, Err: fmt.Errorf("its result is not JSON: %w", err)}
	}
	return result, nil
}
