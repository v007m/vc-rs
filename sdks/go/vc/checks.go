package vc

import "strings"

// Check is one check: a path under `expect`, its value, and the builder call that wrote it.
type Check struct {
	path   []string
	value  any
	site   CallSite
	append bool
	err    *BuildError
}

func newCheck(path []string, value any) Check {
	return Check{path: path, value: value, site: captureSite()}
}

// expectation is a test's or api's checks: a later Expect adds to the earlier ones, and checks
// on one path are written once, the later winning.
type expectation struct {
	checks []Check
}

func (e expectation) mergeWith(next any) any {
	if later, ok := next.(expectation); ok {
		return expectation{checks: append(append([]Check{}, e.checks...), later.checks...)}
	}
	return next
}

// checkNode is one key of the expect tree.
type checkNode struct {
	site     CallSite
	value    any
	items    []any
	appended bool
	children *checkTree
}

// checkTree is an expect block's keys in the order they were first written.
type checkTree struct {
	keys  []string
	nodes map[string]*checkNode
}

func newCheckTree() *checkTree {
	return &checkTree{nodes: map[string]*checkNode{}}
}

func (t *checkTree) put(key string, n *checkNode) {
	if _, ok := t.nodes[key]; !ok {
		t.keys = append(t.keys, key)
	}
	t.nodes[key] = n
}

func (t *checkTree) place(c Check) {
	head, rest := c.path[0], c.path[1:]
	old := t.nodes[head]
	switch {
	case len(rest) > 0:
		if old == nil || old.children == nil {
			old = &checkNode{site: c.site, children: newCheckTree()}
			t.put(head, old)
		}
		old.children.place(Check{path: rest, value: c.value, site: c.site, append: c.append})
	case c.append:
		n := &checkNode{site: c.site, items: []any{c.value}, appended: true}
		if old != nil {
			n.site = old.site
			if old.appended {
				n.items = append(append([]any{}, old.items...), c.value)
			}
		}
		t.put(head, n)
	default:
		t.put(head, &checkNode{site: c.site, value: c.value})
	}
}

func (t *checkTree) vcBuild(ctx buildCtx) (any, error) {
	pairs := make([]objPair, len(t.keys))
	for i, key := range t.keys {
		n := t.nodes[key]
		ctx.at(key).record(n.site)
		value := n.value
		switch {
		case n.children != nil:
			value = n.children
		case n.appended:
			value = n.items
		}
		pairs[i] = objPair{key: key, value: value}
	}
	return buildPairs(pairs, ctx)
}

func (e expectation) vcBuild(ctx buildCtx) (any, error) {
	tree := newCheckTree()
	for _, c := range e.checks {
		if c.err != nil {
			return nil, ctx.fail(c.err)
		}
		if len(c.path) == 0 {
			return nil, ctx.failf("a Check must come from a check function, such as Status or Body")
		}
		tree.place(c)
	}
	return tree.vcBuild(ctx)
}

// Subject is what a check looks at, waiting for a matcher: Header("content-type").Exists().
type Subject struct {
	matchable[Check]
	path []string
}

func subject(path ...string) Subject {
	return Subject{matchable: matchable[Check]{apply: func(m Matcher) Check { return newCheck(path, m) }}, path: path}
}

// Equals checks the subject is value.
func (s Subject) Equals(value Valueish) Check {
	return newCheck(s.path, value)
}

// BodyPath is a path into the response body: a check subject, and, as a value, the template that
// reads it: Body("$.id") is `${response.body.id}`.
type BodyPath struct {
	Subject
	template Template
}

// bodyPath is a JSONPath without its `$.`: `$.items[0]` is `items[0]`, `$` is empty.
func bodyPath(path string) string {
	switch {
	case path == "$" || path == "$.":
		return ""
	case strings.HasPrefix(path, "$."):
		return path[2:]
	case strings.HasPrefix(path, "$["):
		return path[1:]
	}
	return path
}

// Body is a path into the response body: Body("$.id").Type("string") as a check, and
// Body("$.id") as a value is `${response.body.id}`.
func Body(path string) BodyPath {
	inner := bodyPath(path)
	written := path
	if inner == "" {
		written = "$"
	} else if strings.HasPrefix(path, "$.") {
		written = inner
	}
	sep := "."
	if inner == "" || strings.HasPrefix(inner, "[") {
		sep = ""
	}
	return BodyPath{Subject: subject("body", "match", written), template: Template{expr: "response.body" + sep + inner}}
}

// Pipe is the body template with a pipe added.
func (b BodyPath) Pipe(name string, args ...any) Template { return b.template.Pipe(name, args...) }

// String is the body template's text.
func (b BodyPath) String() string { return b.template.String() }

func (b BodyPath) vcBuild(ctx buildCtx) (any, error) { return b.template.vcBuild(ctx) }
