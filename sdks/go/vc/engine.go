package vc

import (
	"context"
	"encoding/json"
	"fmt"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/rpc"
	"google.golang.org/protobuf/encoding/protojson"
	"google.golang.org/protobuf/proto"
)

var (
	toJSON   = protojson.MarshalOptions{}
	fromJSON = protojson.UnmarshalOptions{DiscardUnknown: true}
)

// decode reads a result as its message type; unknown fields from a newer vc are ignored, and
// one that does not read is a *ProtocolError.
func decode(raw json.RawMessage, into proto.Message) error {
	if len(raw) == 0 || string(raw) == "null" {
		raw = json.RawMessage("{}")
	}
	if err := fromJSON.Unmarshal(raw, into); err != nil {
		name := into.ProtoReflect().Descriptor().FullName()
		return &ProtocolError{Reason: fmt.Sprintf("the sidecar sent a malformed %s: %v", name, err)}
	}
	return nil
}

// engine is typed engine.v1 calls over JSON-RPC (`engine/<rpc>`), after initialize.
type engine struct {
	rpc *rpc.Client
}

// call sends req as protobuf JSON and reads the result into resp.
func (e engine) call(ctx context.Context, method string, req, resp proto.Message) error {
	params, err := toJSON.Marshal(req)
	if err != nil {
		return err
	}
	raw, err := e.rpc.Call(ctx, method, json.RawMessage(params), nil)
	if err != nil {
		return public(err)
	}
	return decode(raw, resp)
}

// compile compiles the overlay. A pinned compile, once sent, waits for vc's answer whatever ctx
// does, so the caller gets the handle to release and vc never holds a pin no one knows of.
func (e engine) compile(ctx context.Context, overlay map[string]string, pin bool) (*enginev1.CompileResponse, error) {
	req, resp := &enginev1.CompileRequest{Overlay: overlay, Pin: pin}, &enginev1.CompileResponse{}
	if !pin {
		return resp, e.call(ctx, "engine/compile", req, resp)
	}
	params, err := toJSON.Marshal(req)
	if err != nil {
		return nil, err
	}
	raw, err := e.rpc.Stream(ctx, "engine/compile", json.RawMessage(params), nil, nil)
	if err != nil {
		return nil, public(err)
	}
	if err := decode(raw, resp); err != nil {
		return nil, e.dropPin(raw, err)
	}
	return resp, nil
}

// dropPin releases the handle a pinned compile's malformed answer still names, so vc holds no
// pin no one knows of, and says whether it could.
func (e engine) dropPin(raw json.RawMessage, failed error) error {
	var loose struct {
		Program string `json:"program"`
	}
	if json.Unmarshal(raw, &loose) != nil || loose.Program == "" {
		return &ProtocolError{Reason: failed.Error() + "; no program handle could be read from it, so vc may hold its pin until the session ends"}
	}
	if err := e.release(context.Background(), loose.Program); err != nil {
		return &ProtocolError{Reason: fmt.Sprintf("%v; releasing its program %s failed too: %v", failed, loose.Program, err)}
	}
	return failed
}

func (e engine) release(ctx context.Context, program string) error {
	return e.call(ctx, "engine/release", &enginev1.ReleaseRequest{Program: program}, &enginev1.ReleaseResponse{})
}

func (e engine) plan(ctx context.Context, req *enginev1.PlanRequest) (*enginev1.PlanResponse, error) {
	resp := &enginev1.PlanResponse{}
	return resp, e.call(ctx, "engine/plan", req, resp)
}

func (e engine) export(ctx context.Context, program string) (*enginev1.ExportResponse, error) {
	resp := &enginev1.ExportResponse{}
	return resp, e.call(ctx, "engine/export", &enginev1.ExportRequest{Program: program}, resp)
}

func (e engine) callAPI(ctx context.Context, req *enginev1.CallRequest) (*enginev1.CallResponse, error) {
	resp := &enginev1.CallResponse{}
	return resp, e.call(ctx, "engine/call", req, resp)
}

func (e engine) listRuns(ctx context.Context, req *enginev1.ListRunsRequest) (*enginev1.ListRunsResponse, error) {
	resp := &enginev1.ListRunsResponse{}
	return resp, e.call(ctx, "engine/listRuns", req, resp)
}

func (e engine) getRun(ctx context.Context, req *enginev1.GetRunRequest) (*enginev1.GetRunResponse, error) {
	resp := &enginev1.GetRunResponse{}
	return resp, e.call(ctx, "engine/getRun", req, resp)
}
