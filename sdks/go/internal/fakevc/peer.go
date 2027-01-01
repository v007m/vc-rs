package fakevc

import (
	"encoding/json"
	"io"
	"sync"

	"github.com/v007m/vc-rs/sdks/go/internal/rpc"
)

// Message is one decoded message, its keys as JSON gives them.
type Message map[string]any

// Peer is vc's end of a connection.
type Peer struct {
	frames *rpc.FrameReader
	mu     sync.Mutex
	w      io.WriteCloser
	r      io.Closer
}

// Pipe is a connection: the client's reader and writer, and vc's end.
func Pipe() (io.Reader, io.Writer, *Peer) {
	toClient, fromVC := io.Pipe()
	toVC, fromClient := io.Pipe()
	return toClient, fromClient, &Peer{frames: newFrames(toVC), w: fromVC, r: toVC}
}

func newFrames(r io.Reader) *rpc.FrameReader { return rpc.NewFrameReader(r) }

// Read is the next message the client sent.
func (p *Peer) Read() (Message, error) {
	body, err := p.frames.Next()
	if err != nil {
		return nil, err
	}
	var m Message
	err = json.Unmarshal(body, &m)
	return m, err
}

// Send writes a message to the client.
func (p *Peer) Send(m any) error {
	frame, err := rpc.Encode(m)
	if err != nil {
		return err
	}
	return p.Raw(frame)
}

// Raw writes bytes to the client as they are.
func (p *Peer) Raw(data []byte) error {
	p.mu.Lock()
	defer p.mu.Unlock()
	_, err := p.w.Write(data)
	return err
}

// Reply answers a request with a result.
func (p *Peer) Reply(id, result any) error {
	return p.Send(Message{"jsonrpc": "2.0", "id": id, "result": result})
}

// Refuse answers a request with an error.
func (p *Peer) Refuse(id any, code int, text string, data any) error {
	body := Message{"code": code, "message": text}
	if data != nil {
		body["data"] = data
	}
	return p.Send(Message{"jsonrpc": "2.0", "id": id, "error": body})
}

// Close ends vc's output, as a sidecar that exits does, and stops reading.
func (p *Peer) Close() {
	_ = p.w.Close()
	_ = p.r.Close()
}
