package vc

import "slices"

// callbackNamer gives each inline function the ID it is written under, `callback:<id>` (D1070).
type callbackNamer interface {
	name(function any, site CallSite) (string, error)
}

// combine is how a setter treats a key that is already set.
type combine int

const (
	// replaceIt writes the new value over the old one.
	replaceIt combine = iota
	// appendIt adds a list's items after the old list's.
	appendIt
	// mergeIt lays a mapping's keys over the old mapping's.
	mergeIt
)

// merger is a value that merges a later value into itself, as checks do.
type merger interface {
	mergeWith(next any) any
}

// field is one key of a node, with the builder call that set it and how its setter combines.
type field struct {
	key   string
	value any
	site  CallSite
	how   combine
}

// entry is one key a setter writes.
type entry struct {
	key   string
	value any
	how   combine
}

// node is an immutable, ordered list of fields: every setter returns a new node.
type node struct {
	fields []field
	site   CallSite
	// lead are the keys written first, in this order, wherever they were set.
	lead []string
}

var defaultLead = []string{"id", "name"}

func newNode(lead []string, fields ...entry) node {
	return newNodeAt(captureSite(), lead, fields...)
}

func newNodeAt(site CallSite, lead []string, fields ...entry) node {
	n := node{site: site, lead: lead}
	return n.withAll(site, fields...)
}

func (n node) with(key string, value any, how combine) node {
	return n.withAll(captureSite(), entry{key: key, value: value, how: how})
}

func (n node) withAll(site CallSite, entries ...entry) node {
	fields := slices.Clone(n.fields)
	for _, e := range entries {
		at := slices.IndexFunc(fields, func(f field) bool { return f.key == e.key })
		if at < 0 {
			fields = append(fields, field{key: e.key, value: e.value, site: site, how: e.how})
			continue
		}
		fields[at] = field{key: e.key, value: combined(fields[at].value, e.value, e.how), site: site, how: e.how}
	}
	return node{fields: fields, site: n.site, lead: n.lead}
}

func combined(old, value any, how combine) any {
	switch how {
	case appendIt:
		if before, ok := old.([]any); ok {
			if after, ok := value.([]any); ok {
				return append(slices.Clip(before), after...)
			}
		}
	case mergeIt:
		if m, ok := old.(merger); ok {
			return m.mergeWith(value)
		}
		if merged, ok := mergedMaps(old, value); ok {
			return merged
		}
	case replaceIt:
	}
	return value
}

// raw sets the keys of a mapping as written, for anything the builders have no method for.
func (n node) raw(keys Valueish) node {
	site := captureSite()
	pairs, ok := pairsOf(keys)
	if !ok {
		return n.withAll(site, entry{key: "raw", value: invalid{misuse("Raw takes a Map or an Object, not %T", keys)}})
	}
	entries := make([]entry, len(pairs))
	for i, pair := range pairs {
		entries[i] = entry{key: pair.key, value: pair.value}
	}
	return n.withAll(site, entries...)
}

// ordered are the fields in the order they are written: the lead keys first.
func (n node) ordered() []field {
	out := make([]field, 0, len(n.fields))
	for _, key := range n.lead {
		if at := slices.IndexFunc(n.fields, func(f field) bool { return f.key == key }); at >= 0 {
			out = append(out, n.fields[at])
		}
	}
	for _, f := range n.fields {
		if !slices.Contains(n.lead, f.key) {
			out = append(out, f)
		}
	}
	return out
}

func (n node) vcBuild(ctx buildCtx) (any, error) {
	ctx.record(n.site)
	pairs := make([]objPair, 0, len(n.fields))
	for _, f := range n.ordered() {
		ctx.at(f.key).record(f.site)
		pairs = append(pairs, objPair{key: f.key, value: f.value})
	}
	return buildPairs(pairs, ctx)
}
