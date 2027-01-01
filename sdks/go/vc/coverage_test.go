package vc

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

// schemas are the exported JSON Schemas, beside this module in the repository.
const schemas = "../../../schema"

type schemaNode struct {
	Properties map[string]json.RawMessage `json:"properties"`
	OneOf      []schemaNode               `json:"oneOf"`
	AnyOf      []schemaNode               `json:"anyOf"`
	AllOf      []schemaNode               `json:"allOf"`
	Defs       map[string]schemaNode      `json:"$defs"`
}

// keysOf are the keys a schema node allows: its own properties and those of its alternatives.
func keysOf(n schemaNode, into map[string]bool) {
	for key := range n.Properties {
		if key != "$schema" {
			into[key] = true
		}
	}
	for _, alt := range slices.Concat(n.OneOf, n.AnyOf, n.AllOf) {
		keysOf(alt, into)
	}
}

func sortedKeys[V any](m map[string]V) []string {
	keys := make([]string, 0, len(m))
	for key := range m {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	return keys
}

// definitions are, per definition of kind's schema ("$root" for the file), the keys it allows.
func definitions(t *testing.T, kind string) map[string][]string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(schemas, kind+".schema.json")) //nolint:gosec // a fixed fixture path
	if errors.Is(err, os.ErrNotExist) {
		t.Skip("the schemas are not beside this module")
	}
	var root schemaNode
	if err == nil {
		err = json.Unmarshal(raw, &root)
	}
	if err != nil {
		t.Fatal(err)
	}
	out := map[string][]string{}
	for name, n := range map[string]schemaNode{"$root": root} {
		out[name] = keySet(n)
	}
	for name, n := range root.Defs {
		if keys := keySet(n); len(keys) > 0 {
			out[name] = keys
		}
	}
	return out
}

func keySet(n schemaNode) []string {
	keys := map[string]bool{}
	keysOf(n, keys)
	return sortedKeys(keys)
}

var coverageCases = map[string]func() table{"test": testTables, "api": apiTables, "load": loadTables}

func TestEverySchemaKeyHasABuilderAndNoBuilderKeyIsMissingFromTheSchema(t *testing.T) {
	for kind, tables := range coverageCases {
		t.Run(kind, func(t *testing.T) {
			listed := map[string][]string{}
			for name, keys := range tables() {
				listed[name] = sortedKeys(keys)
			}
			compareKeys(t, listed, definitions(t, kind))
		})
	}
}

func compareKeys(t *testing.T, listed, want map[string][]string) {
	t.Helper()
	for _, name := range sortedKeys(want) {
		if !slices.Equal(listed[name], want[name]) {
			t.Errorf("%s: listed %v, schema %v", name, listed[name], want[name])
		}
	}
	for name := range listed {
		if _, ok := want[name]; !ok {
			t.Errorf("%s is listed but the schema has no such definition", name)
		}
	}
}

func TestEverySchemaKeyIsWrittenByItsBuilder(t *testing.T) {
	for kind, tables := range coverageCases {
		for name, keys := range tables() {
			for key, at := range keys {
				if holder := holderAt(t, at); !holderHas(holder, key) {
					t.Errorf("%s %s: %s is not written in %s", kind, name, key, plain(holder))
				}
			}
		}
	}
}

func holderAt(t *testing.T, at probe) any {
	t.Helper()
	tree, _ := built(t, at.value)
	for _, step := range at.path {
		tree = descend(tree, step)
	}
	return tree
}

func descend(tree, step any) any {
	switch v := tree.(type) {
	case yamlout.Map:
		if key, ok := step.(string); ok {
			found, _ := v.Get(key)
			return found
		}
	case []any:
		if i, ok := step.(int); ok && i < len(v) {
			return v[i]
		}
	}
	return nil
}

func holderHas(holder any, key string) bool {
	m, ok := holder.(yamlout.Map)
	if !ok {
		return false
	}
	_, found := m.Get(key)
	return found
}
