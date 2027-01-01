package vc

import (
	"strings"
	"testing"
)

func TestScoresAreWrittenUnderTheirLabels(t *testing.T) {
	e := expect(
		Score("cites", MatchScorer, Obj("value", "refund", "threshold", 1)),
		Judge("grounded", "judges#strict", "faithfulness", Obj("samples", 3)),
		Embedding("close", "embeddings#small", "Refunds take 5 days.", Obj("threshold", 0.85)),
		PluginScore("civil", "toxicity", Obj("attributes", []string{"insult"})),
	)
	wantPlain(t, e, `{scores: {cites: {scorer: "match", value: "refund", threshold: 1}, `+
		`grounded: {scorer: "judge", judge: "judges#strict", rubric: "faithfulness", samples: 3}, `+
		`close: {scorer: "embedding", api: "embeddings#small", expected: "Refunds take 5 days.", threshold: 0.85}, `+
		`civil: {scorer: "toxicity", attributes: ["insult"]}}}`)
	if err := buildErr(t, expect(Score("x", MatchScorer, Obj("odd")))); !strings.Contains(err.Message, "Obj") {
		t.Errorf("got %q", err.Message)
	}
}

const evalTestYAML = `tests:
  - id: answersRefunds
    call: support#agent
    matrix:
      model: [gpt-6, o3]
    tools:
      lookup:
        result:
          status: shipped
      cancel:
        call: orders#cancel
        vars:
          orderId: ${tool.args.orderId}
      pages:
        results: [one, two]
      fail:
        error: down
    loop:
      max: 8
      user:
        api: users#customer
        scenario: You want a refund.
        turns: 6
        stop: DONE
    expect:
      scores:
        grounded:
          scorer: judge
          judge: judges#strict
          rubric: faithfulness
    summary:
      scores:
        grounded:
          passRate:
            $gte: 90%
          ci: 95
          distribution:
            reference:
              a: 1
      overall:
        mean:
          $gte: 0.8
      baseline:
        cell:
          model: o3
      p95:
        $lt: 2s
`

func TestAnEvalTestWithAMatrixSummaryAndASimulatedUser(t *testing.T) {
	test := Test("answersRefunds").Call("support#agent").
		Matrix(Obj("model", []string{"gpt-6", "o3"})).
		Tools(Obj("lookup", ToolResult(Obj("status", "shipped")), "cancel", ToolCall("orders#cancel", ToolCallOptions{Vars: Obj("orderId", ToolValue("args.orderId"))}),
			"pages", ToolResults("one", "two"), "fail", ToolError("down"))).
		Loop(LoopOptions{Max: 8, User: SimUser("users#customer", "You want a refund.", SimUserOptions{Turns: 6, Stop: "DONE"})}).
		Expect(Judge("grounded", "judges#strict", "faithfulness", Obj())).
		Summary(Summary{
			Scores:   map[string]SummaryEntry{"grounded": {PassRate: Is.Gte("90%"), CI: 95, Distribution: &Distribution{Reference: map[string]float64{"a": 1}}}},
			Overall:  &OverallEntry{Mean: Is.Gte(0.8)},
			Baseline: CellBaseline(Obj("model", "o3")),
			P95:      Is.Lt("2s"),
		})
	wantYAML(t, TestFile("").Tests(test), evalTestYAML)
}

func TestToolResultsNeedsAResultAndTestBaselineNamesATest(t *testing.T) {
	if err := buildErr(t, ToolResults()); !strings.Contains(err.Message, "at least one") {
		t.Errorf("got %q", err.Message)
	}
	wantPlain(t, TestBaseline("a.b#c"), `{test: "a.b#c"}`)
	wantPlain(t, Summary{}, `{}`)
}
