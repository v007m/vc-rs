package yamlout

import (
	"bytes"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// corpus is the Python SDK's fixture of trees and the YAML the TypeScript emitter writes for
// them (D1113); outside the module, so a test of the module alone skips it.
var corpus = filepath.Join("..", "..", "..", "python", "tests", "fixtures", "emit_corpus.json")

// decode reads one JSON value with its maps in their written order, as a tree Emit takes.
func decode(dec *json.Decoder) (any, error) {
	token, err := dec.Token()
	if err != nil {
		return nil, err
	}
	switch t := token.(type) {
	case json.Delim:
		if t == '{' {
			return decodeMap(dec)
		}
		return decodeList(dec)
	case json.Number:
		if i, err := t.Int64(); err == nil && !strings.ContainsAny(t.String(), ".eE") {
			return i, nil
		}
		return t.Float64()
	}
	return token, nil
}

func decodeMap(dec *json.Decoder) (any, error) {
	m := Map{}
	for dec.More() {
		key, err := dec.Token()
		if err != nil {
			return nil, err
		}
		value, err := decode(dec)
		if err != nil {
			return nil, err
		}
		m = append(m, Pair{Key: key.(string), Value: value})
	}
	_, err := dec.Token()
	return m, err
}

func decodeList(dec *json.Decoder) (any, error) {
	list := []any{}
	for dec.More() {
		value, err := decode(dec)
		if err != nil {
			return nil, err
		}
		list = append(list, value)
	}
	_, err := dec.Token()
	return list, err
}

// lone reports whether the raw JSON text holds a lone surrogate, which a Go string cannot.
func lone(raw []byte) bool {
	var s any
	return json.Unmarshal(raw, &s) == nil && bytes.Contains(mustMarshal(s), []byte("\ufffd")) &&
		!bytes.Contains(raw, []byte("\ufffd")) && !bytes.Contains(raw, []byte(`\ufffd`))
}

func mustMarshal(v any) []byte {
	out, _ := json.Marshal(v)
	return out
}

type corpusCase struct {
	Tree json.RawMessage `json:"tree"`
	YAML string          `json:"yaml"`
}

func TestEveryCorpusTreeIsWrittenAsTheTypeScriptEmitterWritesIt(t *testing.T) {
	raw, err := os.ReadFile(corpus) //nolint:gosec // a fixed fixture path
	if errors.Is(err, os.ErrNotExist) {
		t.Skip("the emit corpus is not beside this module")
	}
	var cases []corpusCase
	if err := json.Unmarshal(raw, &cases); err != nil {
		t.Fatal(err)
	}
	checked := 0
	for i, c := range cases {
		if !lone(c.Tree) {
			checkCase(t, i, c)
			checked++
		}
	}
	if checked < 1000 {
		t.Errorf("checked %d cases, want over 1000", checked)
	}
}

func checkCase(t *testing.T, i int, c corpusCase) {
	t.Helper()
	dec := json.NewDecoder(bytes.NewReader(c.Tree))
	dec.UseNumber()
	tree, err := decode(dec)
	if err != nil {
		t.Fatalf("case %d: %v", i, err)
	}
	got, err := Emit(tree)
	if err != nil || got != c.YAML {
		t.Errorf("case %d %s:\n got %q %v\nwant %q", i, c.Tree, got, err, c.YAML)
	}
}

func TestTheHouseStyleSpacesSectionsAndLifecycleBlocks(t *testing.T) {
	tree := Map{
		{Key: "name", Value: "Users"},
		{Key: "beforeAll", Value: []any{Map{{Key: "call", Value: "users#seed"}}}},
		{Key: "afterAll", Value: []any{Map{{Key: "call", Value: "users#clean"}}}},
		{Key: "tests", Value: []any{
			Map{{Key: "id", Value: "a"}, {Key: "tags", Value: []any{"x", "y"}}},
			Map{{Key: "id", Value: "b"}, {Key: "vars", Value: Map{}}},
		}},
	}
	want := "name: Users\n\nbeforeAll:\n  - call: users#seed\nafterAll:\n  - call: users#clean\n\n" +
		"tests:\n  - id: a\n    tags: [x, y]\n\n  - id: b\n    vars: {}\n"
	if got, err := Emit(tree); err != nil || got != want {
		t.Errorf("got %q %v\nwant %q", got, err, want)
	}
}

func TestNumbersAndTextAreWrittenAsTheYAMLLibraryWritesThem(t *testing.T) {
	tree := Map{{Key: "a", Value: 0.0}, {Key: "b", Value: 1e21}, {Key: "c", Value: 1.5}, {Key: "d", Value: 2.0},
		{Key: "e", Value: "true"}, {Key: "f", Value: "line one\nline two\n"}, {Key: "g", Value: "a: b"}}
	want := "a: 0\nb: 1e+21\nc: 1.5\nd: 2\ne: \"true\"\nf: |\n  line one\n  line two\ng: \"a: b\"\n"
	if got, err := Emit(tree); err != nil || got != want {
		t.Errorf("got %q %v\nwant %q", got, err, want)
	}
}

func TestWhatHasNoYAMLFormIsAnError(t *testing.T) {
	long := strings.Repeat("k", maxKey+1)
	for _, tree := range []any{Map{{Key: long, Value: 1}}, Map{{Key: "a", Value: struct{}{}}}} {
		if _, err := Emit(tree); err == nil {
			t.Errorf("Emit(%.60v) gave no error", tree)
		}
	}
}
