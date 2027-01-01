package vc

import (
	"context"
	"strings"
	"testing"
)

func yamlOf(t *testing.T, f File) string {
	t.Helper()
	b, err := f.Build()
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	text, err := b.YAML()
	if err != nil {
		t.Fatalf("yaml: %v", err)
	}
	return text
}

func wantYAML(t *testing.T, f File, want string) {
	t.Helper()
	if got := yamlOf(t, f); got != want {
		t.Errorf("YAML\n got:\n%s\nwant:\n%s", got, want)
	}
}

func TestTheDesignsSignupFileIsWrittenAsItsYAML(t *testing.T) {
	signup := TestFile("Sign-up rules").Tags("users").Tests(
		Test("createsUsersFromRows", "Creates a user for each row").
			Examples(Obj("name", "Ada Lovelace", "email", "ada@example.com"), Obj("name", "Grace Hopper", "email", "grace@example.com")).
			Call("users#create").
			Expect(Body("name").Equals(Example("name")), Body("email").Equals(Example("email"))),
		Test("rejectsDuplicateEmail").
			Before(Call("users#create").Vars(Obj("email", "ada@example.com"))).
			Call("users#create").Vars(Obj("email", "ada@example.com")).
			Expect(Status(409)),
	)
	wantYAML(t, signup, `name: Sign-up rules
tags: [users]

tests:
  - id: createsUsersFromRows
    name: Creates a user for each row
    examples:
      - name: Ada Lovelace
        email: ada@example.com
      - name: Grace Hopper
        email: grace@example.com
    call: users#create
    expect:
      body:
        match:
          name: ${example.name}
          email: ${example.email}

  - id: rejectsDuplicateEmail
    before:
      - call: users#create
        vars:
          email: ada@example.com
    call: users#create
    vars:
      email: ada@example.com
    expect:
      status: 409
`)
}

func TestBuildersAreImmutable(t *testing.T) {
	base := Test("t").Call("a")
	withStatus := base.Expect(Status(200))
	if strings.Contains(yamlOf(t, TestFile("").Tests(base)), "expect") {
		t.Error("the base test gained a check")
	}
	if !strings.Contains(yamlOf(t, TestFile("").Tests(withStatus)), "status: 200") {
		t.Error("the new test lost its check")
	}
}

func TestLifecycleActionsAndTheirKeys(t *testing.T) {
	f := TestFile("").Vars(Map{"a": 1}).Vars(Map{"b": 2}).
		BeforeAll(Call("shop#seed").ID("shop").Save(Obj("shopId", Body("$.id"))).Cache("1h", Call("shop#get"))).
		BeforeEach(Fn(Hook("/hooks/seed.ts#seedProducts")).Saves("products")).
		AfterEach(Command("make clean")).
		AfterAll(Reuse("shared.flows#logsOut"), Call("shop#drop").Cleanup(false).ForEach([]int{1, 2}).Parallel(2))
	wantYAML(t, f, `vars:
  a: 1
  b: 2

beforeAll:
  - id: shop
    call: shop#seed
    save:
      shopId: ${response.body.id}
    cache:
      for: 1h
      verify:
        call: shop#get
beforeEach:
  - script: /hooks/seed.ts#seedProducts
    saves: [products]
afterEach:
  - command: make clean
afterAll:
  - test: shared.flows#logsOut
  - call: shop#drop
    cleanup: false
    forEach: [1, 2]
    parallel: 2
`)
}

func TestRequestAndRunnableKeys(t *testing.T) {
	test := Test("pollsOrder").Call("orders#get").
		AuthWith("demoLogin", Obj("user", "ada")).Headers(Map{"x-a": "1"}).Query(Map{"page": 2}).
		Body(Obj("note", "hi")).Timeout("5s").Retry(Obj("max", 3, "delay", "1s")).Repeat(2).
		Poll(Polling{Until: []Check{Status(200)}, Every: "1s", Timeout: "30s"}).
		Exchange(Send("ping"), Receive("pong"), Receive("a", "b")).
		Skip("flaky upstream", "2027-02-01").Tags("orders").Tags("slow")
	wantYAML(t, TestFile("").Tests(test), `tests:
  - id: pollsOrder
    call: orders#get
    auth:
      use: demoLogin
      vars:
        user: ada
    headers:
      x-a: "1"
    query:
      page: 2
    body:
      note: hi
    timeout: 5s
    retry:
      max: 3
      delay: 1s
    repeat: 2
    poll:
      until:
        status: 200
      every: 1s
      timeout: 30s
    exchange:
      - send: ping
      - receive: pong
      - receive: [a, b]
    skip:
      reason: flaky upstream
      until: 2027-02-01
    tags: [orders, slow]
`)
}

func TestStepsDefaultsAndCommands(t *testing.T) {
	test := Test("migrates").Defaults(Defaults{Auth: "admin", Expect: []Check{Status(200)}}).Steps(
		Command([]string{"printf", "%s", "${var.name}"}, CommandOptions{Dir: "tools"}),
		Command("./serve", CommandOptions{Background: Obj("ready", Obj("port", 8080))}),
	).AllowFailure("known").ReuseOnly()
	wantYAML(t, TestFile("").Tests(test), `tests:
  - id: migrates
    defaults:
      auth: admin
      expect:
        status: 200
    steps:
      - command:
          args: [printf, "%s", "${var.name}"]
          dir: tools
      - command:
          run: ./serve
          background:
            ready:
              port: 8080
    allowFailure: known
    reuseOnly: true
`)
}

func TestACallActionsKeysBecomeTheTests(t *testing.T) {
	test := Test("t").Call(APICall("users#get", Obj("userId", "1")).Expect(Status(200)))
	wantYAML(t, TestFile("").Tests(test), "tests:\n  - id: t\n    call: users#get\n    vars:\n      userId: \"1\"\n    expect:\n      status: 200\n")
	for _, bad := range []any{Call("a").ID("x"), 42} {
		_, err := TestFile("").Tests(Test("t").Call(bad)).Build()
		if err == nil || !strings.Contains(err.Error(), "testfile_test.go") {
			t.Errorf("Call(%T): %v", bad, err)
		}
	}
}

func TestInlineFunctionsKeepOneIDPerBuilderValue(t *testing.T) {
	seed := Fn(func(context.Context, Input) (any, error) { return nil, nil })
	f := TestFile("").BeforeAll(seed, seed, Fn(func(context.Context, Input) (any, error) { return 1, nil }))
	wantYAML(t, f, "beforeAll:\n  - script: callback:cb1\n  - script: callback:cb1\n  - script: callback:cb2\n")
}

func TestSitesPointAtTheBuilderCalls(t *testing.T) {
	b, err := TestFile("Sites").Tests(Test("t").Call("a")).Build()
	if err != nil {
		t.Fatal(err)
	}
	site, ok := b.Sites.Nearest("tests", 0, "call")
	if !ok || !strings.HasSuffix(site.File, "testfile_test.go") || b.Kind != TestKind {
		t.Errorf("site %+v %v, kind %s", site, ok, b.Kind)
	}
}
