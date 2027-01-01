package vc

import (
	"context"
	"strings"
	"testing"
)

func TestTheUsersAPIFileIsWrittenAsItsYAML(t *testing.T) {
	users := APIFile("Users").BaseURL("${var.baseUrl}").Headers(Map{"accept": "application/json"}).APIs(
		API("create", "Create a user").Post("/users").Body(Obj("name", V("name"), "email", V("email"))).
			Expect(Status(201)).Save(Obj("userId", Body("$.id"))).Cleanup("delete", Obj("userId", Body("$.id"))),
		API("get").Method("POST").Get("/users/${var.userId}").Effect("read"),
		API("delete").Delete("/users/${var.userId}").SaveOn([]int{200, 204}),
	)
	wantYAML(t, users, `name: Users
baseUrl: ${var.baseUrl}
headers:
  accept: application/json

apis:
  - id: create
    name: Create a user
    method: POST
    path: /users
    body:
      name: ${var.name}
      email: ${var.email}
    expect:
      status: 201
    save:
      userId: ${response.body.id}
    cleanup:
      call: delete
      vars:
        userId: ${response.body.id}

  - id: get
    path: /users/${var.userId}
    effect: read

  - id: delete
    method: DELETE
    path: /users/${var.userId}
    saveOn: [200, 204]
`)
}

func TestProtocolKeysOfApisAndFiles(t *testing.T) {
	f := APIFile("").Type(GRPC).GRPC(GRPCService{Service: "shop.Orders", Reflection: true}).
		OpenAPI("openapi.yaml", OpenAPISource{Include: []string{"/users"}}).
		GraphQL(GraphQLEndpoint{Path: "/graphql"}).JSONRPC("").SSE(false).
		AI(AIBlock{Format: PluginFormat("gemini-array"), Price: "gpt"}).Tools(Map{"t": "ok"}).
		BeforeRequest(Func(Hook("/hooks/sign.ts#sign"))).APIs(
		API("order").GRPC("GetOrder").HTTPRetry(3).OperationID("getOrder").Deprecated(),
		API("q").Type(GraphQL).GraphQL("{ me { id } }", GraphQLOperation{OperationName: "Me"}),
		API("rpc").Type(JSONRPC).JSONRPC("sum", []int{1, 2}),
		API("chat").AI(AIBlock{Format: OpenAIChat}).SSE().NoAI(),
	)
	got := yamlOf(t, f)
	for _, want := range []string{
		"type: grpc\ngrpc:\n  service: shop.Orders\n  reflection: true\n",
		"source:\n  openapi: openapi.yaml\n  include: [/users]\n",
		"graphql:\n  path: /graphql\njsonrpc: {}\nsse:\n  reconnect: false\n",
		"ai:\n  format: gemini-array\n  price: gpt\n",
		"beforeRequest:\n  - script: /hooks/sign.ts#sign\n",
		"grpc:\n      rpc: GetOrder\n    http:\n      retry: 3\n    operationId: getOrder\n    deprecated: true\n",
		"graphql:\n      document: \"{ me { id } }\"\n      operationName: Me\n",
		"jsonrpc:\n      method: sum\n      params: [1, 2]\n",
		"  - id: chat\n    ai: false\n    sse: {}\n",
	} {
		if !strings.Contains(got, want) {
			t.Errorf("missing\n%s\nin\n%s", want, got)
		}
	}
}

func TestAGRPCFileNeedsAProtoOrReflection(t *testing.T) {
	_, err := APIFile("").GRPC(GRPCService{Service: "s"}).Build()
	if err == nil || !strings.Contains(err.Error(), "apifile_test.go") {
		t.Errorf("got %v", err)
	}
}

func TestInlineRequestHooksAreCallbacks(t *testing.T) {
	sign := func(context.Context, Input) (any, error) { return nil, nil }
	f := APIFile("").APIs(API("a").Get("/").AfterResponse(Func(sign)))
	if got := yamlOf(t, f); !strings.Contains(got, "afterResponse:\n      - script: callback:cb1\n") {
		t.Errorf("got\n%s", got)
	}
}

func TestTheLoadFileIsWrittenAsItsYAML(t *testing.T) {
	peak := LoadFile("Peak").Mix(Obj("test", "users.crud#listsUsers", "weight", 3)).
		Stages(Obj("duration", "30s", "users", 10)).ThinkTime(Obj("min", "1s", "max", "3s")).Expect("all").
		Thresholds(Obj("p95", Is.Lt("300ms"))).Thresholds(Obj("errorRate", Is.Lt("1%"))).AbortOn("p95").AbortOn("errorRate")
	if peak.Kind() != LoadKind {
		t.Errorf("kind %s", peak.Kind())
	}
	wantYAML(t, peak, `name: Peak
mix:
  - test: users.crud#listsUsers
    weight: 3
stages:
  - duration: 30s
    users: 10
thinkTime:
  min: 1s
  max: 3s
expect: all
thresholds:
  p95:
    $lt: 300ms
  errorRate:
    $lt: 1%
abortOn: [p95, errorRate]
`)
}
