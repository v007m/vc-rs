package vc

import (
	"context"
	"strings"
	"testing"
)

func expect(checks ...Check) expectation { return expectation{checks: checks} }

func TestMatchersWriteTheirOperators(t *testing.T) {
	wantPlain(t, Is.Gt(1).And(Is.Lt(5)), `{$gt: 1, $lt: 5}`)
	wantPlain(t, Is.Gt(1).And(Is.Gt(2)), `{$gt: 2}`)
	wantPlain(t, Is.Between(1, 9), `{$between: [1, 9]}`)
	wantPlain(t, Is.In("a", "b"), `{$in: ["a", "b"]}`)
	wantPlain(t, Is.Every(Is.Type("string")), `{$every: {$type: "string"}}`)
	wantPlain(t, Is.AnyOf(Is.Empty(), Is.Length(Is.Gte(3))), `{$anyOf: [{$empty: true}, {$length: {$gte: 3}}]}`)
	wantPlain(t, Is.Absent(), `{$exists: false}`)
	wantPlain(t, Is.Not(Is.Regex("^x")), `{$not: {$regex: "^x"}}`)
}

func TestChecksOnOneSubjectMergeAndALaterOneWins(t *testing.T) {
	e := expect(Status(200), Body("id").Exists(), Body("$.name").Equals("Ada"), Status(201))
	wantPlain(t, e, `{status: 201, body: {match: {id: {$exists: true}, name: "Ada"}}}`)
}

func TestALaterExpectAddsToTheEarlierOne(t *testing.T) {
	merged := expect(Status(200)).mergeWith(expect(Header("x-id").Exists()))
	wantPlain(t, merged, `{status: 200, headers: {x-id: {$exists: true}}}`)
	if got := combined(expect(Status(1)), "other", mergeIt); got != "other" {
		t.Errorf("a value that is not checks replaces them: %v", got)
	}
}

func TestSubjectsWriteTheirPaths(t *testing.T) {
	e := expect(
		Status(204, 404), Trailer("grpc-status").Equals("0"), StatusMessage().Equals("OK"),
		ExitCode().Equals(0), Stdout().Contains("done"), Stderr().Equals(""),
		Timing("total").Lt("500ms"), Rate("outputTokens").Gte(20), BodySize().Lt(1024),
		BodyEquals(Map{"ok": true}), Schema("schemas/user.json"), CEL("positive", "body.n > 0"),
		Errors(nil), RPCError(Obj("code", -32001)), Messages([]any{}), AI(Obj("text", Is.Contains("Paris"))),
		Replace(), CheckAt([]string{"size"}, Is.Lt(10)),
	)
	wantPlain(t, e, `{status: [204, 404], trailers: {grpc-status: "0"}, statusMessage: "OK", exitCode: 0, `+
		`stdout: {$contains: "done"}, stderr: "", timing: {total: {$lt: "500ms"}}, `+
		`rate: {outputTokens: {$gte: 20}}, body: {size: {$lt: 1024}, equals: {ok: true}, schema: "schemas/user.json"}, `+
		`cel: {positive: "body.n > 0"}, errors: null, error: {code: -32001}, messages: [], `+
		`ai: {text: {$contains: "Paris"}}, replace: true, size: {$lt: 10}}`)
}

func TestBodyPathsAreTemplatesAsValues(t *testing.T) {
	cases := map[string]string{"$.id": "${response.body.id}", "$": "${response.body}", "$[0].id": "${response.body[0].id}", "items": "${response.body.items}"}
	for path, want := range cases {
		if got := Body(path).String(); got != want {
			t.Errorf("Body(%q) = %s, want %s", path, got, want)
		}
	}
	wantPlain(t, expect(Body("$").Type("array")), `{body: {match: {$: {$type: "array"}}}}`)
	wantPlain(t, Map{"v": Body("$.n").Pipe("int")}, `{v: "${response.body.n | int}"}`)
}

func TestCustomChecksAddUpAndInlineOnesGetIDs(t *testing.T) {
	fn := func(context.Context, Input) (any, error) { return true, nil }
	e := expect(Custom(Hook("/hooks/checks.ts#isSorted")), Custom(fn))
	sites := newSiteMap()
	tree, err := e.vcBuild(buildCtx{sites: sites, namer: newCallbackRegistry()})
	if err != nil {
		t.Fatal(err)
	}
	if got := plain(tree); got != `{custom: [{script: "/hooks/checks.ts#isSorted"}, {script: "callback:cb1"}]}` {
		t.Errorf("got %s", got)
	}
}

func TestMisusedChecksAreBuildErrors(t *testing.T) {
	var nilFn func(context.Context, Input) (any, error)
	for _, c := range []Check{Status(), CheckAt(nil, 1), Custom(nilFn)} {
		if err := buildErr(t, expect(c)); !strings.HasSuffix(err.Site.File, "checks_test.go") {
			t.Errorf("%+v names %+v", c, err.Site)
		}
	}
	if err := buildErr(t, expect(Check{})); !strings.Contains(err.Message, "check function") {
		t.Errorf("a zero Check: %q", err.Message)
	}
	err := buildErr(t, expect(Custom(func(context.Context, Input) (any, error) { return nil, nil })))
	if !strings.Contains(err.Message, "no place for inline functions") {
		t.Errorf("got %q", err.Message)
	}
}
