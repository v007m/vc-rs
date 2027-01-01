package vc

import (
	"math"
	"strings"
	"testing"
)

func TestPlainDataIsBuiltWithMapsSortedAndObjectsInOrder(t *testing.T) {
	wantPlain(t, Map{"b": 1, "a": []string{"x", "y"}, "c": nil}, `{a: ["x", "y"], b: 1, c: null}`)
	wantPlain(t, Obj("b", 1, "a", 2, "b", 3), `{b: 3, a: 2}`)
	wantPlain(t, map[string]int{"z": 1, "y": 2}, `{y: 2, z: 1}`)
	wantPlain(t, []any{true, int8(-3), uint(7), float32(1.5), "s"}, `[true, -3, 7, 1.5, "s"]`)
	wantPlain(t, [2]Object{Obj("k", 1), Obj()}, `[{k: 1}, {}]`)
}

func TestLargeUnsignedNumbersKeepEveryDigit(t *testing.T) {
	tree, _ := built(t, uint64(math.MaxUint64))
	if tree != uint64(math.MaxUint64) {
		t.Errorf("got %#v", tree)
	}
}

func TestValuesWithNoYAMLFormAreBuildErrorsAtTheirPlace(t *testing.T) {
	cases := []struct {
		value any
		path  string
		says  string
	}{
		{Map{"a": []any{1, math.Inf(1)}}, "a.1", "has no YAML form"},
		{Map{"a": struct{}{}}, "a", "struct {} has no YAML form"},
		{Map{"a": map[int]string{1: "x"}}, "a", "keys must be text"},
		{Obj("a", "b", "c"), "", "a value for every key"},
		{Map{"x": Obj(1, 2)}, "x", "key 1 must be text"},
		{Map{"bad": "\xff"}, "bad", "not valid UTF-8"},
	}
	for _, c := range cases {
		err := buildErr(t, c.value)
		if err.Path != c.path || !strings.Contains(err.Message, c.says) {
			t.Errorf("%v: got %q at %q, want %q at %q", c.value, err.Message, err.Path, c.says, c.path)
		}
	}
}

func TestAnObjMisuseNamesTheCallThatMadeIt(t *testing.T) {
	bad := Obj("odd")
	err := buildErr(t, Map{"k": bad})
	if !strings.HasSuffix(err.Site.File, "tree_test.go") || err.Site.Line == 0 {
		t.Errorf("site %+v, want this file", err.Site)
	}
	if !strings.Contains(err.Error(), "tree_test.go:") || !strings.Contains(err.Error(), "(at k)") {
		t.Errorf("error text %q", err.Error())
	}
}

func TestNodesAreImmutableAndKeepTheLeadKeysFirst(t *testing.T) {
	base := newNode(defaultLead, entry{key: "call", value: "users#get"})
	named := base.with("name", "Gets", replaceIt).with("id", "getsUser", replaceIt)
	wantPlain(t, base, `{call: "users#get"}`)
	wantPlain(t, named, `{id: "getsUser", name: "Gets", call: "users#get"}`)
}

func TestSettersReplaceAppendAndMerge(t *testing.T) {
	n := newNode(defaultLead).
		with("tags", []any{"a"}, appendIt).with("tags", []any{"b"}, appendIt).
		with("vars", Map{"b": 1}, mergeIt).with("vars", Obj("a", 2, "b", 3), mergeIt).
		with("call", "x", replaceIt).with("call", "y", replaceIt)
	wantPlain(t, n, `{tags: ["a", "b"], vars: {b: 3, a: 2}, call: "y"}`)
}

func TestAppendingToAnEarlierNodeDoesNotChangeIt(t *testing.T) {
	base := newNode(defaultLead).with("tags", []any{"a"}, appendIt)
	one := base.with("tags", []any{"b"}, appendIt)
	two := base.with("tags", []any{"c"}, appendIt)
	wantPlain(t, one, `{tags: ["a", "b"]}`)
	wantPlain(t, two, `{tags: ["a", "c"]}`)
}

func TestRawSetsKeysAsWrittenAndRefusesWhatIsNoMapping(t *testing.T) {
	wantPlain(t, newNode(defaultLead).raw(Obj("x-extra", 1, "id", "i")), `{id: "i", x-extra: 1}`)
	err := buildErr(t, newNode(defaultLead).raw("nope"))
	if !strings.Contains(err.Message, "Raw takes a Map or an Object") {
		t.Errorf("got %q", err.Message)
	}
}

func TestEachNodeAndFieldRecordsItsCallSite(t *testing.T) {
	n := newNode(defaultLead).with("call", "a", replaceIt)
	_, sites := built(t, Map{"tests": []any{n}})
	site, ok := sites.Nearest("tests", 0, "call")
	if !ok || !strings.HasSuffix(site.File, "tree_test.go") || site.Line == 0 {
		t.Errorf("site %+v %v", site, ok)
	}
	if _, ok := sites.Nearest("tests", 0, "call", "deeper"); !ok {
		t.Error("a deeper path finds its ancestor's site")
	}
	if sites.Len() != 2 {
		t.Errorf("%d sites, want the node's and its field's", sites.Len())
	}
}

func TestFormatSiteIsRelativeToTheRootInsideIt(t *testing.T) {
	site := CallSite{File: "/p/services/users/signup_test.go", Line: 27}
	if got := FormatSite(site, "/p"); got != "services/users/signup_test.go:27" {
		t.Errorf("got %q", got)
	}
	site.Column = 11
	if got := FormatSite(site, "/elsewhere"); got != "/p/services/users/signup_test.go:27:11" {
		t.Errorf("got %q", got)
	}
	if got := FormatSite(CallSite{}, ""); got != "<unknown>" {
		t.Errorf("got %q", got)
	}
}

type shade string

type flag bool

func TestNamedStringsAndBoolsAreWrittenAsTheirValues(t *testing.T) {
	wantPlain(t, []any{shade("red"), flag(true)}, `["red", true]`)
}
