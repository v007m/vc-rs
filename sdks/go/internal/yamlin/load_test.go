package yamlin

import (
	"fmt"
	"math"
	"reflect"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

func TestPlainScalarsFollowTheCoreSchema(t *testing.T) {
	cases := map[string]any{
		"~": nil, "null": nil, "": nil, "true": true, "FALSE": false, "yes": "yes", "on": "on",
		"42": int64(42), "-7": int64(-7), "+3": int64(3), "0o17": int64(15), "0x1F": int64(31),
		"1.5": 1.5, "1e3": 1000.0, ".5": 0.5, "007": int64(7), "1_000": "1_000", "0b11": "0b11",
		"18446744073709551615": uint64(math.MaxUint64), "2001-01-01": "2001-01-01",
		`"42"`: "42", "'true'": "true", "!!str 42": "42", "!!int '7'": int64(7),
	}
	for text, want := range cases {
		got, err := Load("v: " + text + "\n")
		if err != nil {
			t.Errorf("%q: %v", text, err)
			continue
		}
		if v, _ := got.(yamlout.Map).Get("v"); !reflect.DeepEqual(v, want) {
			t.Errorf("%q = %#v, want %#v", text, v, want)
		}
	}
}

func TestInfinitiesAndNaNAreRead(t *testing.T) {
	got, err := Load("[.inf, -.Inf, .NaN]")
	if err != nil {
		t.Fatal(err)
	}
	items := got.([]any)
	if !math.IsInf(items[0].(float64), 1) || !math.IsInf(items[1].(float64), -1) || !math.IsNaN(items[2].(float64)) {
		t.Errorf("got %v", items)
	}
}

func TestMapsKeepTheirOrderAndAliasesAreFollowed(t *testing.T) {
	got, err := Load("b: &x {c: 1}\na: *x\n<<: 2\n")
	if err != nil {
		t.Fatal(err)
	}
	want := yamlout.Map{{Key: "b", Value: yamlout.Map{{Key: "c", Value: int64(1)}}},
		{Key: "a", Value: yamlout.Map{{Key: "c", Value: int64(1)}}}, {Key: "<<", Value: int64(2)}}
	if !reflect.DeepEqual(got, want) {
		t.Errorf("got %#v", got)
	}
}

func TestBadDocumentsAreErrors(t *testing.T) {
	laughs := "a: &a [x, x, x, x, x, x, x, x, x, x]\n"
	for i := 'b'; i <= 'j'; i++ {
		laughs += fmt.Sprintf("%c: &%c [*%c, *%c, *%c, *%c, *%c, *%c, *%c, *%c, *%c, *%c]\n", i, i, i-1, i-1, i-1, i-1, i-1, i-1, i-1, i-1, i-1, i-1)
	}
	cases := map[string]string{
		"a: 1\na: 2\n":            "appears twice",
		"? [a]\n: 1\n":            "must be a scalar",
		"a: 1\n---\nb: 2\n":       "more than one",
		"a: !!binary aGk=\n":      "not supported",
		"a: 99999999999999999999": "out of range",
		"a: [\n":                  "",
		laughs:                    "expands too far",
	}
	for text, want := range cases {
		_, err := Load(text)
		if err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("%.40q: got %v, want %q", text, err, want)
		}
	}
}

func TestAnEmptyTextIsNull(t *testing.T) {
	for _, text := range []string{"", "# only a comment\n"} {
		if got, err := Load(text); got != nil || err != nil {
			t.Errorf("%q: %v %v", text, got, err)
		}
	}
}

const sample = `name: Users
tests:
  - id: getsUser
    call: users#get
    expect:
      status: 200
  - id: other
`

func TestPathAtFindsTheDeepestNodeAtALineAndColumn(t *testing.T) {
	doc, err := Compose(sample)
	if err != nil {
		t.Fatal(err)
	}
	cases := []struct {
		line, column int
		want         string
	}{
		{1, 1, "[name]"}, {1, 9, "[name]"}, {3, 5, "[tests 0 id]"}, {4, 12, "[tests 0 call]"},
		{6, 15, "[tests 0 expect status]"}, {5, 1, "[tests 0 call]"}, {7, 7, "[tests 1 id]"}, {99, 1, "[tests 1 id]"},
	}
	for _, c := range cases {
		if got := fmt.Sprint(doc.PathAt(c.line, c.column)); got != c.want {
			t.Errorf("%d:%d = %s, want %s", c.line, c.column, got, c.want)
		}
	}
	if got := fmt.Sprint(Document{}.PathAt(1, 1)); got != "[]" {
		t.Errorf("an empty document: %s", got)
	}
}

func TestWalkVisitsEveryNodeAndKeyWithItsLine(t *testing.T) {
	doc, err := Compose(sample)
	if err != nil {
		t.Fatal(err)
	}
	var seen []string
	doc.Walk(func(line int, path []any) { seen = append(seen, fmt.Sprint(line, path)) })
	want := "1 [] 1 [name] 1 [name] 2 [tests] 3 [tests] 3 [tests 0] 3 [tests 0 id] 3 [tests 0 id] " +
		"4 [tests 0 call] 4 [tests 0 call] 5 [tests 0 expect] 6 [tests 0 expect] 6 [tests 0 expect status] " +
		"6 [tests 0 expect status] 7 [tests 1] 7 [tests 1 id] 7 [tests 1 id]"
	if got := strings.Join(seen, " "); got != want {
		t.Errorf("got  %s\nwant %s", got, want)
	}
}
