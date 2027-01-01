package vc

var entryKeys = []string{"ci", "diff", "distribution", "entropy", "excluded", "gap", "groupBaseline", "groupBy",
	"k", "kappa", "labels", "mean", "passAll", "passAny", "passRate", "tnr", "tpr", "worstGroup"}

var summaryMetrics = []string{"cost", "firstTokenP50", "firstTokenP95", "firstTokenP99", "max", "p50", "p90", "p95", "p99", "perTokenP95"}

var fullSummary = Summary{
	Scores: map[string]SummaryEntry{"grounded": {
		PassRate: Is.Gte("90%"), Mean: Is.Gte(0.5), CI: 95, K: 3, PassAny: Is.Gte("50%"), PassAll: Is.Gte("50%"),
		GroupBy: "topic", GroupBaseline: "billing", Gap: Is.Lte(0.1), WorstGroup: Is.Gte(0.5), Entropy: Is.Lte(1),
		Distribution: &Distribution{Reference: map[string]float64{"yes": 1}, Distance: Is.Lte(0.2)},
		Diff:         Is.Gte(-0.05), Excluded: Is.Lte("10%"), Labels: "human", TPR: Is.Gte("80%"), TNR: Is.Gte("80%"), Kappa: Is.Gte(0.6),
	}},
	Overall: &OverallEntry{Mean: Is.Gte(0.8)}, Cluster: "source", Baseline: CellBaseline(Obj("model", "o3")),
	Cost: Is.Lt(1), FirstTokenP50: Is.Lt(1), FirstTokenP95: Is.Lt(1), FirstTokenP99: Is.Lt(1), Max: Is.Lt(1),
	P50: Is.Lt(1), P90: Is.Lt(1), P95: Is.Lt(1), P99: Is.Lt(1), PerTokenP95: Is.Lt(1),
}

func summaryPart(path ...any) probe {
	return p(Test("t").Call("a").Summary(fullSummary), append([]any{"summary"}, path...)...)
}

var poll = Polling{Until: []Check{Status(200)}, Every: "1s", Timeout: "30s"}

var fullUser = SimUser("users#customer", "You want a refund.", SimUserOptions{Turns: 6, Stop: "DONE"})

func serving(ready Valueish, path ...any) probe {
	return p(Command("serve", CommandOptions{Background: Obj("ready", ready, "within", "30s")}), append([]any{"command"}, path...)...)
}

func testTables() table {
	shared := sharedTable()
	root := []string{"afterAll", "afterEach", "allowFailure", "beforeAll", "beforeEach", "name", "profiles", "skip", "tags", "tests", "vars"}
	return with2(shared, table{
		"$root":               same(root, p(fullTest)),
		"action":              actionTable(),
		"agentLoop":           same([]string{"max", "until", "user"}, p(Call("a").Loop(LoopOptions{Max: 8, Until: []Check{Status(200)}, User: fullUser}), "loop")),
		"simUser":             same([]string{"api", "scenario", "turns", "stop"}, p(Call("a").Loop(LoopOptions{User: fullUser}), "loop", "user")),
		"tool":                toolTable,
		"allowFailure":        same([]string{"reason", "until"}, p(fullTest, "allowFailure")),
		"skip":                same([]string{"reason", "until"}, p(fullTest, "skip")),
		"summary":             same(append([]string{"baseline", "cluster", "overall", "scores"}, summaryMetrics...), summaryPart()),
		"summaryEntry":        same(entryKeys, summaryPart("scores", "grounded")),
		"summaryDistribution": same([]string{"distance", "reference"}, summaryPart("scores", "grounded", "distribution")),
		"summaryBaseline": {
			"cell": summaryPart("baseline"),
			"test": p(Test("t").Call("a").Summary(Summary{Baseline: TestBaseline("support.answers#answersWithO3")}), "summary", "baseline"),
		},
		"command": {
			"args": p(Command([]string{"printf", "hi"}), "command"), "background": serving(Obj("log", "up")),
			"dir": p(Command("make seed", CommandOptions{Dir: "db"}), "command"), "run": p(Command("make seed", CommandOptions{Dir: "db"}), "command"),
			"env": p(Command("make seed", CommandOptions{Env: Map{"A": "1"}}), "command"),
		},
		"background":   same([]string{"ready", "within"}, serving(Obj("port", 8080), "background")),
		"ready":        {"log": serving(Obj("log", "up"), "background", "ready"), "port": serving(Obj("port", 8080), "background", "ready"), "url": serving(Obj("url", "http://localhost:8080/health"), "background", "ready")},
		"cache":        same([]string{"for", "verify"}, p(Call("a").Cache("1h", Call("b")), "cache")),
		"poll":         same([]string{"every", "timeout", "until"}, p(Call("a").Poll(poll), "poll")),
		"profileVars":  same([]string{"profile", "vars"}, p(fullTest, "profiles", 0)),
		"retry":        same([]string{"delay", "max"}, p(Call("a").Retry(Obj("max", 2, "delay", "1s")), "retry")),
		"testDefaults": same([]string{"auth", "expect", "headers", "query"}, p(Test("t").Steps(Call("a")).Defaults(Defaults{Auth: "admin", Headers: Map{"a": "1"}, Query: Map{"q": "x"}, Expect: []Check{Status(200)}}), "defaults")),
		"testEntry":    testEntryTable(),
	})
}

// with2 is shared's definitions with own's laid over them.
func with2(shared, own table) table {
	for name, keys := range own {
		shared[name] = keys
	}
	return shared
}

func actionTable() map[string]probe {
	return map[string]probe{
		"auth": p(Call("a").Auth("admin")), "body": p(Call("a").Body(Map{"a": 1})), "cache": p(Call("a").Cache("1h")),
		"call": p(Call("a")), "cleanup": p(Call("a").Cleanup(false)), "command": p(Command("make seed")),
		"exchange": p(Call("a").Exchange(Send("hi"))), "expect": p(Call("a").Expect(Status(200))),
		"forEach": p(Call("a").ForEach([]int{1, 2})), "headers": p(Call("a").Headers(Map{"a": "1"})),
		"id": p(Call("a").ID("made")), "loop": p(Call("a").Loop(LoopOptions{Max: 8})),
		"parallel": p(Call("a").ForEach([]int{1, 2}).Parallel(2)), "poll": p(Call("a").Poll(poll)),
		"query": p(Call("a").Query(Map{"q": "x"})), "repeat": p(Call("a").Repeat(2)), "retry": p(Call("a").Retry(2)),
		"save": p(Call("a").Save(Obj("userId", Body("$.id")))), "saves": p(Fn(Hook("/hooks/seed.ts#seed")).Saves("userId")),
		"script": p(Fn(Hook("/hooks/seed.ts#seed"))), "test": p(Reuse("shared.flows#logsIn")),
		"timeout": p(Call("a").Timeout("5s")), "tools": p(Call("a").Tools(Map{"lookupOrder": "shipped"})),
		"vars": p(APICall("a", Obj("a", 1))),
	}
}

func testEntryTable() map[string]probe {
	t := func() TestBuilder { return Test("t").Call("a") }
	return map[string]probe{
		"after": p(t().After(Call("b"))), "allowFailure": p(t().AllowFailure("bug")), "auth": p(t().Auth("admin")),
		"before": p(t().Before(Call("b"))), "body": p(t().Body(Map{"a": 1})), "call": p(t()),
		"defaults": p(Test("t").Steps(Call("a")).Defaults(Defaults{Auth: "admin"})), "examples": p(t().Examples(Map{"a": 1})),
		"exchange": p(t().Exchange(Receive(Map{"type": "text"}))), "expect": p(t().Expect(Status(200))),
		"headers": p(t().Headers(Map{"a": "1"})), "id": p(t()), "name": p(Test("t", "A test").Call("a")),
		"loop": p(t().Loop(LoopOptions{Max: 4})), "tools": p(t().Tools(Map{"lookupOrder": "shipped"})),
		"poll": p(t().Poll(poll)), "query": p(t().Query(Map{"q": "x"})), "repeat": p(t().Repeat(3)), "retry": p(t().Retry(2)),
		"reuseOnly": p(t().ReuseOnly()), "matrix": p(t().Matrix(Obj("model", []string{"o3", "gpt-6"}))),
		"summary": p(t().Summary(fullSummary)), "save": p(t().Save(Obj("id", Body("$.id")))), "skip": p(t().Skip("later")),
		"steps": p(Test("t").Steps(Call("a"))), "tags": p(t().Tags("smoke")), "timeout": p(t().Timeout("5s")),
		"vars": p(t().Vars(Map{"a": 1})),
	}
}
