package vc

import (
	"fmt"
	"strconv"
	"strings"
)

// BuildError is a builder given something it cannot write: a value of the wrong kind, an odd
// Obj, a key that is not text or a value with no YAML form. It is recorded at the builder call
// and returned when the file is built (D1889).
type BuildError struct {
	// Site is the builder call the value came from.
	Site CallSite
	// Path is where in the file the value sits, such as `tests.0.vars`; empty at the root.
	Path string
	// Message says what is wrong.
	Message string
}

func (e *BuildError) Error() string {
	where := e.Path
	if where == "" {
		where = "the root"
	}
	return fmt.Sprintf("%s: %s (at %s)", FormatSite(e.Site, ""), e.Message, where)
}

// misuse is a BuildError at the caller's builder call, its path filled in when it is built.
func misuse(format string, args ...any) *BuildError {
	return &BuildError{Site: captureSite(), Message: fmt.Sprintf(format, args...)}
}

// pathText is a node path as text: `tests.0.vars`.
func pathText(path []any) string {
	words := make([]string, len(path))
	for i, segment := range path {
		switch s := segment.(type) {
		case int:
			words[i] = strconv.Itoa(s)
		default:
			words[i] = fmt.Sprint(s)
		}
	}
	return strings.Join(words, ".")
}
