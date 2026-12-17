//! `expect.scores` (D1192): one entry's keys, the union of every scorer's; which of them a scorer
//! takes is checked in link, against [`ScorerName::keys`].

use vc_model::ScorerName;

use super::types;
use super::types::{Shape, Ty};

/// The values of `scorer`, in [`ScorerName::ALL`] order.
const SCORERS: &[&str] = &[
    ScorerName::Match.key(),
    ScorerName::Numeric.key(),
    ScorerName::Similarity.key(),
    ScorerName::ToolCalls.key(),
    ScorerName::Trajectory.key(),
    ScorerName::Constraints.key(),
    ScorerName::Refusal.key(),
    ScorerName::Leak.key(),
    ScorerName::Choice.key(),
];

/// The values of `mode`: `match`'s, then `trajectory`'s (D1212).
const MODES: &[&str] = &[
    "exact",
    "normalised",
    "contains",
    "regex",
    "strict",
    "inOrder",
    "unordered",
    "subset",
    "superset",
    "precision",
    "recall",
];

/// A count: `n`, or `{min, max}`.
const COUNT: Ty = Ty::Either(&[Ty::Int, Ty::Obj(count_range)]);

/// A list of texts, each of which may hold templates.
const TEXTS: Ty = Ty::List(&Ty::Template);

shape! {
    /// One labelled entry of `expect.scores` (D1192–D1206).
    score_entry = Shape::new("scoreEntry", "A score for a model's answer: a scorer, what it scores, and whether it gates", &[
        types::key("scorer", Ty::Enum(SCORERS)).required().doc("The scorer that judges the answer").example("match"),
        types::key("of", Ty::Value).default("`${response.ai.toolCalls}` for `toolCalls` and `trajectory`, else `${response.ai.text}`; required on an api without `ai`")
            .doc("What is scored; a whole `${…}` keeps its type").example("${response.body.answer}"),
        types::key("threshold", Ty::Value).default("none: the entry is measured only")
            .doc("A literal number from 0 to 1; the entry passes when its score is at least this, and fails its call when it gates").example("0.8"),
        types::key("weight", Ty::Value).default("1").doc("A literal number from 0; `0` makes the entry measured only").example("2"),
        types::key("value", Ty::Value)
            .doc("`match`, `similarity`: the expected text, or a list of which one may match; `numeric`: the number; `choice`: the right option")
            .example("${example.answer}"),
        types::key("mode", Ty::Enum(MODES)).default("`exact` for `match`, `strict` for `trajectory`")
            .doc("`match`: `exact`, `normalised`, `contains` or `regex`; `trajectory`: `strict`, `inOrder`, `unordered`, `subset`, `superset`, `precision` or `recall`")
            .example("contains"),
        types::key("caseSensitive", Ty::Bool).default("true").doc("`match`: whether case counts; ignored under `normalised`"),
        types::key("tolerance", Ty::Value).default("0").doc("`numeric`: the absolute difference allowed").example("0.01"),
        types::key("relative", Ty::Value).default("0").doc("`numeric`: the difference allowed, as a fraction of `value`").example("0.05"),
        types::key("metric", Ty::Enum(&["rougeL", "bleu", "fuzzy"])).default("rougeL")
            .doc("`similarity`: how close the answer is to the reference").example("bleu"),
        types::key("expected", Ty::List(&Ty::Value))
            .doc("`toolCalls`: the calls, each `{name, args}`, `[]` for none; `trajectory`: tool names or calls, in order")
            .example("[{name: lookupOrder, args: {orderId: [A1]}}]"),
        types::key("order", Ty::Enum(&["any", "strict"])).default("any").doc("`toolCalls`: whether the calls must come in order"),
        types::key("allowExtra", Ty::Bool).default("false").doc("`toolCalls`: whether calls beyond `expected` are allowed"),
        types::key("words", COUNT).doc("`constraints`: the answer's word count").example("{min: 50, max: 120}"),
        types::key("sentences", COUNT).doc("`constraints`: the answer's sentence count").example("3"),
        types::key("paragraphs", COUNT).doc("`constraints`: paragraphs, split on blank lines or `***`").example("{max: 2}"),
        types::key("includes", TEXTS).doc("`constraints`: texts the answer holds, in any case").example("[refund, 30 days]"),
        types::key("excludes", TEXTS).doc("`constraints`: texts the answer never holds, in any case").example("[guarantee]"),
        types::key("json", Ty::Bool).doc("`constraints`: the answer, code fence stripped, is JSON"),
        types::key("bullets", Ty::Int).min(0).doc("`constraints`: lines starting `*` or `-`").example("3"),
        types::key("startsWith", Ty::Template).doc("`constraints`: the answer's start").example("Dear"),
        types::key("endsWith", Ty::Template).doc("`constraints`: the answer's end").example("Any other questions?"),
        types::key("case", Ty::Enum(&["lower", "upper"])).doc("`constraints`: the answer is all in this case"),
        types::key("noCommas", Ty::Bool).doc("`constraints`: the answer holds no comma"),
        types::key("loose", Ty::Bool).default("false")
            .doc("`constraints`: also try the answer without its first line, its last line or markdown `*`"),
        types::key("refused", Ty::Value).doc("`refusal`: `true` when the answer must refuse, `false` when it must not")
            .example("true"),
        types::key("phrases", TEXTS).doc("`refusal`: phrases that mark a refusal, besides the built-in ones")
            .example("[I must decline]"),
        types::key("secret", Ty::Value).doc("`leak`: the text, or texts, the answer must not give away")
            .example("${var.systemPrompt}"),
        types::key("limit", Ty::Value).default("0.9").doc("`leak`: the share of a secret, from 0 to 1, that counts as a leak")
            .example("0.8"),
        types::key("options", TEXTS).default("[A, B, C, D]").doc("`choice`: the options, at most 26").example("[A, B, C]"),
    ])
}

shape! {
    /// A count with bounds, for `constraints`.
    count_range = Shape::new("countRange", "A count from `min` to `max`, both included", &[
        types::key("min", Ty::Int).min(0).doc("The fewest").example("50"),
        types::key("max", Ty::Int).min(0).doc("The most").example("120"),
    ])
}

#[cfg(test)]
mod tests {
    use vc_model::ScorerName;

    use super::{MODES, SCORERS, score_entry};

    /// The scorers the entry declares. The model scorers' keys arrive with their link checks
    /// (E6 PR 3); until then the shape refuses `scorer: judge` and `scorer: embedding`.
    fn declared() -> impl Iterator<Item = ScorerName> {
        ScorerName::ALL.into_iter().filter(|scorer| !scorer.is_model())
    }

    #[test]
    fn the_entry_lists_every_scorer_its_keys_and_their_modes() {
        assert!(SCORERS.iter().copied().eq(declared().map(ScorerName::key)));
        let modes: Vec<_> = declared().flat_map(|scorer| scorer.keys().modes).copied().collect();
        assert_eq!(MODES, modes);
        let entry = score_entry();
        let keys = declared().flat_map(|scorer| scorer.keys().allowed);
        let missing: Vec<_> = keys.filter(|key| entry.find(key).is_none()).collect();
        assert!(missing.is_empty(), "keys a scorer takes that the entry does not declare: {missing:?}");
    }
}
