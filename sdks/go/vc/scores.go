package vc

// Scorer is a built-in scorer.
type Scorer string

// The built-in scorers.
const (
	MatchScorer       Scorer = "match"
	NumericScorer     Scorer = "numeric"
	SimilarityScorer  Scorer = "similarity"
	ToolCallsScorer   Scorer = "toolCalls"
	TrajectoryScorer  Scorer = "trajectory"
	ConstraintsScorer Scorer = "constraints"
	RefusalScorer     Scorer = "refusal"
	LeakScorer        Scorer = "leak"
	ChoiceScorer      Scorer = "choice"
	JudgeScorer       Scorer = "judge"
	EmbeddingScorer   Scorer = "embedding"
)

// scoreEntry is `{scorer, lead…, keys…}` under `expect.scores.<label>`.
func scoreEntry(label string, lead []any, keys Object) Check {
	pairs := append(lead, flatPairs(keys)...)
	c := newCheck([]string{"scores", label}, Obj(pairs...))
	if keys.err != nil {
		c.err = keys.err
	}
	return c
}

// flatPairs are an Object's pairs as Obj arguments.
func flatPairs(o Object) []any {
	out := make([]any, 0, 2*len(o.pairs))
	for _, p := range o.pairs {
		out = append(out, p.key, p.value)
	}
	return out
}

// Score is a score for a model's answer, by label:
// Score("cites", MatchScorer, Obj("value", "refund", "threshold", 1)). keys are `of`,
// `threshold`, `weight` and the scorer's own keys, as YAML writes them; without a threshold, or
// with weight 0, the entry is measured only.
func Score(label string, scorer Scorer, keys Object) Check {
	return scoreEntry(label, []any{"scorer", string(scorer)}, keys)
}

// PluginScore is a score from a scorer a plugin adds, by the name its manifest gives it:
// PluginScore("civil", "toxicity", Obj("attributes", []string{"insult"}, "threshold", 0.5)).
// `vc check` holds its keys to the plugin's schema (V2328).
func PluginScore(label, scorer string, keys Object) Check {
	return scoreEntry(label, []any{"scorer", scorer}, keys)
}

// Judge is a model's grade of the answer, by label: Judge("grounded", "judges#strict",
// "faithfulness", Obj()). judge names the judge api and rubric a preset or a project rubric;
// keys are the entry's other keys (mode, question, reference, samples, …).
func Judge(label, judge, rubric string, keys Object) Check {
	return scoreEntry(label, []any{"scorer", "judge", "judge", judge, "rubric", rubric}, keys)
}

// Embedding is the answer's cosine similarity to expected through an embeddings api:
// Embedding("close", "embeddings#small", "Refunds take 5 days.", Obj("threshold", 0.85)).
func Embedding(label, api string, expected Valueish, keys Object) Check {
	return scoreEntry(label, []any{"scorer", "embedding", "api", api, "expected", expected}, keys)
}
