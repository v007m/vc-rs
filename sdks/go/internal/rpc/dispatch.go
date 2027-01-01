package rpc

import (
	"context"
	"encoding/json"
	"fmt"
)

// message is any message the sidecar sends.
type message struct {
	ID     json.RawMessage `json:"id"`
	Method *string         `json:"method"`
	Params json.RawMessage `json:"params"`
	Result json.RawMessage `json:"result"`
	Error  json.RawMessage `json:"error"`
}

type response struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id"`
	Result  any             `json:"result,omitempty"`
	Error   *Error          `json:"error,omitempty"`
}

func (c *Client) dispatch(body []byte) {
	var m message
	if err := json.Unmarshal(body, &m); err != nil {
		c.Fail(lost("the sidecar sent a message that is not a JSON object: %.80s", body))
		return
	}
	switch {
	case m.Method != nil:
		c.incoming(*m.Method, m)
	case string(m.ID) == "null" && len(m.Error) > 0:
		if c.opts.OnRefused != nil {
			c.opts.OnRefused("the sidecar refused a message: " + toError(m.Error).Error())
		}
	default:
		c.answered(m)
	}
}

func (c *Client) answered(m message) {
	var id int64
	if json.Unmarshal(m.ID, &id) != nil {
		return
	}
	c.mu.Lock()
	p, ok := c.pending[id]
	delete(c.pending, id)
	var failed error
	if ok {
		failed = p.failed
	}
	c.mu.Unlock()
	if !ok {
		return
	}
	switch {
	case failed != nil:
		p.reply <- reply{err: failed}
	case len(m.Error) > 0:
		p.reply <- reply{err: toError(m.Error)}
	default:
		p.reply <- reply{result: m.Result}
	}
	p.release()
}

func (c *Client) incoming(method string, m message) {
	switch method {
	case RunEvent:
		c.event(m.Params)
	case CancelRequest:
		c.cancelServed(m.Params)
	default:
		c.serve(method, m)
	}
}

func (c *Client) event(params json.RawMessage) {
	var target struct {
		ID int64 `json:"id"`
	}
	if json.Unmarshal(params, &target) != nil {
		return
	}
	c.mu.Lock()
	p := c.pending[target.ID]
	var onEvent EventFunc
	if p != nil {
		onEvent = p.onEvent
	}
	c.mu.Unlock()
	if onEvent == nil {
		return
	}
	if err := onEvent(params); err != nil {
		c.mu.Lock()
		if c.pending[target.ID] == p {
			p.failed, p.onEvent = err, nil
		}
		c.mu.Unlock()
	}
}

func (c *Client) cancelServed(params json.RawMessage) {
	var target struct {
		ID json.RawMessage `json:"id"`
	}
	if json.Unmarshal(params, &target) != nil {
		return
	}
	c.mu.Lock()
	stop := c.running[string(target.ID)]
	c.mu.Unlock()
	if stop != nil {
		stop()
	}
}

// serve answers a request of the sidecar's on its own goroutine, at most MostCalls at once.
func (c *Client) serve(method string, m message) {
	if !validID(m.ID) {
		return
	}
	handler := c.opts.Handlers[method]
	if handler == nil {
		c.reply(m.ID, response{Error: &Error{Code: MethodNotFound, Message: "the SDK has no method " + method}})
		return
	}
	ctx, stop := context.WithCancel(c.base)
	key := string(m.ID)
	c.mu.Lock()
	c.running[key] = stop
	c.mu.Unlock()
	go func() {
		defer c.finish(key, stop)
		select {
		case c.serving <- struct{}{}:
			defer func() { <-c.serving }()
		case <-ctx.Done():
			return
		}
		r := answer(ctx, handler, m.Params)
		if ctx.Err() == nil {
			c.reply(m.ID, r)
		}
	}()
}

func (c *Client) finish(key string, stop context.CancelFunc) {
	stop()
	c.mu.Lock()
	delete(c.running, key)
	c.mu.Unlock()
}

// validID is a request id that is a JSON string or number.
func validID(id json.RawMessage) bool {
	var v any
	if json.Unmarshal(id, &v) != nil {
		return false
	}
	switch v.(type) {
	case string, float64:
		return true
	}
	return false
}

// answer runs handler, a panic answered as an error.
func answer(ctx context.Context, handler Handler, params json.RawMessage) (r response) {
	defer func() {
		if recovered := recover(); recovered != nil {
			r = response{Error: &Error{Code: EngineError, Message: fmt.Sprintf("panic: %v", recovered)}}
		}
	}()
	result, err := handler(ctx, params)
	if err != nil {
		return response{Error: &Error{Code: EngineError, Message: err.Error()}}
	}
	return response{Result: result}
}

// reply sends an answer; one that is not JSON or is over the limit is answered as an error
// (D1074).
func (c *Client) reply(id json.RawMessage, r response) {
	r.JSONRPC, r.ID = "2.0", id
	if r.Error == nil && r.Result == nil {
		r.Result = json.RawMessage("null")
	}
	frame, err := Encode(r)
	if err != nil {
		frame, _ = Encode(response{JSONRPC: "2.0", ID: id, Error: &Error{Code: EngineError, Message: err.Error()}})
	}
	_ = c.send(c.base, frame)
}
