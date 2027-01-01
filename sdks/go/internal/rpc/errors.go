package rpc

import (
	"encoding/json"
	"fmt"
)

// The JSON-RPC error codes vc answers with.
const (
	// EngineError is an engine error; its data names the Connect code.
	EngineError = -32000
	// Busy is vc's answer to a request past MostCalls.
	Busy = -32001
	// MethodNotFound answers a method the other side does not have.
	MethodNotFound = -32601
	// InvalidParams answers a refused initialize.
	InvalidParams = -32602
)

// Error is a JSON-RPC error the sidecar answered with.
type Error struct {
	Code    int             `json:"code"`
	Message string          `json:"message"`
	Data    json.RawMessage `json:"data,omitempty"`
}

func (e *Error) Error() string { return fmt.Sprintf("%s (%d)", e.Message, e.Code) }

// ConnectCode is an engine error's Connect code name (not_found, invalid_argument, …), or "".
func (e *Error) ConnectCode() string {
	if e.Code != EngineError {
		return ""
	}
	var data struct {
		Code string `json:"code"`
	}
	if json.Unmarshal(e.Data, &data) != nil {
		return ""
	}
	return data.Code
}

// toError reads an error object leniently: a code that is no integer is 0, as in the other SDKs.
func toError(raw json.RawMessage) *Error {
	var body struct {
		Code    json.RawMessage `json:"code"`
		Message any             `json:"message"`
		Data    json.RawMessage `json:"data"`
	}
	_ = json.Unmarshal(raw, &body)
	out := &Error{Data: body.Data}
	_ = json.Unmarshal(body.Code, &out.Code)
	if body.Message != nil {
		out.Message = fmt.Sprint(body.Message)
	}
	return out
}

// LostError is a connection to the sidecar that is gone or broke the protocol.
type LostError struct {
	Reason string
}

func (e *LostError) Error() string { return e.Reason }

func lost(format string, args ...any) error {
	return &LostError{Reason: fmt.Sprintf(format, args...)}
}
