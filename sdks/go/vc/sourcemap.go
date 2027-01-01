package vc

import (
	"bytes"
	"encoding/json"
	"fmt"
	"sort"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlin"
	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

// maxMapBytes is the largest .map.json the engine reads.
const maxMapBytes = 1 << 20

// sourceMap maps a line and column of a written file to the call site of the node there
// (D1061, D1081).
type sourceMap struct {
	doc   yamlin.Document
	sites *SiteMap
}

func newSourceMap(text string, sites *SiteMap) (sourceMap, error) {
	doc, err := yamlin.Compose(text)
	return sourceMap{doc: doc, sites: sites}, err
}

// siteAt is the call site of the deepest node at a 1-based line and column, or its ancestor's.
func (m sourceMap) siteAt(line, column int) (CallSite, bool) {
	return m.sites.Nearest(m.doc.PathAt(line, column)...)
}

// mapLines are the .map.json lines of an exported file, [yamlLine, sourceLine, sourceColumn],
// sorted, a line kept only where the site changes. exported is the text's tree and built the
// builder's, whose sites are known.
func mapLines(text string, exported, built any, sites *SiteMap) ([][3]int, error) {
	doc, err := yamlin.Compose(text)
	if err != nil {
		return nil, err
	}
	at := map[int]CallSite{}
	doc.Walk(func(line int, path []any) {
		if aligned, ok := align(path, exported, built); ok {
			if site, found := sites.Nearest(aligned...); found && site.Line > 0 {
				at[line] = site
			}
		}
	})
	return changes(at), nil
}

// changes are the lines in order, each kept only where its site differs from the one before.
func changes(at map[int]CallSite) [][3]int {
	lines := make([]int, 0, len(at))
	for line := range at {
		lines = append(lines, line)
	}
	sort.Ints(lines)
	var out [][3]int
	for _, line := range lines {
		site := at[line]
		if len(out) == 0 || out[len(out)-1][1] != site.Line || out[len(out)-1][2] != site.Column {
			out = append(out, [3]int{line, site.Line, site.Column})
		}
	}
	return out
}

// align is the built tree's path of an exported node: maps by key, list items by id where they
// have one.
func align(path []any, exported, built any) ([]any, bool) {
	out := make([]any, 0, len(path))
	for _, segment := range path {
		var next any
		var ok bool
		exported, built, next, ok = alignStep(segment, exported, built)
		if !ok {
			return nil, false
		}
		out = append(out, next)
	}
	return out, true
}

func alignStep(segment, exported, built any) (any, any, any, bool) {
	if index, isIndex := segment.(int); isIndex {
		from, okFrom := exported.([]any)
		to, okTo := built.([]any)
		if !okFrom || !okTo || index >= len(from) {
			return nil, nil, nil, false
		}
		at := index
		if want, has := itemID(from[index]); has {
			at = indexOfID(to, want)
		}
		if at < 0 || at >= len(to) {
			return nil, nil, nil, false
		}
		return from[index], to[at], at, true
	}
	key, _ := segment.(string)
	from, okFrom := exported.(yamlout.Map)
	to, okTo := built.(yamlout.Map)
	fromValue, inFrom := from.Get(key)
	toValue, inTo := to.Get(key)
	return fromValue, toValue, key, okFrom && okTo && inFrom && inTo
}

func itemID(item any) (any, bool) {
	if m, ok := item.(yamlout.Map); ok {
		return m.Get("id")
	}
	return nil, false
}

func indexOfID(items []any, want any) int {
	for i, item := range items {
		if id, ok := itemID(item); ok && id == want {
			return i
		}
	}
	return -1
}

// mapJSON is the .map.json text; an error past 1 MiB, which the engine would ignore.
func mapJSON(source string, lines [][3]int) (string, error) {
	if lines == nil {
		lines = [][3]int{}
	}
	var b bytes.Buffer
	enc := json.NewEncoder(&b)
	enc.SetEscapeHTML(false)
	err := enc.Encode(struct {
		Version int      `json:"version"`
		Source  string   `json:"source"`
		Lines   [][3]int `json:"lines"`
	}{1, source, lines})
	if err == nil && b.Len() > maxMapBytes {
		err = fmt.Errorf("the source map of %s is over 1 MiB", source)
	}
	return b.String(), err
}

// lineIndex is the entry the engine uses for a YAML line: the last one at or before it, or -1.
func lineIndex(lines [][3]int, line int) int {
	return sort.Search(len(lines), func(i int) bool { return lines[i][0] > line }) - 1
}
