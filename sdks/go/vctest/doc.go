// Package vctest runs Vibranium tests under `go test`: Run makes one subtest per vc test file
// and one per test instance, honouring -run, and Project gives a vc.Project for a Go test of its
// own. The `vc` binary is VIBRANIUM_BIN's; the SDK never looks on PATH.
package vctest
