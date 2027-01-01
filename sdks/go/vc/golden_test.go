package vc

import (
	"errors"
	"os"
	"path/filepath"
	"testing"
)

// examples is the site's example project, beside this module in the repository.
const examples = "../../../site/src/examples"

func readExample(t *testing.T, path string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(examples, filepath.FromSlash(path))) //nolint:gosec // a fixed fixture path
	if errors.Is(err, os.ErrNotExist) {
		t.Skip("the site examples are not beside this module")
	}
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

func usersAPI() File {
	return APIFile("Users service").BaseURL(V("usersUrl").String()).APIs(
		API("list", "List users").Path("/users"),
		API("create", "Create a user").Post("/users").
			Vars(Obj("name", Fake.Person.FullName(), "email", Fake.Internet.Email())).
			Body(Obj("name", V("name"), "email", V("email"))).
			Expect(Status(201)).
			Save(Obj("userId", Response("body.id"))).
			Cleanup("delete", Obj("userId", Response("body.id"))),
		API("get", "Get a user").Get("/users/"+V("userId").String()),
		API("delete", "Delete a user").Delete("/users/"+V("userId").String()).Expect(Status(204, 404)),
	)
}

func crudTests() File {
	return TestFile("User accounts").Tags("users", "smoke").
		BeforeAll(Command("vc demo start --port 7421 --detach")).
		AfterAll(Command("vc demo stop --port 7421")).
		Tests(
			Test("listsUsers", "Lists users").Call("users#list").Expect(Status(200)),
			Test("createsUser", "Creates a user with the given email").Call("users#create").
				Vars(Obj("email", "ada@example.com")).
				Expect(Body("email").Equals("ada@example.com"), Body("id").Type("string")),
			Test("getsCreatedUser", "Returns the user that was just created").
				Before(Call("users#create")).Call("users#get").
				Expect(Status(200), Body("id").Equals(V("userId")), Timing("total").Lt("500ms")),
			Test("rejectsMissingEmail", "Rejects a user without an email").Call("users#create").
				Body(Obj("name", "No Email")).Expect(Status(400)),
		)
}

func pollingTests() File {
	return TestFile("Waiting for a user").Tags("users").Tests(
		Test("waitsForNewUser", "Polls until the new user can be read").
			Before(Call("users#create")).Call("users#get").
			Poll(Polling{Until: []Check{Status(200), Body("id").Equals(V("userId"))}, Every: "500ms", Timeout: "10s"}).
			Expect(Status(200)),
	)
}

func echoAPI() File {
	return APIFile("Echo service").BaseURL(V("echoUrl").String()).APIs(
		API("search", "Search, echoed back").Path("/echo").
			Query(Obj("q", V("term"), "limit", V("limit"))).Vars(Obj("limit", 10)).Expect(Status(200)),
		API("whoAmI", "Show the request headers").Path("/echo").Auth("demoLogin"),
	)
}

func searchTests() File {
	return TestFile("Search").Tags("search").Tests(
		Test("echoesSearchTerm", "Sends each term as a query parameter").
			Examples(Obj("term", "shoes", "limit", 5), Obj("term", "red hats", "limit", 20)).
			Call("echo#search").
			Expect(Body("query").Equals(Obj("q", Example("term"), "limit", Example("limit").Pipe("string")))),
	)
}

func authTests() File {
	return TestFile("Auth flow").Tags("auth").Tests(
		Test("sendsBearerToken", "Sends the token the login flow saved").Call("echo#whoAmI").
			Expect(Status(200), CEL("sends the bearer token", "response.body.headers.authorization == 'Bearer token-for-ada'")),
		Test("logsInAsAnotherUser", "Uses the same flow with other vars").Call("echo#whoAmI").
			AuthWith("demoLogin", Obj("username", "grace")).
			Expect(CEL("logs in as grace", "response.body.headers.authorization == 'Bearer token-for-grace'")),
	)
}

func TestTheBuildersWriteTheSiteExamplesByteForByte(t *testing.T) {
	cases := []struct {
		path string
		file File
	}{
		{"services/users/users.api.yaml", usersAPI()},
		{"services/users/crud.test.yaml", crudTests()},
		{"services/users/polling.test.yaml", pollingTests()},
		{"services/echo/echo.api.yaml", echoAPI()},
		{"services/echo/search.test.yaml", searchTests()},
		{"services/echo/auth.test.yaml", authTests()},
	}
	for _, c := range cases {
		t.Run(c.path, func(t *testing.T) {
			want := readExample(t, c.path)
			if got := yamlOf(t, c.file); got != want {
				t.Errorf("got:\n%s\nwant:\n%s", got, want)
			}
		})
	}
}
