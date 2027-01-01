package vc

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"sync"

	"github.com/v007m/vc-rs/sdks/go/internal/rpc"
)

// MostPinned is how many programs one `vc sdk serve` session keeps pinned at once (D1046).
const MostPinned = 64

// Warning is something the SDK reports without failing: VIBRANIUM_CANCEL when vc could not
// cancel a run, VIBRANIUM_RELEASE when it could not release a program, VIBRANIUM_REFUSED when it
// refused a message.
type Warning struct {
	Code    string
	Message string
}

// ProjectOptions are a project's root, its defaults for every run and call, and where its
// callback errors and warnings go.
type ProjectOptions struct {
	// Root is where vibranium.config.yaml is; the working directory when empty.
	Root    string
	Profile []string
	// Sets are default `--set` values, passed sorted by key.
	Sets map[string]string
	// Env is the sidecar's environment, VIBRANIUM_BIN included; nil means os.Environ().
	Env []string
	// OnCallbackError is given each inline function's failure, a *CallbackError with the stack
	// of a panic.
	OnCallbackError func(err error, entry CallbackEntry)
	// OnWarning is told of each warning; nil writes one line to stderr with its code.
	OnWarning func(w Warning)
}

// addedFile is a file Add added: where it came from, its ID and YAML, and its source map.
type addedFile struct {
	source string
	id     string
	text   string
	built  BuiltFile
	sites  sourceMap
}

// Project is a Vibranium project the SDK drives. Files from Add go to vc as unsaved overlays, so
// nothing is written to disk. The sidecar starts on first use (D1058); Close ends it.
type Project struct {
	root      string
	opts      ProjectOptions
	callbacks *callbackRegistry
	pins      chan struct{}

	mu    sync.Mutex
	files map[string]addedFile
	runs  int

	start     sync.Mutex
	side      *sidecar
	starting  *startup
	vcVersion string
	closing   sync.WaitGroup
}

// Open is the project at opts.Root, which must be a folder.
func Open(opts ProjectOptions) (*Project, error) {
	root, err := filepath.Abs(opts.Root)
	if err != nil {
		return nil, err
	}
	if info, err := os.Stat(root); err != nil || !info.IsDir() {
		return nil, &OptionError{Option: "Root", Message: fmt.Sprintf("%s is not a folder", root)}
	}
	return &Project{root: root, opts: opts, callbacks: newCallbackRegistry(), pins: make(chan struct{}, MostPinned),
		files: map[string]addedFile{}}, nil
}

// Root is the project's root folder.
func (p *Project) Root() string { return p.root }

// VCVersion is the version of `vc` serving the project, once it started.
func (p *Project) VCVersion() string {
	p.start.Lock()
	defer p.start.Unlock()
	return p.vcVersion
}

// Add adds a builder's file as an overlay at the path its Go file gives, or source when given:
// services/users/signup_test.go gives .vibranium/build/go/services/users/signup.test.yaml.
// Under -trimpath Go gives no path on disk, so Add without a source is an error there.
func (p *Project) Add(f File, source ...string) error {
	origin, err := p.origin(f, source)
	if err != nil {
		return err
	}
	path, err := overlayPath(origin, f.Kind())
	if err != nil {
		return err
	}
	added, err := p.emit(f, origin, path)
	if err != nil {
		return err
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	if taken, ok := p.files[path]; ok {
		return fmt.Errorf("two %s files map to %s: %s and %s; give one a source path with Add(f, source)", f.Kind(), path, taken.source, origin)
	}
	p.files[path] = added
	return nil
}

// origin is the project path of the Go file that built f, or of source.
func (p *Project) origin(f File, source []string) (string, error) {
	if len(source) > 0 {
		return p.inside(source[0])
	}
	site := f.origin()
	if !site.known() {
		return "", fmt.Errorf("could not tell which Go file built this %s file: pass its path with Add(f, source)", f.Kind())
	}
	if !filepath.IsAbs(site.File) {
		return "", fmt.Errorf("the Go file that built this %s file is %s, not a path on disk, as go test "+
			"-trimpath gives it: pass its path with Add(f, source), or test without -trimpath", f.Kind(), site.File)
	}
	return p.inside(site.File)
}

// inside is path relative to the root, through symbolic links when the plain paths disagree.
func (p *Project) inside(path string) (string, error) {
	rel, err := projectPath(p.root, path)
	if err == nil || !filepath.IsAbs(path) {
		return rel, err
	}
	root, errRoot := filepath.EvalSymlinks(p.root)
	real, errPath := filepath.EvalSymlinks(path)
	if errRoot != nil || errPath != nil {
		return "", err
	}
	if rel, again := projectPath(root, real); again == nil {
		return rel, nil
	}
	return "", err
}

func (p *Project) emit(f File, origin, path string) (addedFile, error) {
	built, err := build(f, p.callbacks)
	if err != nil {
		return addedFile{}, err
	}
	text, err := built.YAML()
	if err != nil {
		return addedFile{}, err
	}
	sites, err := newSourceMap(text, built.Sites)
	if err != nil {
		return addedFile{}, err
	}
	return addedFile{source: origin, id: fileID(path, f.Kind()), text: text, built: built, sites: sites}, nil
}

// Files are each added file's YAML, by overlay path, as the SDK wrote them; no vc is needed.
func (p *Project) Files() map[string]string {
	p.mu.Lock()
	defer p.mu.Unlock()
	out := make(map[string]string, len(p.files))
	for path, added := range p.files {
		out[path] = added.text
	}
	return out
}

// FileIDs are the IDs of the added files of kind, sorted: `users.signup` for the test file of
// services/users/signup_test.go.
func (p *Project) FileIDs(kind FileKind) []string {
	p.mu.Lock()
	defer p.mu.Unlock()
	out := make([]string, 0, len(p.files))
	for _, added := range p.files {
		if added.built.Kind == kind {
			out = append(out, added.id)
		}
	}
	sort.Strings(out)
	return out
}

// SiteOf is the builder call behind a place in an added file, given as vc gives places: its
// project path and 1-based line and column.
func (p *Project) SiteOf(path string, line, column int) (CallSite, bool) {
	p.mu.Lock()
	added, ok := p.files[path]
	p.mu.Unlock()
	if !ok {
		return CallSite{}, false
	}
	return added.sites.siteAt(line, column)
}

// overlays are the added files' texts and source maps, by overlay path.
func (p *Project) overlays() (map[string]string, map[string]sourceMap) {
	p.mu.Lock()
	defer p.mu.Unlock()
	texts, sites := make(map[string]string, len(p.files)), make(map[string]sourceMap, len(p.files))
	for path, added := range p.files {
		texts[path], sites[path] = added.text, added.sites
	}
	return texts, sites
}

func (p *Project) warn(code, message string) {
	if p.opts.OnWarning != nil {
		p.opts.OnWarning(Warning{Code: code, Message: message})
		return
	}
	fmt.Fprintf(os.Stderr, "vibranium: %s: %s\n", code, message)
}

// startup is one start of the sidecar that callers wait on, each under its own ctx.
type startup struct {
	done      chan struct{}
	side      *sidecar
	err       error
	abandoned bool
}

// engine is the running sidecar's engine, started on first use. The start runs outside the lock,
// so each caller waits for it under its own ctx; a failed start is tried again by the next caller.
func (p *Project) engine(ctx context.Context) (engine, error) {
	p.start.Lock()
	if p.side != nil {
		defer p.start.Unlock()
		return engine{rpc: p.side.client}, nil
	}
	up := p.starting
	if up == nil {
		up = &startup{done: make(chan struct{})}
		p.starting = up
		// The start outlives the caller that began it: later callers wait on it too.
		go p.startUp(context.WithoutCancel(ctx), up)
	}
	p.start.Unlock()
	select {
	case <-up.done:
	case <-ctx.Done():
		return engine{}, ctx.Err()
	}
	if up.err != nil {
		return engine{}, up.err
	}
	return engine{rpc: up.side.client}, nil
}

// startUp starts the sidecar for up, and installs it unless Close gave up on it meanwhile.
func (p *Project) startUp(ctx context.Context, up *startup) {
	env := p.opts.Env
	if env == nil {
		env = os.Environ()
	}
	opts := rpc.Options{OnRefused: func(m string) { p.warn("VIBRANIUM_REFUSED", m) },
		Handlers: map[string]rpc.Handler{"callback.invoke": p.invoke}}
	s, err := startSidecar(ctx, p.root, sidecarArgs(p.opts.Profile, setList(p.opts.Sets)), env, opts)
	p.start.Lock()
	if p.starting == up {
		p.starting = nil
	}
	switch {
	case err != nil:
		up.err = err
	case up.abandoned:
		up.err = &ConnectionLostError{Reason: "the session is closed"}
		defer s.close()
	default:
		up.side, p.side, p.vcVersion = s, s, s.vcVersion
	}
	p.start.Unlock()
	if up.side != nil {
		s.client.OnFail(func(error) { p.retire(s.client) })
	}
	close(up.done)
}

// retire drops a sidecar whose connection broke, so the next operation starts a fresh one.
func (p *Project) retire(client *rpc.Client) {
	p.start.Lock()
	s := p.side
	if s == nil || s.client != client {
		p.start.Unlock()
		return
	}
	p.side = nil
	p.start.Unlock()
	p.closing.Go(s.close)
}

// Close ends the sidecar; the next operation starts a new one.
func (p *Project) Close() error {
	p.start.Lock()
	s := p.side
	p.side = nil
	if p.starting != nil {
		p.starting.abandoned = true
		p.starting = nil
	}
	p.start.Unlock()
	if s != nil {
		s.close()
	}
	p.closing.Wait()
	return nil
}
