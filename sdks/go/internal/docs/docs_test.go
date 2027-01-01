package docs

import (
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"strings"
	"testing"
)

// guide is the Go guide, in the site beside this module in the repository.
const guide = "../../../../site/src/content/docs/guides/go-sdk.mdx"

var (
	fence = regexp.MustCompile("(?s)```(\\w+)([^\\n]*)\\n(.*?)\\n```")
	title = regexp.MustCompile(`title="([^"]+)"`)
)

// block is one fenced code block of the guide.
type block struct{ lang, title, body string }

// example is a block titled with a Go file, the one builder it declares, and the YAML after it.
type example struct {
	block
	name, pkg, yaml string
}

func blocks(t *testing.T) []block {
	t.Helper()
	raw, err := os.ReadFile(guide)
	if os.IsNotExist(err) {
		t.Skip("the site is not beside this module")
	}
	if err != nil {
		t.Fatal(err)
	}
	var found []block
	for _, m := range fence.FindAllStringSubmatch(string(raw), -1) {
		b := block{lang: m[1], body: m[3]}
		if named := title.FindStringSubmatch(m[2]); named != nil {
			b.title = named[1]
		}
		found = append(found, b)
	}
	return found
}

// examples are the Go blocks titled with a file outside vcgen/, each with its YAML.
func examples(t *testing.T, all []block) []example {
	t.Helper()
	var found []example
	for i, b := range all {
		if b.lang != "go" || !strings.HasSuffix(b.title, ".go") || strings.HasPrefix(b.title, "vcgen/") {
			continue
		}
		if i+1 == len(all) || all[i+1].lang != "yaml" {
			continue
		}
		name, pkg := declared(t, b)
		found = append(found, example{block: b, name: name, pkg: pkg, yaml: all[i+1].body + "\n"})
	}
	if len(found) == 0 {
		t.Fatal("the guide has no Go example with YAML after it")
	}
	return found
}

// declared is the one top-level var a block declares and its package.
func declared(t *testing.T, b block) (string, string) {
	t.Helper()
	file, err := parser.ParseFile(token.NewFileSet(), b.title, b.body, 0)
	if err != nil {
		t.Fatalf("%s: %v", b.title, err)
	}
	names := topVars(file)
	if len(names) != 1 {
		t.Fatalf("%s declares %d top-level vars, want the one builder", b.title, len(names))
	}
	return names[0], file.Name.Name
}

// topVars are the names of a file's top-level vars.
func topVars(file *ast.File) []string {
	var names []string
	for _, decl := range file.Decls {
		gen, ok := decl.(*ast.GenDecl)
		if !ok || gen.Tok != token.VAR {
			continue
		}
		for _, spec := range gen.Specs {
			for _, name := range spec.(*ast.ValueSpec).Names {
				names = append(names, name.Name)
			}
		}
	}
	return names
}

func TestEveryOtherGoBlockParses(t *testing.T) {
	for _, b := range blocks(t) {
		if b.lang != "go" || strings.HasSuffix(b.title, ".go") {
			continue
		}
		text := b.body
		if !strings.HasPrefix(text, "package ") {
			text = "package p\n\nfunc _() {\n" + text + "\n}\n"
		}
		if _, err := parser.ParseFile(token.NewFileSet(), "block.go", text, 0); err != nil {
			t.Errorf("%v in:\n%s", err, b.body)
		}
	}
}

func TestEachExampleWritesTheYAMLAfterIt(t *testing.T) {
	all := blocks(t)
	found := examples(t, all)
	dir, out := scratch(t, all, found), t.TempDir()
	cmd := exec.CommandContext(t.Context(), "go", "test", "-count=1", "-run", "^TestDocsEmit", "./...") //nolint:gosec // go itself
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "DOCS_OUT="+out, "GOFLAGS=-mod=mod", "GOPROXY=off", "GOWORK=off", "GOTOOLCHAIN=local")
	if said, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("go test in the scratch module: %v\n%s", err, said)
	}
	for i, e := range found {
		got, err := os.ReadFile(filepath.Join(out, fmt.Sprint(i)+".yaml")) //nolint:gosec // the test's own temp folder
		if err != nil || string(got) != e.yaml {
			t.Errorf("%s writes\n%s\nnot the guide's\n%s(%v)", e.title, got, e.yaml, err)
		}
	}
}

// scratch is a module, example.com/shop, holding every titled Go block at its title and, beside
// each example, a test that writes its builder's YAML to $DOCS_OUT/<n>.yaml.
func scratch(t *testing.T, all []block, found []example) string {
	t.Helper()
	if testing.Short() {
		t.Skip("builds a scratch module")
	}
	_, here, _, _ := runtime.Caller(0)
	dir, sdk := t.TempDir(), filepath.Join(filepath.Dir(here), "..", "..")
	sum, err := os.ReadFile(filepath.Join(sdk, "go.sum")) //nolint:gosec // the SDK's own go.sum
	if err != nil {
		t.Fatal(err)
	}
	files := map[string]string{"go.sum": string(sum), "go.mod": "module example.com/shop\n\ngo 1.26\n\n" +
		"require github.com/v007m/vc-rs/sdks/go v0.0.0\n\nreplace github.com/v007m/vc-rs/sdks/go => " + sdk + "\n"}
	for _, b := range all {
		if b.lang == "go" && strings.HasSuffix(b.title, ".go") {
			files[b.title] = b.body + "\n"
		}
	}
	for i, e := range found {
		files[filepath.Join(filepath.Dir(e.title), fmt.Sprintf("zz_emit_%d_test.go", i))] = emitter(i, e)
	}
	write(t, dir, files)
	return dir
}

// emitter is the test that writes example i's YAML.
func emitter(i int, e example) string {
	return fmt.Sprintf(`package %s

import (
	"os"
	"path/filepath"
	"testing"
)

func TestDocsEmit%d(t *testing.T) {
	built, err := %s.Build()
	if err != nil {
		t.Fatal(err)
	}
	text, err := built.YAML()
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(os.Getenv("DOCS_OUT"), "%d.yaml"), []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
}
`, e.pkg, i, e.name, i)
}

func write(t *testing.T, dir string, files map[string]string) {
	t.Helper()
	for path, text := range files {
		full := filepath.Join(dir, filepath.FromSlash(path))
		if err := os.MkdirAll(filepath.Dir(full), 0o750); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
}
