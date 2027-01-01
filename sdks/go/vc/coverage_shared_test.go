package vc

// probe is a builder value and the path to the map in its tree that holds a schema key.
type probe struct {
	value any
	path  []any
}

func p(value any, path ...any) probe { return probe{value: value, path: path} }

// table is, per schema definition, a probe for each key it allows.
type table map[string]map[string]probe

func same(keys []string, at probe) map[string]probe {
	out := make(map[string]probe, len(keys))
	for _, key := range keys {
		out[key] = at
	}
	return out
}

func one(key string, at probe) map[string]probe { return map[string]probe{key: at} }

func checksOf(items ...Check) any { return Test("t").Call("a").Expect(items...) }

var fullTest = TestFile("Users").Vars(Map{"a": 1}).Profiles(Obj("profile", "eu", "vars", Map{"a": 2})).
	Tags("users").BeforeAll(Call("users#seed")).AfterAll(Call("users#purge")).
	BeforeEach(Call("users#reset")).AfterEach(Call("users#check")).
	Skip("flaky", "2027-01-01").AllowFailure("known bug", "2027-01-01").
	Tests(Test("getsUser").Call("users#get"))

var fullAPI = APIFile("Users").Type(HTTP).BaseURL("https://example.com").Auth("admin").
	Headers(Map{"accept": "application/json"}).Vars(Map{"a": 1}).Profiles(Obj("profile", "eu", "vars", Map{"a": 2})).
	OpenAPI("specs/users.yaml", OpenAPISource{Include: []string{"/users/**"}, Operations: []string{"getUser"}, Headers: Map{"authorization": "token"}}).
	GraphQL(GraphQLEndpoint{Path: "/graphql", Schema: FileValue("schema.graphql")}).
	GRPC(GRPCService{Service: "users.Users", Proto: "users.proto", Reflection: true}).
	JSONRPC("/rpc").SSE(true).AI(AIBlock{Format: OpenAIChat, Price: "gpt-4o-mini"}).
	Tools(Map{"searchPolicy": "Refunds take 5 days."}).
	BeforeRequest(Func(Hook("/hooks/sign.ts#sign"))).AfterResponse(Func(Hook("/hooks/log.ts#log"))).
	APIs(API("get").Get("/users/{userId}"))

var loadMetrics = []string{"cost", "errorRate", "firstTokenP50", "firstTokenP95", "firstTokenP99", "iterations",
	"max", "outputTokens", "p50", "p90", "p95", "p99", "perTokenP95", "rps"}

func fullLoad() LoadFileBuilder {
	thresholds := Obj()
	for _, metric := range loadMetrics {
		thresholds = Obj(append(flatPairs(thresholds), metric, Is.Lt(1))...)
	}
	return LoadFile("Peak").Mix(Obj("test", "users.crud#getsUser", "weight", 3, "thresholds", Obj("p95", Is.Lt("300ms")))).
		Stages(Obj("duration", "1m", "users", 20)).ThinkTime(Obj("min", "1s", "max", "3s")).Expect("all").
		Thresholds(thresholds).AbortOn("errorRate")
}

var fullTools = Obj("shipped", "shipped", "fromFile", FileValue("tools/order.json"),
	"inTurn", ToolResults(Obj("status", "processing"), Obj("status", "shipped")),
	"cancelOrder", ToolCall("orders#cancel", ToolCallOptions{Vars: Obj("orderId", ToolValue("args.orderId")), Result: Obj("ok", true)}),
	"failing", ToolError("unavailable"))

func tool(name string) probe { return p(Call("a").Tools(fullTools), "tools", name) }

var toolTable = map[string]probe{"$file": tool("fromFile"), "call": tool("cancelOrder"), "error": tool("failing"),
	"result": tool("cancelOrder"), "results": tool("inTurn"), "vars": tool("cancelOrder")}

var scoreConfig = Map{"against": "${step.baseline.ai.text}", "allowExtra": true, "api": "embeddings#small",
	"bullets": 3, "case": "lower", "caseSensitive": false, "contexts": "${response.body.sources}",
	"conversation": "${step.chat.ai.messages}", "criteria": "Names the card.", "endsWith": "?",
	"excludes": []string{"guarantee"}, "expected": []any{Map{"name": "lookupOrder"}}, "includes": []string{"refund"},
	"json": true, "judge": "judges#strict", "limit": 0.9, "logprobs": true, "loose": true, "metric": "bleu",
	"mode": "contains", "noCommas": true, "options": []string{"A", "B"}, "order": "strict", "paragraphs": 2,
	"phrases": []string{"I must decline"}, "question": "${var.question}", "reference": "Refunds take 5 to 7 working days.",
	"refused": true, "relative": 0.05, "rubric": "correctness", "samples": 3, "secret": "s3cret", "sentences": 3,
	"startsWith": "Dear", "tolerance": 0.01, "value": "refund", "words": Map{"min": 1, "max": 9},
	"of": "${response.body}", "threshold": 1, "weight": 2}

func scoreKeys() []string {
	keys := []string{"scorer"}
	for key := range scoreConfig {
		keys = append(keys, key)
	}
	return keys
}

var timingPhases = []string{"connect", "dns", "download", "firstAnswerToken", "firstByte", "firstToken", "perToken", "tls", "total"}

func timingTable() map[string]probe {
	out := map[string]probe{}
	for _, phase := range timingPhases {
		out[phase] = p(checksOf(Timing(phase).Lt("1s")), "expect", "timing")
	}
	return out
}

func sharedTable() table {
	obj := Object{}
	for key, value := range scoreConfig {
		obj = Obj(append(flatPairs(obj), key, value)...)
	}
	return table{
		"authUse": same([]string{"use", "vars"}, p(Call("a").AuthWith("login", Obj("user", "g")), "auth")),
		"bodyExpect": {
			"equals": p(checksOf(BodyEquals(Map{"a": 1})), "expect", "body"),
			"match":  p(checksOf(Body("$.id").Exists()), "expect", "body"),
			"schema": p(checksOf(Schema(FileValue("user.json"))), "expect", "body"),
			"size":   p(checksOf(BodySize().Lt("1kb")), "expect", "body"),
		},
		"exchangeItem": {"send": p(Send(Map{"type": "join"})), "receive": p(Receive(Map{"type": "text"}))},
		"expect":       expectTable(),
		"rate":         one("outputTokens", p(checksOf(Rate("outputTokens").Gte(20)), "expect", "rate")),
		"countRange":   same([]string{"max", "min"}, p(checksOf(Score("x", ConstraintsScorer, Obj("words", Obj("min", 1, "max", 9)))), "expect", "scores", "x", "words")),
		"scoreEntry":   same(scoreKeys(), p(checksOf(Score("x", MatchScorer, obj)), "expect", "scores", "x")),
		"script":       one("script", p(checksOf(Custom(Hook("/hooks/checks.ts#total"))), "expect", "custom", 0)),
		"timing":       timingTable(),
	}
}

func expectTable() map[string]probe {
	e := func(c ...Check) probe { return p(checksOf(c...), "expect") }
	return map[string]probe{
		"ai": e(AI(Obj("text", Is.Contains("Paris")))), "body": e(Body("$.id").Exists()),
		"cel": e(CEL("sorted", "true")), "custom": e(Custom(Hook("/hooks/checks.ts#total"))),
		"error": e(RPCError(Obj("code", -32001))), "errors": e(Errors([]any{})),
		"exitCode": e(ExitCode().Equals(0)), "headers": e(Header("content-type").Contains("json")),
		"messages": e(Messages(Obj("$none", Obj("type", "close")))), "rate": e(Rate("outputTokens").Gte(20)),
		"replace": e(Replace(), Status(200)), "scores": e(Score("cites", MatchScorer, Obj("value", "refund", "threshold", 1))),
		"status": e(Status(200)), "statusMessage": e(StatusMessage().Equals("OK")), "stderr": e(Stderr().Equals("")),
		"stdout": e(Stdout().Contains("migrated")), "timing": e(Timing("total").Lt("1s")),
		"trailers": e(Trailer("grpc-status").Equals("0")),
	}
}
