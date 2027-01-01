package vc

import (
	"fmt"
	"os"
	"regexp"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlin"
	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

var definitionName = regexp.MustCompile(`\.(test|api)\.ya?ml$`)

// FromYAML is a file builder that starts from a .test.yaml or .api.yaml file as written: a
// TestFileBuilder or an APIFileBuilder. Later calls add to its keys or replace them:
//
//	f, err := vc.FromYAML("services/users/crud.test.yaml")
//	tests, ok := f.(vc.TestFileBuilder)
func FromYAML(path string) (File, error) {
	match := definitionName.FindStringSubmatch(path)
	if match == nil {
		return nil, fmt.Errorf("%s is not a definition file: its name must end in .test.yaml or .api.yaml", path)
	}
	raw, err := os.ReadFile(path) //nolint:gosec // the caller names the file to read
	if err != nil {
		return nil, err
	}
	tree, err := yamlin.Load(string(raw))
	if err != nil {
		return nil, fmt.Errorf("%s: %w", path, err)
	}
	top, ok := tree.(yamlout.Map)
	if !ok {
		return nil, fmt.Errorf("%s does not hold a map of keys", path)
	}
	site := captureSite()
	entries := make([]entry, len(top))
	for i, pair := range top {
		entries[i] = entry{key: pair.Key, value: asValue(pair.Value)}
	}
	n := node{site: site, lead: defaultLead}.withAll(site, entries...)
	if match[1] == "test" {
		return testFileOf(n), nil
	}
	return apiFileOf(n), nil
}

// asValue is a read tree as builder values: its maps as Objects, in their order.
func asValue(tree any) any {
	switch v := tree.(type) {
	case yamlout.Map:
		pairs := make([]objPair, len(v))
		for i, pair := range v {
			pairs[i] = objPair{key: pair.Key, value: asValue(pair.Value)}
		}
		return Object{pairs: pairs}
	case []any:
		items := make([]any, len(v))
		for i, item := range v {
			items[i] = asValue(item)
		}
		return items
	}
	return tree
}
