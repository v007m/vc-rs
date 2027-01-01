package main

import (
	"go/ast"
	"go/parser"
	"go/token"
	"io/fs"
	"path/filepath"
	"strconv"
	"strings"
)

// vcPackage is the builders' import path; only test files that import it are scanned.
const vcPackage = "github.com/v007m/vc-rs/sdks/go/vc"

// freezing are the packages whose calls give a value per call, by import path, and which of
// their functions do (nil: all of them) (D341, D1103).
var freezing = map[string][]string{
	"time":         {"Now"},
	"math/rand":    nil,
	"math/rand/v2": nil,
	"crypto/rand":  nil,
}

// frozenCall is a call whose value the build freezes into the YAML.
type frozenCall struct {
	file string
	line int
	call string
}

// frozen are the calls in the project's test files that build vc files, outside inline
// functions, whose value would be the same on every run (D341). Go has no call hook, so the
// files are scanned; vendor, testdata and dot folders are skipped.
func frozen(root string) []frozenCall {
	var found []frozenCall
	_ = filepath.WalkDir(root, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return nil
		}
		name := d.Name()
		if d.IsDir() && path != root && (strings.HasPrefix(name, ".") || name == "vendor" || name == "testdata" || name == "node_modules") {
			return filepath.SkipDir
		}
		if !d.IsDir() && strings.HasSuffix(name, "_test.go") {
			found = append(found, scan(root, path)...)
		}
		return nil
	})
	return found
}

// scan is the frozen calls of one file.
func scan(root, path string) []frozenCall {
	files := token.NewFileSet()
	file, err := parser.ParseFile(files, path, nil, parser.SkipObjectResolution)
	if err != nil {
		return nil
	}
	names, builds := imported(file)
	if !builds {
		return nil
	}
	var found []frozenCall
	ast.Inspect(file, func(n ast.Node) bool {
		if _, inline := n.(*ast.FuncLit); inline {
			return false
		}
		if call, ok := freezes(n, names); ok {
			found = append(found, frozenCall{file: rel(root, path), line: files.Position(n.Pos()).Line, call: call})
		}
		return true
	})
	return found
}

// imported is the local name of each freezing package a file imports, with its path, and
// whether it imports the builders.
func imported(file *ast.File) (map[string]string, bool) {
	names, builds := map[string]string{}, false
	for _, spec := range file.Imports {
		path, _ := strconv.Unquote(spec.Path.Value)
		builds = builds || path == vcPackage
		_, known := freezing[path]
		if !known && !strings.HasSuffix(path, "/uuid") {
			continue
		}
		name := path[strings.LastIndex(path, "/")+1:]
		if path == "math/rand/v2" {
			name = "rand"
		}
		if spec.Name != nil {
			name = spec.Name.Name
		}
		names[name] = path
	}
	return names, builds
}

// freezes is `pkg.Func` when n calls a function whose value is new on each call.
func freezes(n ast.Node, names map[string]string) (string, bool) {
	call, ok := n.(*ast.CallExpr)
	if !ok {
		return "", false
	}
	sel, ok := call.Fun.(*ast.SelectorExpr)
	if !ok {
		return "", false
	}
	pkg, ok := sel.X.(*ast.Ident)
	if !ok {
		return "", false
	}
	path, ok := names[pkg.Name]
	if !ok {
		return "", false
	}
	funcs, known := freezing[path]
	if !known {
		return path + "." + sel.Sel.Name, strings.HasPrefix(sel.Sel.Name, "New")
	}
	return path + "." + sel.Sel.Name, funcs == nil || sel.Sel.Name == funcs[0]
}
