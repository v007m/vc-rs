package vc

var customAI = API("ask").AI(AIBlock{Format: CustomFormat, Price: "rag-v3", Paths: Obj(
	"text", "answer", "finishReason", "status", "contexts", "sources[*].text", "model", "meta.model",
	"vectors", "data[*].embedding",
	"toolCalls", Obj("each", "steps[*]", "name", "tool", "args", "input", "id", "callId"),
	"usage", Obj("inputTokens", "meta.in", "outputTokens", "meta.out", "cachedTokens", "meta.cached",
		"cacheWriteTokens", "meta.cacheWrite", "reasoningTokens", "meta.reasoning"),
)})

func apiTables() table {
	root := []string{"afterResponse", "ai", "apis", "auth", "baseUrl", "beforeRequest", "graphql", "grpc", "headers",
		"jsonrpc", "name", "profiles", "source", "sse", "tools", "type", "vars"}
	retry := Obj("max", 3, "on", []int{503}, "methods", []string{"GET"}, "backoff", Obj("delay", "1s", "max", "2s", "jitter", true))
	return with2(sharedTable(), table{
		"$root":       same(root, p(fullAPI)),
		"apiEntry":    apiEntryTable(),
		"tool":        toolTable,
		"aiBlock":     same([]string{"format", "paths", "price"}, p(customAI, "ai")),
		"aiPaths":     same([]string{"contexts", "finishReason", "model", "text", "toolCalls", "usage", "vectors"}, p(customAI, "ai", "paths")),
		"aiToolCalls": same([]string{"args", "each", "id", "name"}, p(customAI, "ai", "paths", "toolCalls")),
		"aiUsage": same([]string{"cacheWriteTokens", "cachedTokens", "inputTokens", "outputTokens", "reasoningTokens"},
			p(customAI, "ai", "paths", "usage")),
		"backoff":        same([]string{"delay", "jitter", "max"}, p(API("a").HTTPRetry(retry), "http", "retry", "backoff")),
		"httpRetry":      same([]string{"backoff", "max", "methods", "on"}, p(API("a").HTTPRetry(retry), "http", "retry")),
		"cleanup":        same([]string{"call", "vars"}, p(API("a").Cleanup("u#d", Obj("a", 1)), "cleanup")),
		"documentFile":   one("$file", p(API("a").GraphQL(FileValue("me.graphql")), "graphql", "document")),
		"graphql":        same([]string{"path", "schema"}, p(fullAPI, "graphql")),
		"graphqlRequest": same([]string{"document", "operationName", "variables"}, p(API("a").GraphQL("query Me { me { id } }", GraphQLOperation{OperationName: "Me", Variables: Obj("id", 1)}), "graphql")),
		"grpc":           same([]string{"proto", "reflection", "service"}, p(fullAPI, "grpc")),
		"grpcRequest":    one("rpc", p(API("a").GRPC("GetUser"), "grpc")),
		"http":           one("retry", p(API("a").HTTPRetry(2), "http")),
		"jsonrpc":        one("path", p(fullAPI, "jsonrpc")),
		"jsonrpcRequest": same([]string{"method", "params"}, p(API("a").JSONRPC("users.get", Obj("id", "1")), "jsonrpc")),
		"profileVars":    same([]string{"profile", "vars"}, p(fullAPI, "profiles", 0)),
		"source":         same([]string{"headers", "include", "openapi", "operations"}, p(fullAPI, "source")),
		"sse":            one("reconnect", p(fullAPI, "sse")),
	})
}

func apiEntryTable() map[string]probe {
	a := func() APIBuilder { return API("a") }
	return map[string]probe{
		"afterResponse": p(a().AfterResponse(Func(Hook("/hooks/log.ts#log")))), "ai": p(a().AI(AIBlock{Format: Anthropic})),
		"auth": p(a().Auth("admin")), "beforeRequest": p(a().BeforeRequest(Func(Hook("/hooks/sign.ts#sign")))),
		"body": p(a().Body(Map{"a": 1})), "cleanup": p(a().Cleanup("users#delete", Obj("userId", Body("$.id")))),
		"deprecated": p(a().Deprecated()), "effect": p(a().Effect("change")), "exchange": p(a().Exchange(Send("hi"))),
		"expect": p(a().Expect(Status(200))), "graphql": p(a().GraphQL("{ me { id } }")), "grpc": p(a().GRPC("GetUser")),
		"headers": p(a().Headers(Map{"a": "1"})), "http": p(a().HTTPRetry(2)), "id": p(a()),
		"jsonrpc": p(a().JSONRPC("users.get")), "method": p(a().Method("GET")), "name": p(API("a", "Gets a user")),
		"operationId": p(a().OperationID("getUser")), "path": p(a().Path("/users")), "query": p(a().Query(Map{"q": "x"})),
		"save": p(a().Save(Obj("id", Body("$.id")))), "saveOn": p(a().SaveOn(201)), "sse": p(a().SSE(false)),
		"timeout": p(a().Timeout("5s")), "tools": p(a().Tools(Map{"lookupOrder": "shipped"})), "type": p(a().Type(SSE)),
		"vars": p(a().Vars(Map{"a": 1})),
	}
}

func loadTables() table {
	load := fullLoad()
	return table{
		"$root":      same([]string{"abortOn", "expect", "mix", "name", "stages", "thinkTime", "thresholds"}, p(load)),
		"mixEntry":   same([]string{"test", "thresholds", "weight"}, p(load, "mix", 0)),
		"stage":      same([]string{"duration", "users"}, p(load, "stages", 0)),
		"thinkTime":  same([]string{"max", "min"}, p(load, "thinkTime")),
		"thresholds": same(loadMetrics, p(load, "thresholds")),
	}
}
