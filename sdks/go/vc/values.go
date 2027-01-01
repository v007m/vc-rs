package vc

import (
	"reflect"
	"slices"
)

// Valueish is anything a builder takes as a value: plain data (nil, bool, numbers, text, slices
// and string-keyed maps), a Map or Object, a Template, a Matcher or another builder.
type Valueish = any

// Map is a mapping written with its keys sorted bytewise (D1888). Use Obj for a written order.
type Map = map[string]any

// Object is a mapping that keeps the order its keys were given in (D1888).
type Object struct {
	pairs []objPair
	err   *BuildError
}

type objPair struct {
	key   string
	value any
}

// Obj is an Object from keys and values in turn: Obj("name", "Ada", "email", v). An odd count
// or a key that is not text is a *BuildError when the file is built. A key given twice keeps its
// first place and its last value.
func Obj(pairs ...any) Object {
	if len(pairs)%2 != 0 {
		return Object{err: misuse("Obj needs a value for every key, got %d arguments", len(pairs))}
	}
	var o Object
	for i := 0; i+1 < len(pairs); i += 2 {
		key, ok := pairs[i].(string)
		if !ok {
			return Object{err: misuse("Obj's key %d must be text, not %T", i/2+1, pairs[i])}
		}
		o.pairs = setPair(o.pairs, key, pairs[i+1])
	}
	return o
}

func (o Object) vcBuild(ctx buildCtx) (any, error) {
	if o.err != nil {
		return nil, ctx.fail(o.err)
	}
	return buildPairs(o.pairs, ctx)
}

func setPair(pairs []objPair, key string, value any) []objPair {
	at := slices.IndexFunc(pairs, func(p objPair) bool { return p.key == key })
	if at < 0 {
		return append(pairs, objPair{key: key, value: value})
	}
	out := slices.Clone(pairs)
	out[at].value = value
	return out
}

func sortedPairs(m Map) []objPair {
	keys := make([]string, 0, len(m))
	for key := range m {
		keys = append(keys, key)
	}
	slices.Sort(keys)
	pairs := make([]objPair, len(keys))
	for i, key := range keys {
		pairs[i] = objPair{key: key, value: m[key]}
	}
	return pairs
}

// reflectedPairs are a string-keyed map's entries, keys sorted; false for another key type.
func reflectedPairs(r reflect.Value) ([]objPair, bool) {
	if r.Type().Key().Kind() != reflect.String {
		return nil, false
	}
	m := make(Map, r.Len())
	for iter := r.MapRange(); iter.Next(); {
		m[iter.Key().String()] = iter.Value().Interface()
	}
	return sortedPairs(m), true
}

// pairsOf are a mapping's entries in the order they are written, and whether value is one.
func pairsOf(value any) ([]objPair, bool) {
	switch v := value.(type) {
	case Object:
		return v.pairs, v.err == nil
	case Map:
		return sortedPairs(v), true
	case nil:
		return nil, false
	}
	if r := reflect.ValueOf(value); r.Kind() == reflect.Map {
		return reflectedPairs(r)
	}
	return nil, false
}

// mergedMaps is later's keys laid over earlier's, in earlier's order then later's new keys.
func mergedMaps(earlier, later any) (any, bool) {
	old, ok := pairsOf(earlier)
	next, ok2 := pairsOf(later)
	if !ok || !ok2 {
		return nil, false
	}
	out := Object{pairs: slices.Clone(old)}
	for _, pair := range next {
		out.pairs = setPair(out.pairs, pair.key, pair.value)
	}
	return out, true
}
