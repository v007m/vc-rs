package vc

import (
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
)

// buildRoot is where Go code tests go as YAML, mirroring their source paths (D1891).
const buildRoot = ".vibranium/build/go/"

var (
	windowsRoot = regexp.MustCompile(`^(?:[A-Za-z]:|//)`)
	buildPrefix = regexp.MustCompile(`^\.vibranium/build/(?:ts|py|go)/`)
	kindFolder  = regexp.MustCompile(`^(?:services|load)/`)
)

// projectPath is path as one slash-separated path relative to the project root; an error when it
// lies outside. Backslashes read as `/`, and `.` and `..` are resolved against the root, so every
// spelling of a file gives the same overlay key.
func projectPath(root, path string) (string, error) {
	slashed := strings.ReplaceAll(path, `\`, "/")
	rel := ".."
	if os.PathSeparator != '/' || !windowsRoot.MatchString(slashed) {
		full := filepath.FromSlash(slashed)
		if !filepath.IsAbs(full) {
			full = filepath.Join(root, full)
		}
		if found, err := filepath.Rel(root, filepath.Clean(full)); err == nil {
			rel = filepath.ToSlash(found)
		}
	}
	if rel == "" || rel == "." || rel == ".." || strings.HasPrefix(rel, "../") || windowsRoot.MatchString(rel) {
		return "", fmt.Errorf("%s is not inside the project at %s: give Add a source path under the project root", path, root)
	}
	return rel, nil
}

// overlayPath is the overlay path of a Go file's definition file:
// `services/users/signup_test.go` is `.vibranium/build/go/services/users/signup.test.yaml`.
// A `_test` suffix is dropped with the `.go`, and a `.vc` before either, so the file ID is the
// one a YAML file there has.
func overlayPath(source string, kind FileKind) (string, error) {
	stem, isGo := strings.CutSuffix(source, ".go")
	if !isGo {
		return "", fmt.Errorf("%s is not a Go file (.go): give Add the path of the Go file that builds the file", source)
	}
	folder, name := "", stem
	if at := strings.LastIndex(stem, "/"); at >= 0 {
		folder, name = stem[:at+1], stem[at+1:]
	}
	if short := strings.TrimSuffix(strings.TrimSuffix(name, "_test"), ".vc"); short != "" {
		name = short
	}
	return buildRoot + folder + name + "." + string(kind) + ".yaml", nil
}

// fileID is a definition file's ID from its project path: the build prefix, `services/` or
// `load/` and the suffix dropped (D139).
func fileID(path string, kind FileKind) string {
	rest := kindFolder.ReplaceAllString(buildPrefix.ReplaceAllString(path, ""), "")
	for _, suffix := range []string{".yaml", ".json"} {
		rest = strings.TrimSuffix(rest, "."+string(kind)+suffix)
	}
	words := strings.Split(rest, "/")
	if kind == APIKind && len(words) > 1 && words[len(words)-1] == words[len(words)-2] {
		words = words[:len(words)-1]
	}
	return strings.Join(words, ".")
}
