// Command vibranium-build is `vc build` for Go (D1901): vc runs
//
//	go run github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build build [--portable]
//
// in the project root, at the SDK version the project's go.mod requires. It clears
// .vibranium/build/go/, lists the packages under the root that declare a TestVibranium function
// (none: nothing to build), then runs `go test -count=1 -vet=off -run '^TestVibranium'` on those
// with VIBRANIUM_BUILD set, under which each vctest.Run writes its files' YAML and maps instead of
// running them. It exits with vc's codes, and ends stdout with them as `vibranium-build: exit N`:
// 0 built, 1 tests left out under --portable, as only the test runner runs them, 2 the build
// failed, 130 interrupted.
package main

import (
	"context"
	"io"
	"os"
	"os/signal"
)

// The build's exit codes, vc's (D335).
const (
	built       = 0
	runnerOnly  = 1
	buildFailed = 2
	interrupted = 130
)

// exitLine ends stdout with the build's exit code, which vc reads: `go run` exits 1 whatever
// code its program ends with.
const exitLine = "vibranium-build: exit %d"

func main() {
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt)
	code := run(ctx, os.Args[1:], os.Stderr)
	stop()
	say(os.Stdout, exitLine, code)
	os.Exit(code)
}

// run is the build with args, reporting to out.
func run(ctx context.Context, args []string, out io.Writer) int {
	portable, ok := parseArgs(args)
	if !ok {
		say(out, "usage: vibranium-build build [--portable]")
		return buildFailed
	}
	root, err := os.Getwd()
	if err != nil {
		say(out, "error: %v", err)
		return buildFailed
	}
	code := build(ctx, root, portable, out)
	if ctx.Err() != nil {
		return interrupted
	}
	return code
}

func parseArgs(args []string) (portable, ok bool) {
	switch {
	case len(args) == 1 && args[0] == "build":
		return false, true
	case len(args) == 2 && args[0] == "build" && args[1] == "--portable":
		return true, true
	}
	return false, false
}
