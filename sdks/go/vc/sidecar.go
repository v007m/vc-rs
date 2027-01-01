package vc

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os/exec"
	"strings"
	"sync"
	"time"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/rpc"
)

// ContractVersion is the engine.v1 contract version this SDK speaks.
const ContractVersion = "1.0.0"

const (
	stderrTail = 64 << 10
	deathGrace = time.Second
	closeGrace = 15 * time.Second
	// drainGrace is how long vc's stderr is read after vc has exited.
	drainGrace = 2 * time.Second
)

// tail keeps the last bytes written to it.
type tail struct {
	mu   sync.Mutex
	data []byte
}

func (t *tail) Write(p []byte) (int, error) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.data = append(t.data, p...)
	if over := len(t.data) - stderrTail; over > 0 {
		t.data = t.data[over:]
	}
	return len(p), nil
}

func (t *tail) String() string {
	t.mu.Lock()
	defer t.mu.Unlock()
	return strings.TrimSpace(strings.ToValidUTF8(string(t.data), "\uFFFD"))
}

// sidecar is a running `vc sdk serve` and the client that talks to it.
type sidecar struct {
	bin       string
	cmd       *exec.Cmd
	stdin     io.Closer
	client    *rpc.Client
	stderr    *tail
	exited    chan struct{}
	vcVersion string
}

// sidecarArgs are `vc sdk serve` with the default profiles and `--set` values.
func sidecarArgs(profiles, sets []string) []string {
	args := []string{"sdk", "serve"}
	if len(profiles) > 0 {
		args = append(args, "--profile", strings.Join(profiles, ","))
	}
	for _, set := range sets {
		args = append(args, "--set", set)
	}
	return args
}

// spawn starts `bin args` in root with env and no shell, its stderr piped, never inherited.
func spawn(bin, root string, args, env []string, opts rpc.Options) (*sidecar, error) {
	cmd := exec.Command(bin, args...) //nolint:gosec // the binary the user named in VIBRANIUM_BIN
	cmd.Dir, cmd.Env, cmd.SysProcAttr = root, env, sidecarAttrs()
	s := &sidecar{bin: bin, cmd: cmd, stderr: &tail{}, exited: make(chan struct{})}
	// Stderr is copied by exec itself, and WaitDelay bounds that copy once vc has exited, so a
	// child of vc that still holds its stderr cannot keep Wait, and so Close, from returning.
	cmd.Stderr, cmd.WaitDelay = s.stderr, drainGrace
	stdin, errIn := cmd.StdinPipe()
	stdout, errOut := cmd.StdoutPipe()
	if err := errors.Join(errIn, errOut); err != nil {
		return nil, &SidecarError{Message: fmt.Sprintf("could not start %s: %v", bin, err)}
	}
	if err := cmd.Start(); err != nil {
		return nil, &SidecarError{Message: fmt.Sprintf("could not start %s: %v", bin, err)}
	}
	s.stdin, s.client = stdin, rpc.New(stdout, stdin, opts)
	go func() {
		<-s.client.Done()
		_ = cmd.Wait()
		close(s.exited)
	}()
	return s, nil
}

// startSidecar starts the sidecar and exchanges contract versions (D1058–D1060, D1093).
func startSidecar(ctx context.Context, root string, args, env []string, opts rpc.Options) (*sidecar, error) {
	bin, err := vcBinary(env)
	if err != nil {
		return nil, err
	}
	s, err := spawn(bin, root, args, env, opts)
	if err != nil {
		return nil, err
	}
	if err := s.initialize(ctx); err != nil {
		s.close()
		return nil, err
	}
	return s, nil
}

func (s *sidecar) initialize(ctx context.Context) error {
	raw, err := s.client.Call(ctx, "initialize", map[string]string{"contractVersion": ContractVersion}, nil)
	if err != nil {
		return s.startError(err)
	}
	var init enginev1.InitializeResponse
	if err := decode(raw, &init); err != nil {
		return err
	}
	if major(init.GetContractVersion()) != major(ContractVersion) {
		return &VersionMismatchError{SDK: ContractVersion, VC: init.GetContractVersion()}
	}
	s.vcVersion = init.GetVcVersion()
	return nil
}

// startError is why the start failed: a refused contract version, or a child that died.
func (s *sidecar) startError(err error) error {
	if server, ok := refusedContract(err); ok {
		return &VersionMismatchError{SDK: ContractVersion, VC: server}
	}
	var lost *rpc.LostError
	if !errors.As(err, &lost) {
		return public(err)
	}
	select {
	case <-s.exited:
	case <-time.After(deathGrace):
		return &SidecarError{Message: fmt.Sprintf("%s sdk serve broke the protocol: %v", s.bin, err)}
	}
	message := fmt.Sprintf("%s sdk serve exited with %s", s.bin, exitText(s.cmd.ProcessState.String()))
	if text := s.stderr.String(); text != "" {
		message += ":\n" + text
	}
	return &SidecarError{Message: message}
}

// exitText is a process state as "code 3" or "signal: killed".
func exitText(state string) string {
	if code, ok := strings.CutPrefix(state, "exit status "); ok {
		return "code " + code
	}
	return state
}

// refusedContract is the contract version vc names when it refuses this SDK's at initialize.
func refusedContract(err error) (string, bool) {
	var rpcErr *rpc.Error
	if !errors.As(err, &rpcErr) || rpcErr.Code != rpc.InvalidParams {
		return "", false
	}
	var data struct {
		Kind   string `json:"kind"`
		Server string `json:"server"`
	}
	if json.Unmarshal(rpcErr.Data, &data) != nil || data.Kind != "contractVersion" {
		return "", false
	}
	return data.Server, true
}

func major(version string) string {
	first, _, _ := strings.Cut(version, ".")
	return first
}

// close ends the session: the sidecar exits once its input closes, within 15 s (vc's 5 s for
// calls and up to 10 s for cleanups), or is killed.
func (s *sidecar) close() {
	s.client.Fail(&rpc.LostError{Reason: "the session is closed"})
	_ = s.stdin.Close()
	select {
	case <-s.exited:
	case <-time.After(closeGrace):
		_ = s.cmd.Process.Kill()
		<-s.exited
	}
}
