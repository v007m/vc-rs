package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
)

// entryPrefix names the build entries: test functions vctest.Run builds in (D1901).
const entryPrefix = "TestVibranium"

// listed is one package as `go list -json` gives it.
type listed struct {
	ImportPath   string
	Dir          string
	TestGoFiles  []string
	XTestGoFiles []string
}

// entries are the packages under root that declare a build entry, in `go list` order. A
// project with none, a TypeScript, Python or YAML project in a Go module, has nothing to build.
func entries(ctx context.Context, root string) ([]listed, error) {
	cmd := exec.CommandContext(ctx, "go", "list", "-e", "-json=ImportPath,Dir,TestGoFiles,XTestGoFiles", "./...")
	cmd.Dir = root
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	out, err := cmd.Output()
	if err != nil {
		return nil, fmt.Errorf("go list cannot list the packages: %w\n%s", err, strings.TrimSpace(stderr.String()))
	}
	var found []listed
	for decoder := json.NewDecoder(bytes.NewReader(out)); ; {
		var pkg listed
		if err = decoder.Decode(&pkg); errors.Is(err, io.EOF) {
			return found, nil
		} else if err != nil {
			return nil, fmt.Errorf("go list's answer does not read: %w", err)
		}
		if declares(pkg) {
			found = append(found, pkg)
		}
	}
}

// declares is whether a test file of pkg declares a build entry.
func declares(pkg listed) bool {
	for _, name := range append(pkg.TestGoFiles, pkg.XTestGoFiles...) {
		if declaresIn(filepath.Join(pkg.Dir, name)) {
			return true
		}
	}
	return false
}

// declaresIn is whether one test file declares a build entry. A file that does not parse counts
// when its text names one, so go test reports why it does not build.
func declaresIn(path string) bool {
	file, err := parser.ParseFile(token.NewFileSet(), path, nil, parser.SkipObjectResolution)
	if err != nil {
		text, _ := os.ReadFile(path) //nolint:gosec // a test file go list named
		return bytes.Contains(text, []byte("func "+entryPrefix))
	}
	for _, decl := range file.Decls {
		if fn, ok := decl.(*ast.FuncDecl); ok && fn.Recv == nil && strings.HasPrefix(fn.Name.Name, entryPrefix) {
			return true
		}
	}
	return false
}
