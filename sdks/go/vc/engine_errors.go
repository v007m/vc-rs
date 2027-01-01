package vc

import (
	"encoding/json"
	"errors"
	"fmt"

	"github.com/v007m/vc-rs/sdks/go/internal/rpc"
)

// SidecarError is a `vc` binary that could not be found or could not start.
type SidecarError struct {
	Message string
}

func (e *SidecarError) Error() string { return e.Message }

// VersionMismatchError is a sidecar that speaks a different major contract version. It is also
// a *SidecarError to errors.As.
type VersionMismatchError struct {
	SDK string
	VC  string
}

func (e *VersionMismatchError) Error() string {
	vc := e.VC
	if vc == "" {
		vc = "(none)"
	}
	return fmt.Sprintf("vc speaks engine contract %s, this SDK speaks %s; install an SDK and a vc of the same major version", vc, e.SDK)
}

// Unwrap lets errors.As find a *SidecarError.
func (e *VersionMismatchError) Unwrap() error { return &SidecarError{Message: e.Error()} }

// ConnectionLostError is a connection to the sidecar that is gone or broke the framing.
type ConnectionLostError struct {
	Reason string
}

func (e *ConnectionLostError) Error() string { return e.Reason }

// ProtocolError is an answer vc sent that does not read as its message type. The connection
// still works, so the sidecar is kept.
type ProtocolError struct {
	Reason string
}

func (e *ProtocolError) Error() string { return e.Reason }

// EngineError is an error the engine answered with: its JSON-RPC code, and for an engine error
// (-32000) the Connect code name (not_found, invalid_argument, …).
type EngineError struct {
	Code        int
	ConnectCode string
	Message     string
	Data        json.RawMessage
}

func (e *EngineError) Error() string {
	if e.ConnectCode != "" {
		return fmt.Sprintf("%s [%s]", e.Message, e.ConnectCode)
	}
	return fmt.Sprintf("%s (%d)", e.Message, e.Code)
}

// OptionError is an option the call cannot take, refused before anything is sent to the engine.
type OptionError struct {
	Option  string
	Message string
}

func (e *OptionError) Error() string { return e.Option + ": " + e.Message }

// public is an internal/rpc error as the error type this package gives.
func public(err error) error {
	var lost *rpc.LostError
	if errors.As(err, &lost) {
		return &ConnectionLostError{Reason: lost.Reason}
	}
	var rpcErr *rpc.Error
	if errors.As(err, &rpcErr) {
		return &EngineError{Code: rpcErr.Code, ConnectCode: rpcErr.ConnectCode(), Message: rpcErr.Message, Data: rpcErr.Data}
	}
	return err
}
