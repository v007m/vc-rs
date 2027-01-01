package vc

import (
	"fmt"
	"strings"
	"testing"
)

func TestReferencesAreTemplates(t *testing.T) {
	cases := map[string]Template{
		"${var.userId}":                     V("userId"),
		"${env.HOME}":                       Env("HOME"),
		"${secret.token}":                   Secret("token"),
		"${example}":                        Example(""),
		"${example.email}":                  Example("email"),
		"${item.id}":                        Item("id"),
		"${iteration.index}":                Iteration("index"),
		"${tool.args.city}":                 ToolValue("args.city"),
		"${step.login.body.token}":          Step("login", "body.token"),
		"${step.login}":                     Step("login", ""),
		"${response.body.id}":               Response("body.id"),
		"${request.headers.x}":              Request("headers.x"),
		"${run.id}":                         RunValue("id"),
		"${generator.orderNo}":              Generator("orderNo"),
		"${dataset.cities}":                 Dataset("cities"),
		"${fake.internet.email}":            Fake.Email(),
		"${fake.person.fullName}":           Fake.Person.FullName(),
		"${fake.number.int(1, 5)}":          Fake.Number.Int(1, 5),
		"${fake.string.uuid}":               Fake.String.UUID(),
		"${fake.lorem.words(3)}":            Fake.Lorem.Words(3),
		"${fake.date.past}":                 Fake.Date.Past(),
		"${fake.helpers.arrayElement('a')}": Fake.Helpers.ArrayElement("a"),
	}
	for want, template := range cases {
		if got := template.String(); got != want {
			t.Errorf("got %s, want %s", got, want)
		}
		wantPlain(t, template, fmt.Sprintf("%q", want))
	}
}

func TestPipesWriteTheirLiteralArguments(t *testing.T) {
	got := V("name").Pipe("upper").Pipe("default", "x", 1.5, true, -2).String()
	if got != "${var.name | upper | default('x', 1.5, true, -2)}" {
		t.Errorf("got %s", got)
	}
	if text := fmt.Sprintf("id-%s", V("id")); text != "id-${var.id}" {
		t.Errorf("a template formats as its text: %s", text)
	}
}

func TestABadPipeArgumentIsABuildError(t *testing.T) {
	for _, arg := range []any{"it's", []int{1}, nil} {
		err := buildErr(t, Map{"v": V("x").Pipe("default", arg)})
		if err.Path != "v" || !strings.HasSuffix(err.Site.File, "template_test.go") {
			t.Errorf("%v: %+v", arg, err)
		}
	}
}

func TestExprAndFileValuesAreSingleKeyMaps(t *testing.T) {
	wantPlain(t, Expr("size(body) > 0"), `{$cel: "size(body) > 0"}`)
	wantPlain(t, FileValue("data/rows.json"), `{$file: "data/rows.json"}`)
}
