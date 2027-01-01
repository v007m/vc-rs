package vc

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlin"
)

func writeFile(t *testing.T, name, text string) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), name)
	if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
	return path
}

func TestFromYAMLStartsFromTheFileAsWritten(t *testing.T) {
	path := writeFile(t, "crud.test.yaml", "name: Crud\ntags: [a]\ntests:\n  - id: t\n    call: x\n")
	f, err := FromYAML(path)
	if err != nil {
		t.Fatal(err)
	}
	tests, ok := f.(TestFileBuilder)
	if !ok {
		t.Fatalf("got %T", f)
	}
	wantYAML(t, tests.Tags("b").Tests(Test("u").Call("y")),
		"name: Crud\ntags: [a, b]\n\ntests:\n  - id: t\n    call: x\n\n  - id: u\n    call: y\n")
	api, err := FromYAML(writeFile(t, "users.api.yml", "baseUrl: http://x\n"))
	if _, isAPI := api.(APIFileBuilder); err != nil || !isAPI || api.Kind() != APIKind {
		t.Errorf("got %T %v", api, err)
	}
}

func TestFromYAMLRejectsWhatIsNotADefinitionFile(t *testing.T) {
	cases := map[string]string{
		writeFile(t, "crud.yaml", "a: 1\n"):           "not a definition file",
		writeFile(t, "list.test.yaml", "- 1\n"):       "does not hold a map",
		writeFile(t, "dup.test.yaml", "a: 1\na: 2\n"): "appears twice",
		filepath.Join(t.TempDir(), "gone.test.yaml"):  "no such file",
	}
	for path, want := range cases {
		if _, err := FromYAML(path); err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("%s: got %v, want %q", filepath.Base(path), err, want)
		}
	}
}

func TestTheSignupBuilderWritesTheSiteExampleAsTheSameTree(t *testing.T) {
	want := readExample(t, "services/users/signup.test.yaml")
	signup := TestFile("Sign-up rules").Tags("users").Tests(
		Test("createsUsersFromRows", "Creates a user for each row").
			Examples(Obj("name", "Ada Lovelace", "email", "ada@example.com"), Obj("name", "Grace Hopper", "email", "grace@example.com"),
				Obj("name", "Alan Turing", "email", "alan@example.com")).
			Call("users#create").
			Expect(Body("name").Equals(Example("name")), Body("email").Equals(Example("email"))),
		Test("rejectsBadBodies", "Rejects bodies without a valid email").
			Examples(Obj("body", Obj("name", "No Email")), Obj("body", Obj("name", "Number Email", "email", 42))).
			Call("users#create").Body(Example("body")).
			Expect(Status(400), Body("error").Contains("email")),
	)
	text := yamlOf(t, signup)
	got, errGot := yamlin.Load(text)
	wanted, errWant := yamlin.Load(want)
	if errGot != nil || errWant != nil || plain(got) != plain(wanted) {
		t.Errorf("got %s %v\nwant %s %v", plain(got), errGot, plain(wanted), errWant)
	}
	if !strings.Contains(text, "\n\n  - id: rejectsBadBodies\n") {
		t.Errorf("no blank line before the second test:\n%s", text)
	}
}

func TestSourceMapsLeadFromYAMLBackToTheBuilderCalls(t *testing.T) {
	b, err := TestFile("Map").Tests(Test("t").Call("a"), Test("u").Call("b").Expect(Status(200))).Build()
	if err != nil {
		t.Fatal(err)
	}
	text, _ := b.YAML()
	statusLine := strings.Index(text, "      status: 200")
	line := strings.Count(text[:statusLine], "\n") + 1
	m, err := newSourceMap(text, b.Sites)
	if err != nil {
		t.Fatal(err)
	}
	site, ok := m.siteAt(line, 15)
	if !ok || !strings.HasSuffix(site.File, "fromyaml_test.go") {
		t.Fatalf("site %+v %v", site, ok)
	}
	lines, err := mapLines(text, b.Tree, b.Tree, b.Sites)
	if err != nil || len(lines) == 0 {
		t.Fatalf("lines %v %v", lines, err)
	}
	if got := lines[lineIndex(lines, line)]; got[1] != site.Line || got[0] > line {
		t.Errorf("entry %v for line %d, site %+v", got, line, site)
	}
	text2, err := mapJSON("services/map_test.go", lines)
	var decoded struct {
		Version int `json:"version"`
	}
	if err != nil || json.Unmarshal([]byte(text2), &decoded) != nil || decoded.Version != 1 || !strings.HasSuffix(text2, "]]}\n") {
		t.Errorf("map json %q %v", text2, err)
	}
}

func TestAlignFollowsListItemsByTheirID(t *testing.T) {
	exported, _ := yamlin.Load("tests:\n  - id: u\n  - id: t\n  - x: 1\n")
	built, _ := yamlin.Load("tests:\n  - id: t\n  - id: u\n")
	if path, ok := align([]any{"tests", 0, "id"}, exported, built); !ok || plain(path) != `["tests", 1, "id"]` {
		t.Errorf("got %v %v", path, ok)
	}
	for _, path := range [][]any{{"tests", 2}, {"tests", 9}, {"other"}, {"tests", "id"}} {
		if _, ok := align(path, exported, built); ok {
			t.Errorf("%v aligned", path)
		}
	}
	if lineIndex([][3]int{{3, 1, 0}}, 1) != -1 || mustJSON(t) != "{\"version\":1,\"source\":\"a<b>\",\"lines\":[]}\n" {
		t.Error("lineIndex before the first entry, or an empty map")
	}
}

func mustJSON(t *testing.T) string {
	t.Helper()
	text, err := mapJSON("a<b>", nil)
	if err != nil {
		t.Fatal(err)
	}
	return text
}
