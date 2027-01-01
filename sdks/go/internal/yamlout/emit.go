package yamlout

import (
	"fmt"
	"strings"
	"unicode/utf8"
)

const (
	step = "  "
	// maxKey is the longest key written, in characters.
	maxKey = 1024
)

// sections are the top-level lists whose items are parted by blank lines; lifecycle are the
// blocks a blank line goes before.
var (
	sections  = map[string]bool{"tests": true, "apis": true}
	lifecycle = map[string]bool{
		"beforeAll": true, "afterAll": true, "beforeEach": true,
		"afterEach": true, "beforeRun": true, "afterRun": true,
	}
)

// at is where a value is written: its indent, whether inside a flow collection, and which keys or
// items get a blank line before them.
type at struct {
	indent string
	inFlow bool
	items  map[int]bool
}

// Emit is a definition file's YAML text in the house style: the rules of the TypeScript SDK's
// emitYaml (npm `yaml` 2.9.1, lineWidth 0, indentSeq, no flow padding), so lists of scalars sit on
// one line and blank lines come before `tests`, `apis` and the lifecycle blocks and between their
// items (D1057).
func Emit(tree any) (string, error) {
	written, err := write(tree, at{})
	if err != nil {
		return "", err
	}
	return written.s + "\n", nil
}

func isScalar(value any) bool {
	switch value.(type) {
	case []any, Map:
		return false
	}
	return true
}

func isFlow(value any, where at) bool {
	switch v := value.(type) {
	case Map:
		return where.inFlow || len(v) == 0
	case []any:
		if where.inFlow || len(v) == 0 {
			return true
		}
		for _, item := range v {
			if !isScalar(item) {
				return false
			}
		}
		return true
	}
	return where.inFlow
}

func write(value any, where at) (text, error) {
	switch v := value.(type) {
	case Map:
		if len(v) == 0 {
			return text{s: "{}"}, nil
		}
		if where.inFlow {
			return flow(len(v), "{", "}", func(i int, inner at) (text, error) { return pair(v[i].Key, v[i].Value, inner, nil) }, where)
		}
		return blockMap(v, where)
	case []any:
		if isFlow(v, where) {
			return flow(len(v), "[", "]", func(i int, inner at) (text, error) { return write(v[i], inner) }, where)
		}
		return blockSeq(v, where)
	}
	return scalar(value, ctx{indent: where.indent, inFlow: where.inFlow})
}

func scalar(value any, c ctx) (text, error) {
	switch v := value.(type) {
	case nil:
		return text{s: "null"}, nil
	case bool:
		if v {
			return text{s: "true"}, nil
		}
		return text{s: "false"}, nil
	case string:
		return textScalar(v, c), nil
	}
	number, err := Number(value)
	if err != nil {
		return text{}, fmt.Errorf("%T is not a scalar", value)
	}
	return text{s: number}, nil
}

// flow writes n items as a flow collection, on one line unless an item spans several.
func flow(n int, open, close string, item func(int, at) (text, error), where at) (text, error) {
	if n == 0 {
		return text{s: open + close}, nil
	}
	lines, err := flowLines(n, item, at{indent: where.indent + step + step, inFlow: true})
	if err != nil {
		return text{}, err
	}
	if !strings.Contains(strings.Join(lines, ""), "\n") {
		return text{s: open + strings.Join(lines, " ") + close}, nil
	}
	var b strings.Builder
	b.WriteString(open)
	for _, line := range lines {
		if line == "" {
			b.WriteString("\n")
		} else {
			b.WriteString("\n" + step + where.indent + line)
		}
	}
	b.WriteString("\n" + where.indent + close)
	return text{s: b.String()}, nil
}

// flowLines are the items written, each but the last followed by a comma.
func flowLines(n int, item func(int, at) (text, error), inner at) ([]string, error) {
	lines := make([]string, n)
	for i := range lines {
		written, err := item(i, inner)
		if err != nil {
			return nil, err
		}
		lines[i] = written.s
		if i < n-1 {
			lines[i] += ","
		}
	}
	return lines, nil
}

func join(lines []string, indent string) string {
	var b strings.Builder
	b.WriteString(lines[0])
	for _, line := range lines[1:] {
		if line == "" {
			b.WriteString("\n")
		} else {
			b.WriteString("\n" + indent + line)
		}
	}
	return b.String()
}

func blockSeq(items []any, where at) (text, error) {
	itemAt := at{indent: where.indent + step}
	lines := make([]string, 0, len(items))
	keep := false
	for i, item := range items {
		if where.items[i] && !keep {
			lines = append(lines, "")
		}
		written, err := write(item, itemAt)
		if err != nil {
			return text{}, err
		}
		keep = written.keep
		lines = append(lines, "- "+written.s)
	}
	return text{s: join(lines, where.indent), keep: keep}, nil
}

// spacing is, at the top level, the keys a blank line goes before and the sections whose items
// it parts.
func spacing(value Map, where at) (map[string]bool, map[string]*at) {
	spaced, parted := map[string]bool{}, map[string]*at{}
	if where.indent != "" || where.inFlow {
		return spaced, parted
	}
	previous := ""
	for _, p := range value {
		spaced[p.Key] = spacedAfter(previous, p.Key)
		if list, ok := p.Value.([]any); ok && sections[p.Key] {
			parted[p.Key] = &at{indent: step, items: partedItems(list)}
		}
		previous = p.Key
	}
	return spaced, parted
}

// spacedAfter reports whether a blank line goes between the top-level keys previous and key.
func spacedAfter(previous, key string) bool {
	return previous != "" && (sections[key] || (lifecycle[key] && !lifecycle[previous]))
}

// partedItems are the indexes of a section's map items after the first.
func partedItems(list []any) map[int]bool {
	items := map[int]bool{}
	for i, item := range list {
		if _, isMap := item.(Map); isMap && i > 0 {
			items[i] = true
		}
	}
	return items
}

func blockMap(value Map, where at) (text, error) {
	spaced, parted := spacing(value, where)
	lines := make([]string, 0, len(value))
	keep := false
	for _, p := range value {
		if spaced[p.Key] && !keep {
			lines = append(lines, "")
		}
		written, err := pair(p.Key, p.Value, where, parted[p.Key])
		if err != nil {
			return text{}, err
		}
		keep = written.keep
		lines = append(lines, written.s)
	}
	return text{s: join(lines, where.indent), keep: keep}, nil
}

func pair(key string, value any, where at, valueAt *at) (text, error) {
	if utf8.RuneCountInString(key) > maxKey {
		return text{}, fmt.Errorf("a key longer than %d characters cannot be written: %.40s…", maxKey, key)
	}
	inner := where.indent + step
	head := textScalar(key, ctx{indent: inner, implicitKey: true, inFlow: where.inFlow}).s + ":"
	target := at{indent: inner, inFlow: where.inFlow}
	if valueAt != nil {
		target = *valueAt
	}
	written, err := write(value, target)
	if err != nil {
		return text{}, err
	}
	gap := " "
	if isScalar(value) {
		if written.s == "" || strings.HasPrefix(written.s, "\n") {
			gap = ""
		}
	} else if strings.Contains(written.s, "\n") || !isFlow(value, where) {
		gap = "\n" + inner
	}
	return text{s: head + gap + written.s, keep: written.keep}, nil
}
