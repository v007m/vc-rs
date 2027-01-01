package rpc

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"sync"
	"time"
)

// MostCalls is the most requests `vc sdk serve` runs at once, and the most of its requests the
// client serves at once.
const MostCalls = 64

const (
	// RunEvent is the notification a streamed engine/run sends for each event.
	RunEvent = "engine/runEvent"
	// CancelRequest is the notification vc sends when it gives up on a request it sent (D1073).
	CancelRequest = "$/cancelRequest"
	busyRetries   = 4
	busyBackoff   = 25 * time.Millisecond
)

// alwaysThrough are the methods that take no call slot, so a full queue can still be cancelled.
var alwaysThrough = map[string]bool{"engine/cancel": true, "engine/release": true}

// Handler answers a request the sidecar sends; its ctx ends when vc cancels the request or the
// connection closes.
type Handler func(ctx context.Context, params json.RawMessage) (any, error)

// EventFunc takes an engine/runEvent notification of a request; an error fails that request.
// It runs on the reader goroutine, so it must not block.
type EventFunc func(params json.RawMessage) error

// Options are the sidecar's requests the client answers, and where its refusals go.
type Options struct {
	Handlers map[string]Handler
	// OnRefused is told of an error answer with a null id: vc refused a message (D1504).
	OnRefused func(message string)
}

type reply struct {
	result json.RawMessage
	err    error
}

type pending struct {
	reply   chan reply
	onEvent EventFunc
	failed  error
	release func()
}

// Client is a JSON-RPC client over a pair of streams: one reader and one writer goroutine, with
// the pending requests by id.
type Client struct {
	opts     Options
	out      chan []byte
	slots    chan struct{}
	serving  chan struct{}
	done     chan struct{}
	base     context.Context
	stopBase context.CancelFunc

	mu      sync.Mutex
	pending map[int64]*pending
	running map[string]context.CancelFunc
	nextID  int64
	closed  error
	onFail  []func(error)
}

// New starts a client that reads r and writes w.
func New(r io.Reader, w io.Writer, opts Options) *Client {
	base, stop := context.WithCancel(context.Background())
	c := &Client{
		opts: opts, out: make(chan []byte), slots: make(chan struct{}, MostCalls),
		serving: make(chan struct{}, MostCalls), done: make(chan struct{}), base: base, stopBase: stop,
		pending: map[int64]*pending{}, running: map[string]context.CancelFunc{}, nextID: 1,
	}
	go c.read(r)
	go c.write(w)
	return c
}

// Done is closed once the connection has failed or closed.
func (c *Client) Done() <-chan struct{} { return c.done }

// Err is why the connection closed, or nil while it is open.
func (c *Client) Err() error {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.closed
}

// OnFail calls listener once, when the connection fails or closes.
func (c *Client) OnFail(listener func(error)) {
	c.mu.Lock()
	if c.closed == nil {
		c.onFail = append(c.onFail, listener)
		c.mu.Unlock()
		return
	}
	err := c.closed
	c.mu.Unlock()
	listener(err)
}

// Fail fails every request in flight, and every later one, with err.
func (c *Client) Fail(err error) {
	c.mu.Lock()
	if c.closed != nil {
		c.mu.Unlock()
		return
	}
	c.closed = err
	waiting, listeners := c.pending, c.onFail
	c.pending, c.onFail = map[int64]*pending{}, nil
	causes := make(map[*pending]error, len(waiting))
	for _, p := range waiting {
		causes[p] = err
		if p.failed != nil {
			causes[p] = p.failed
		}
	}
	close(c.done)
	c.mu.Unlock()
	c.stopBase()
	for p, cause := range causes {
		p.reply <- reply{err: cause}
		p.release()
	}
	for _, listener := range listeners {
		listener(err)
	}
}

// Call sends a request and waits for its result. Past MostCalls it waits for a slot, and if ctx
// ends while it waits, it leaves unsent (D1069). If ctx ends after it is sent, Call returns and
// the slot stays held until vc answers. A busy answer is retried after 25, 50, 100 and 200 ms.
func (c *Client) Call(ctx context.Context, method string, params any, onEvent EventFunc) (json.RawMessage, error) {
	return c.call(ctx, method, params, callOpts{onEvent: onEvent})
}

// Stream is Call for a request that must be answered, such as a run: ctx governs only the wait
// for a slot, and once the request is sent, onSent is called and Stream waits for vc's answer
// (or the connection's end) whatever ctx does. A busy answer is retried, and onSent runs once.
func (c *Client) Stream(ctx context.Context, method string, params any, onEvent EventFunc, onSent func()) (json.RawMessage, error) {
	if onSent != nil {
		onSent = sync.OnceFunc(onSent)
	}
	return c.call(ctx, method, params, callOpts{onEvent: onEvent, onSent: onSent, answered: true})
}

type callOpts struct {
	onEvent  EventFunc
	onSent   func()
	answered bool
}

func (c *Client) call(ctx context.Context, method string, params any, opts callOpts) (json.RawMessage, error) {
	for attempt := 0; ; attempt++ {
		result, err := c.callOnce(ctx, method, params, opts)
		var rpcErr *Error
		if !errors.As(err, &rpcErr) || rpcErr.Code != Busy || attempt >= busyRetries {
			return result, err
		}
		select {
		case <-time.After(busyBackoff << attempt):
		case <-ctx.Done():
			return nil, ctx.Err()
		}
	}
}

func (c *Client) callOnce(ctx context.Context, method string, params any, opts callOpts) (json.RawMessage, error) {
	if err := ctx.Err(); err != nil {
		return nil, err
	}
	release, err := c.acquire(ctx, method)
	if err != nil {
		return nil, err
	}
	id, p, err := c.register(opts.onEvent, release)
	if err != nil {
		return nil, err
	}
	frame, err := Encode(request{JSONRPC: "2.0", ID: id, Method: method, Params: params})
	if err == nil {
		err = c.send(ctx, frame)
	}
	if err != nil {
		c.drop(id)
		return nil, err
	}
	if opts.onSent != nil {
		opts.onSent()
	}
	if opts.answered {
		r := <-p.reply
		return r.result, r.err
	}
	select {
	case r := <-p.reply:
		return r.result, r.err
	case <-ctx.Done():
		c.abandon(id)
		return nil, ctx.Err()
	}
}

type request struct {
	JSONRPC string `json:"jsonrpc"`
	ID      int64  `json:"id"`
	Method  string `json:"method"`
	Params  any    `json:"params"`
}

func (c *Client) acquire(ctx context.Context, method string) (func(), error) {
	if alwaysThrough[method] {
		return func() {}, nil
	}
	select {
	case c.slots <- struct{}{}:
		return sync.OnceFunc(func() { <-c.slots }), nil
	case <-ctx.Done():
		return nil, ctx.Err()
	case <-c.done:
		return nil, c.Err()
	}
}

func (c *Client) register(onEvent EventFunc, release func()) (int64, *pending, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.closed != nil {
		release()
		return 0, nil, c.closed
	}
	id := c.nextID
	c.nextID++
	p := &pending{reply: make(chan reply, 1), onEvent: onEvent, release: release}
	c.pending[id] = p
	return id, p, nil
}

// drop takes back a request that was never sent.
func (c *Client) drop(id int64) {
	c.mu.Lock()
	p, ok := c.pending[id]
	delete(c.pending, id)
	c.mu.Unlock()
	if ok {
		p.release()
	}
}

// abandon stops a sent request's events; its slot is freed when vc answers.
func (c *Client) abandon(id int64) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if p, ok := c.pending[id]; ok {
		p.onEvent = nil
	}
}

func (c *Client) send(ctx context.Context, frame []byte) error {
	select {
	case c.out <- frame:
		return nil
	case <-c.done:
		return c.Err()
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (c *Client) write(w io.Writer) {
	for {
		select {
		case frame := <-c.out:
			if _, err := w.Write(frame); err != nil {
				c.Fail(lost("could not write to the sidecar: %v", err))
				return
			}
		case <-c.done:
			return
		}
	}
}

func (c *Client) read(r io.Reader) {
	frames := NewFrameReader(r)
	for {
		body, err := frames.Next()
		switch {
		case errors.Is(err, io.EOF):
			c.Fail(lost("the sidecar closed its output"))
			return
		case err != nil:
			c.Fail(lost("the sidecar broke the framing: %v", err))
			return
		}
		c.dispatch(body)
	}
}
