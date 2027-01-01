package vctest

import (
	"context"
	"errors"
	"fmt"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/buildstatus"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// build is Run under `vc build` (D1901): it exports the Files instead of running them, writes
// each with its .map.json under .vibranium/build/go/, tells vibranium-build how it went in a
// status file in dir, and shows that as a skipped subtest. t itself goes on, so every Run in a
// TestVibranium function is built.
func build(t *testing.T, opts Options, dir string) {
	t.Helper()
	status := exported(t.Context(), opts)
	if here, err := os.Getwd(); err == nil {
		status.Dir = here
	}
	if err := buildstatus.Write(dir, status); err != nil {
		t.Fatal(err)
	}
	t.Run("vc build", func(st *testing.T) { st.Skip("vc build: written, not run") })
}

// exported is the build of opts' Files.
func exported(ctx context.Context, opts Options) buildstatus.Status {
	p, err := open(opts, nil)
	if err != nil {
		return failed(err.Error())
	}
	defer func() { _ = p.Close() }()
	export, err := p.Export(ctx)
	var compile *vc.CompileError
	if errors.As(err, &compile) {
		return notCompiled(p, compile.Diagnostics)
	}
	if err != nil {
		return failed(err.Error())
	}
	lines, broken := codeDiagnostics(p, export.Diagnostics)
	if broken {
		return buildstatus.Status{Failed: true, Lines: append(lines, "error: the code tests do not compile")}
	}
	written, err := writeBuild(p, export.Files)
	if err != nil {
		return buildstatus.Status{Failed: true, Written: written, Lines: append(lines, "error: "+err.Error())}
	}
	for _, left := range export.RunnerOnly {
		lines = append(lines, skipped(p.Root(), left))
	}
	return buildstatus.Status{Written: written, RunnerOnly: len(export.RunnerOnly), Lines: lines}
}

// notCompiled is a build whose project gave no program: the code files' diagnostics, then each
// error in the project's other files, which stopped the compile too.
func notCompiled(p *vc.Project, diagnostics []vc.Diagnostic) buildstatus.Status {
	lines, broken := codeDiagnostics(p, diagnostics)
	own := ownFiles(p)
	if broken {
		return buildstatus.Status{Failed: true, Lines: append(lines, "error: the code tests do not compile")}
	}
	for _, d := range diagnostics {
		if d.Severity == vc.SeverityError && !own(d) {
			lines = append(lines, d.Format(p.Root()))
		}
	}
	return buildstatus.Status{Failed: true, Lines: append(lines, "error: the project does not compile, so nothing was built; `vc check` lists every error")}
}

func failed(message string) buildstatus.Status {
	return buildstatus.Status{Failed: true, Lines: []string{"error: " + message}}
}

// codeDiagnostics are the diagnostics in this Run's own files, which are the build's to report,
// and whether one is an error. Another package's built files are its own build's to report.
func codeDiagnostics(p *vc.Project, diagnostics []vc.Diagnostic) ([]string, bool) {
	var lines []string
	broken, own := false, ownFiles(p)
	for _, d := range diagnostics {
		if !own(d) {
			continue
		}
		lines = append(lines, d.Format(p.Root()))
		broken = broken || d.Severity == vc.SeverityError
	}
	return lines, broken
}

// ownFiles tells a diagnostic in a file this Run added: at one of its builder calls, or at one
// of its overlay paths.
func ownFiles(p *vc.Project) func(vc.Diagnostic) bool {
	files := p.Files()
	return func(d vc.Diagnostic) bool {
		if d.Site != nil {
			return true
		}
		_, ok := files[pathOf(d)]
		return ok
	}
}

func pathOf(d vc.Diagnostic) string {
	if d.At == nil {
		return ""
	}
	return d.At.File
}

// writeBuild writes each exported file, and its map when the project added it, in path order.
func writeBuild(p *vc.Project, files map[string]string) ([]string, error) {
	var written []string
	for _, path := range slices.Sorted(maps.Keys(files)) {
		paths, err := writeOne(p, path, files[path])
		written = append(written, paths...)
		if err != nil {
			return written, err
		}
	}
	return written, nil
}

// writeOne writes one exported file and its map, and gives the paths it wrote.
func writeOne(p *vc.Project, path, text string) ([]string, error) {
	target, err := buildPath(p.Root(), path)
	if err != nil {
		return nil, err
	}
	if err = writeFile(target, text); err != nil {
		return nil, err
	}
	mapped, ok, err := p.SourceMap(path, text)
	if err != nil || !ok {
		return []string{path}, err
	}
	if err = writeFile(target+".map.json", mapped); err != nil {
		return []string{path}, err
	}
	return []string{path, path + ".map.json"}, nil
}

// buildPath is where an exported path goes, refused unless it lies under the Go build folder.
func buildPath(root, path string) (string, error) {
	words := strings.Split(path, "/")
	if !strings.HasPrefix(path, buildstatus.Root) || slices.Contains(words, "..") || slices.Contains(words, "") ||
		strings.Contains(path, `\`) {
		return "", fmt.Errorf("vc exported %s, which is not under %s", path, buildstatus.Root)
	}
	return filepath.Join(root, filepath.FromSlash(path)), nil
}

// writeFile replaces path whole: the text goes to a temp file beside it, which is renamed over
// it, so another package's build, compiling the project meanwhile, never reads half a file. The
// temp name starts with a dot and has no YAML suffix, so no compile reads it either.
func writeFile(path, text string) error {
	if err := os.MkdirAll(filepath.Dir(path), 0o750); err != nil {
		return err
	}
	tmp, err := os.CreateTemp(filepath.Dir(path), "."+filepath.Base(path)+".tmp-*")
	if err != nil {
		return err
	}
	defer func() { _ = os.Remove(tmp.Name()) }()
	if _, err = tmp.WriteString(text); err != nil {
		_ = tmp.Close()
		return err
	}
	if err = tmp.Close(); err != nil {
		return err
	}
	return os.Rename(tmp.Name(), path)
}

// skipped is the line for a test or file the build left out (D1075, D1105).
func skipped(root string, left vc.RunnerOnly) string {
	what := left.Test
	if what == "" {
		what = left.Path + " (the whole file)"
	}
	sites := make([]string, len(left.Callbacks))
	for i, entry := range left.Callbacks {
		sites[i] = vc.FormatSite(entry.Site, root)
	}
	return fmt.Sprintf("skipped %s: it runs only in the test runner (inline function at %s)", what, strings.Join(sites, ", "))
}
