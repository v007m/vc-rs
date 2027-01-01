// Package rpc is JSON-RPC 2.0 over a pair of byte streams with Content-Length framing, as
// `vc sdk serve` speaks it on stdio (D1044, D1047, D1072–D1074). It uses the standard library
// only, and never opens a socket.
package rpc
