package vc

import (
	"slices"
	"strings"
)

// actionOnly are keys a call action has that a test with `call` does not.
var actionOnly = []string{"id", "cleanup", "cache", "forEach", "parallel", "saves"}

// TestBuilder is one test of a *.test.yaml file.
type TestBuilder struct {
	runnable[TestBuilder]
}

func testOf(n node) TestBuilder {
	return TestBuilder{runnable[TestBuilder]{request[TestBuilder]{base[TestBuilder]{n: n, make: testOf}}}}
}

// Test is a test with its camelCase ID and an optional name:
// Test("getsCreatedUser", "Gets a created user").Call("users#get").
func Test(id string, name ...string) TestBuilder {
	entries := []entry{{key: "id", value: id}}
	if len(name) > 0 {
		entries = append(entries, entry{key: "name", value: name[0]})
	}
	return testOf(newNode(defaultLead, entries...))
}

// Tags adds tags to the file's; later calls add more.
func (t TestBuilder) Tags(tags ...string) TestBuilder { return t.set("tags", listOf(tags), appendIt) }

// Before adds actions run before this test.
func (t TestBuilder) Before(actions ...Action) TestBuilder {
	return t.set("before", actionList(actions), appendIt)
}

// After adds actions run after this test.
func (t TestBuilder) After(actions ...Action) TestBuilder {
	return t.set("after", actionList(actions), appendIt)
}

// Call is the api the test calls: an api ID, "users#get", or a CallAction, whose keys become the
// test's. A CallAction with an action-only key (ID, Cache, ForEach, Parallel, Saves, Cleanup), or
// a value of another kind, is a *BuildError.
func (t TestBuilder) Call(api any) TestBuilder {
	site := captureSite()
	switch a := api.(type) {
	case string:
		return testOf(t.n.withAll(site, entry{key: "call", value: a}))
	case CallAction:
		return t.lift(a, site)
	}
	return testOf(t.n.withAll(site, entry{key: "call", value: invalid{misuse("Call takes an api ID or a CallAction, not %T", api)}}))
}

func (t TestBuilder) lift(a CallAction, site CallSite) TestBuilder {
	var bad []string
	entries := make([]entry, 0, len(a.n.fields))
	for _, f := range a.n.fields {
		if slices.Contains(actionOnly, f.key) {
			bad = append(bad, f.key)
		}
		entries = append(entries, entry{key: f.key, value: f.value})
	}
	if len(bad) > 0 {
		err := misuse("a test's call cannot take %s; use Before or Steps", strings.Join(bad, ", "))
		return testOf(t.n.withAll(site, entry{key: "call", value: invalid{err}}))
	}
	return testOf(t.n.withAll(site, entries...))
}

// Steps adds several actions run in order, instead of Call.
func (t TestBuilder) Steps(actions ...Action) TestBuilder {
	return t.set("steps", actionList(actions), appendIt)
}

// Defaults are what every call step starts from (only with Steps).
type Defaults struct {
	Auth    Valueish
	Headers Valueish
	Query   Valueish
	Expect  []Check
}

// Defaults sets what every call step starts from.
func (t TestBuilder) Defaults(d Defaults) TestBuilder {
	var checks any = unset{}
	if len(d.Expect) > 0 {
		checks = expectation{checks: d.Expect}
	}
	value := Obj("auth", orUnset(d.Auth), "headers", orUnset(d.Headers), "query", orUnset(d.Query), "expect", checks)
	return t.set("defaults", value, replaceIt)
}

// Examples runs one instance per row: Examples(Obj("name", "Ada"), Obj("name", "Grace")).
func (t TestBuilder) Examples(rows ...Valueish) TestBuilder {
	return t.set("examples", rows, replaceIt)
}

// ExamplesFrom runs one instance per row of a FileValue or of a template giving a list.
func (t TestBuilder) ExamplesFrom(source Valueish) TestBuilder {
	return t.set("examples", source, replaceIt)
}

// Skip skips the test, with a reason, until a date (YYYY-MM-DD) when one is given.
func (t TestBuilder) Skip(reason string, until ...string) TestBuilder {
	return t.set("skip", reasonUntil(reason, until), replaceIt)
}

// AllowFailure runs the test, but its failure does not fail the run.
func (t TestBuilder) AllowFailure(reason string, until ...string) TestBuilder {
	return t.set("allowFailure", reasonUntil(reason, until), replaceIt)
}

// DisallowFailure takes back the file's AllowFailure for this test.
func (t TestBuilder) DisallowFailure() TestBuilder { return t.set("allowFailure", false, replaceIt) }

// ReuseOnly runs the test only when another test reuses it.
func (t TestBuilder) ReuseOnly() TestBuilder { return t.set("reuseOnly", true, replaceIt) }

// Matrix merges cells to cross with the rows (D1314): Matrix(Obj("model", []string{"gpt-6", "o3"})).
func (t TestBuilder) Matrix(cells Valueish) TestBuilder { return t.set("matrix", cells, mergeIt) }

// Summary is the test's run-level reducers over its scores and calls (D1300).
func (t TestBuilder) Summary(s Summary) TestBuilder { return t.set("summary", s, replaceIt) }
