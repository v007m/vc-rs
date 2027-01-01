package typed

import (
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/typed/vcgen/hooks"
	"github.com/v007m/vc-rs/sdks/go/internal/typed/vcgen/users"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// usersYAML is the file the generated functions write.
const usersYAML = `name: Users

tests:
  - id: createsUser
    before:
      - script: /hooks/seed.ts#seedProducts
    steps:
      - call: users#createUser
        vars:
          email: ${fake.internet.email}
        save:
          userId: ${response.body.id}
      - call: users#createUser
        vars:
          name: Ada
          email: ada@example.com
      - call: users#getUser
        vars:
          userId: ${var.userId}
      - call: users#listUsers
        vars:
          limit: 10
      - call: users#list
        vars:
          from: abc
`

func TestTheGeneratedFunctionsWriteTheCallsTheirAPIIDsName(t *testing.T) {
	file := vc.TestFile("Users").Tests(
		vc.Test("createsUser").Before(vc.Fn(hooks.SeedProducts)).Steps(
			users.CreateUser(vc.Fake.Email()).Save(vc.Obj("userId", vc.Body("$.id"))),
			users.CreateUser("ada@example.com", users.CreateUserVars{Name: "Ada"}),
			users.GetUser(vc.V("userId")),
			users.ListUsers(10),
			users.List("abc"),
		),
	)
	built, err := file.Build()
	if err != nil {
		t.Fatal(err)
	}
	text, err := built.YAML()
	if err != nil {
		t.Fatal(err)
	}
	if text != usersYAML {
		t.Errorf("YAML\n got:\n%s\nwant:\n%s", text, usersYAML)
	}
}

func TestAStepIsSitedInTheCallerNotTheGeneratedFile(t *testing.T) {
	built, err := vc.TestFile("Users").Tests(vc.Test("getsUser").Steps(users.GetUser("u1"))).Build()
	if err != nil {
		t.Fatal(err)
	}
	site, ok := built.Sites.Nearest("tests", 0, "steps", 0)
	if !ok || filepath.Base(site.File) != "typed_test.go" {
		t.Errorf("site %+v, want typed_test.go", site)
	}
}

func TestTwoVarsStructsAreABuildError(t *testing.T) {
	two := users.CreateUser("a@b.c", users.CreateUserVars{}, users.CreateUserVars{Name: "Ada"})
	_, err := vc.TestFile("Users").Tests(vc.Test("createsUser").Steps(two)).Build()
	var be *vc.BuildError
	if !errors.As(err, &be) || !strings.Contains(be.Message, "at most one optional-vars struct") {
		t.Errorf("got %v, want a *BuildError", err)
	}
}

// TestVcWritesTheSamePackagesAgain runs a real `vc sdk generate --lang go` over this project
// and compares; it needs VIBRANIUM_BIN.
func TestVcWritesTheSamePackagesAgain(t *testing.T) {
	bin := os.Getenv("VIBRANIUM_BIN")
	if bin == "" {
		t.Skip("needs a real vc in VIBRANIUM_BIN")
	}
	out := t.TempDir()
	cmd := exec.CommandContext(t.Context(), bin, "--project", ".", "sdk", "generate", "--lang", "go", "--out", out) //nolint:gosec // the vc under test
	if said, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("vc sdk generate: %v\n%s", err, said)
	}
	for _, rel := range []string{"vcgen/users/users.go", "vcgen/hooks/hooks.go"} {
		want, err := os.ReadFile(rel) //nolint:gosec // a fixed fixture path
		if err != nil {
			t.Fatal(err)
		}
		got, err := os.ReadFile(filepath.Join(out, rel)) //nolint:gosec // the test's own temp folder
		if err != nil || string(got) != string(want) {
			t.Errorf("%s differs from what vc writes now (%v); run vc sdk generate --lang go --out . in internal/typed", rel, err)
		}
	}
}
