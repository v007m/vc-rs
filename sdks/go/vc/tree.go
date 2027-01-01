package vc

import (
	"fmt"
	"math"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"unicode/utf8"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

// SiteMap holds the call site of each node of a built file, by its path.
type SiteMap struct {
	sites map[string]CallSite
}

func newSiteMap() *SiteMap {
	return &SiteMap{sites: map[string]CallSite{}}
}

func siteKey(path []any) string {
	var b strings.Builder
	for _, segment := range path {
		if index, ok := segment.(int); ok {
			b.WriteString("#" + strconv.Itoa(index))
		} else {
			b.WriteString("." + strconv.Quote(fmt.Sprint(segment)))
		}
	}
	return b.String()
}

func (m *SiteMap) set(path []any, site CallSite) {
	m.sites[siteKey(path)] = site
}

// Nearest is the call site of the node at path, or of its closest ancestor that has one. A
// path's segments are keys (string) and list indexes (int).
func (m *SiteMap) Nearest(path ...any) (CallSite, bool) {
	for end := len(path); end >= 0; end-- {
		if site, ok := m.sites[siteKey(path[:end])]; ok {
			return site, true
		}
	}
	return CallSite{}, false
}

// within is the sites keep keeps: those in one Go file, the only ones a .map.json can name.
func (m *SiteMap) within(keep func(CallSite) bool) *SiteMap {
	kept := newSiteMap()
	for key, site := range m.sites {
		if keep(site) {
			kept.sites[key] = site
		}
	}
	return kept
}

// Len is how many nodes have a call site.
func (m *SiteMap) Len() int {
	return len(m.sites)
}

// buildCtx is where in the tree a value is being built.
type buildCtx struct {
	path  []any
	sites *SiteMap
	namer callbackNamer
}

func (c buildCtx) at(segments ...any) buildCtx {
	return buildCtx{path: append(slices.Clip(c.path), segments...), sites: c.sites, namer: c.namer}
}

func (c buildCtx) record(site CallSite) {
	if site.known() {
		c.sites.set(c.path, site)
	}
}

// fail is err placed at this point of the tree, at the nearest call site when it has none.
func (c buildCtx) fail(err *BuildError) *BuildError {
	placed := *err
	placed.Path = pathText(c.path)
	if !placed.Site.known() {
		placed.Site, _ = c.sites.Nearest(c.path...)
	}
	return &placed
}

func (c buildCtx) failf(format string, args ...any) *BuildError {
	return c.fail(&BuildError{Message: fmt.Sprintf(format, args...)})
}

// buildable is a value that builds itself into plain data.
type buildable interface {
	vcBuild(ctx buildCtx) (any, error)
}

// unset is a value left out of the file, unlike nil, which is null.
type unset struct{}

// invalid is a misuse carried in the tree until the file is built.
type invalid struct{ err *BuildError }

func (v invalid) vcBuild(ctx buildCtx) (any, error) {
	return nil, ctx.fail(v.err)
}

// buildValue builds a value into plain data (D1889), recording call sites on the way.
func buildValue(value any, ctx buildCtx) (any, error) {
	switch v := value.(type) {
	case nil, unset:
		return nil, nil
	case bool:
		return v, nil
	case string:
		if !utf8.ValidString(v) {
			return nil, ctx.failf("%q is not valid UTF-8", v)
		}
		return v, nil
	case buildable:
		return v.vcBuild(ctx)
	case Map:
		return buildPairs(sortedPairs(v), ctx)
	case []any:
		return buildList(v, ctx)
	}
	return buildReflected(value, ctx)
}

func buildList(items []any, ctx buildCtx) (any, error) {
	out := make([]any, 0, len(items))
	for _, item := range items {
		if _, skip := item.(unset); skip {
			continue
		}
		built, err := buildValue(item, ctx.at(len(out)))
		if err != nil {
			return nil, err
		}
		out = append(out, built)
	}
	return out, nil
}

func buildPairs(pairs []objPair, ctx buildCtx) (any, error) {
	out := make(yamlout.Map, 0, len(pairs))
	for _, pair := range pairs {
		if _, skip := pair.value.(unset); skip {
			continue
		}
		built, err := buildValue(pair.value, ctx.at(pair.key))
		if err != nil {
			return nil, err
		}
		out = append(out, yamlout.Pair{Key: pair.key, Value: built})
	}
	return out, nil
}

// basicType is the unnamed type of a string or bool kind.
func basicType(kind reflect.Kind) reflect.Type {
	if kind == reflect.Bool {
		return reflect.TypeFor[bool]()
	}
	return reflect.TypeFor[string]()
}

// buildReflected builds named strings and bools, numbers, slices and string-keyed maps of any element type.
func buildReflected(value any, ctx buildCtx) (any, error) {
	r := reflect.ValueOf(value)
	switch r.Kind() {
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		return r.Int(), nil
	case reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64, reflect.Uintptr:
		return unsigned(r.Uint()), nil
	case reflect.Float32:
		return finite(yamlout.Widen(float32(r.Float())), ctx)
	case reflect.Float64:
		return finite(r.Float(), ctx)
	case reflect.String, reflect.Bool:
		return buildValue(r.Convert(basicType(r.Kind())).Interface(), ctx)
	case reflect.Slice, reflect.Array:
		return buildList(elements(r), ctx)
	case reflect.Map:
		if pairs, ok := reflectedPairs(r); ok {
			return buildPairs(pairs, ctx)
		}
		return nil, ctx.failf("a map's keys must be text, not %s", r.Type().Key())
	default:
		return nil, ctx.failf("%T has no YAML form", value)
	}
}

func unsigned(n uint64) any {
	if n <= math.MaxInt64 {
		return int64(n)
	}
	return n
}

func finite(f float64, ctx buildCtx) (any, error) {
	if math.IsInf(f, 0) || math.IsNaN(f) {
		return nil, ctx.failf("%v has no YAML form", f)
	}
	return f, nil
}

func elements(r reflect.Value) []any {
	items := make([]any, r.Len())
	for i := range items {
		items[i] = r.Index(i).Interface()
	}
	return items
}
