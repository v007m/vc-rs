//! `expect.scores` (D1192): one entry's keys, the union of every scorer's; which of them a scorer
//! takes is checked in link, against [`ScorerName::keys`]. An entry whose `scorer` a plugin adds
//! (D1399) takes the keys every entry takes and any other, which its plugin's schema checks.

use vc_model::ScorerName;

use super::types;
use super::types::{Key, Naming, Shape, Ty};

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
    ScorerName::Judge.key(),
    ScorerName::Embedding.key(),
];

/// The values of `mode`: `match`'s, then `trajectory`'s (D1212), then `judge`'s (D1240).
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
    "single",
    "reference",
    "pairwise",
];

/// A count: `n`, or `{min, max}`.
const COUNT: Ty = Ty::Either(&[Ty::Int, Ty::Obj(count_range)]);

/// A list of texts, each of which may hold templates.
const TEXTS: Ty = Ty::List(&Ty::Template);

/// The keys every entry takes, whatever its scorer.
const SCORER: Key = types::key("scorer", Ty::Pluggable(SCORERS, Naming::SCORER))
    .required()
    .doc("The scorer that judges the answer, or one a scorer plugin adds")
    .example("match");
const OF: Key = types::key("of", Ty::Value)
    .default("`${response.ai.toolCalls}` for `toolCalls` and `trajectory`, else `${response.ai.text}`; required on an api without `ai`")
    .doc("What is scored; a whole `${…}` keeps its type").example("${response.body.answer}");
const THRESHOLD: Key = types::key("threshold", Ty::Value).default("none: the entry is measured only")
    .doc("A literal number from 0 to 1; the entry passes when its score is at least this, and fails its call when it gates").example("0.8");
const WEIGHT: Key = types::key("weight", Ty::Value)
    .default("1")
    .doc("A literal number from 0; `0` makes the entry measured only")
    .example("2");

shape! {
    /// An entry whose `scorer` a scorer plugin adds (D1399): its own keys go to the plugin.
    plugin_score_entry = Shape::new("pluginScoreEntry", "A score a scorer plugin gives: its own keys are the plugin's", &[
        SCORER, OF, THRESHOLD, WEIGHT,
    ]).open()
}

shape! {
    /// One labelled entry of `expect.scores` (D1192–D1206).
    score_entry = Shape::new("scoreEntry", "A score for a model's answer: a scorer, what it scores, and whether it gates", &[
        SCORER, OF, THRESHOLD, WEIGHT,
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
        types::key("expected", Ty::Either(&[Ty::List(&Ty::Value), Ty::Template]))
            .doc("`toolCalls`: the calls, each `{name, args}`, `[]` for none; `trajectory`: tool names or calls, in order; `embedding`: the text the answer is compared with")
            .example("[{name: lookupOrder, args: {orderId: [A1]}}]"),
        types::key("order", Ty::Value).default("`any`; `choice`: as shown").doc("`toolCalls`: `any` or `strict`, whether the calls must come in order; `choice`: the original index of the option shown at each position, as `shuffleChoices` gives it, so the pick is mapped back").example("strict"),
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
        types::key("judge", Ty::Ref).doc("`judge`: the api that grades, one with an `ai` block whose request reads `${prompt…}`")
            .example("judges#strict"),
        types::key("rubric", Ty::Text).doc("`judge`: a preset's ID, or a project rubric's from `rubrics/<name>.yaml`")
            .example("faithfulness"),
        types::key("question", Ty::Template).doc("`judge`: the question the answer replies to, for a rubric that needs it")
            .example("${var.question}"),
        types::key("conversation", Ty::Value).default("`${response.ai.messages}`")
            .doc("`judge`: the conversation's turns, a list of messages or a text, for a rubric that needs them")
            .example("${step.chat.ai.messages}"),
        types::key("contexts", Ty::Value).default("`${response.ai.contexts}`")
            .doc("`judge`: the texts the answer should rest on, for a rubric that needs them").example("${response.body.sources}"),
        types::key("reference", Ty::Template).doc("`judge`: the right answer; required in `reference` mode")
            .example("Refunds take 5 to 7 working days."),
        types::key("against", Ty::Template).doc("`judge`: the answer this one is compared with; only in `pairwise` mode")
            .example("${step.baseline.ai.text}"),
        types::key("criteria", Ty::Template).doc("`judge`: criteria added to the rubric's own").example("Greets the customer by name."),
        types::key("samples", Ty::Int).default("1").doc("`judge`: how many times the judge is asked, from 1 to 32; the score is the mean")
            .example("3"),
        types::key("logprobs", Ty::Bool).default("false")
            .doc("`judge`: weigh the verdict by its token's logprobs, on a format that reads them"),
        types::key("api", Ty::Ref).doc("`embedding`: the embeddings api, one with an `ai` block whose format reads vectors")
            .example("embeddings#small"),
    ]).variant("scorer", plugin_score_entry)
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

    use super::{MODES, SCORERS, plugin_score_entry, score_entry};

    #[test]
    fn the_entry_lists_every_scorer_its_keys_and_their_modes() {
        assert!(SCORERS.iter().copied().eq(ScorerName::ALL.map(ScorerName::key)));
        let modes: Vec<_> = ScorerName::ALL.iter().flat_map(|scorer| scorer.keys().modes).copied().collect();
        assert_eq!(MODES, modes);
        let entry = score_entry();
        let keys = ScorerName::ALL.iter().flat_map(|scorer| scorer.keys().allowed);
        let missing: Vec<_> = keys.filter(|key| entry.find(key).is_none()).collect();
        assert!(missing.is_empty(), "keys a scorer takes that the entry does not declare: {missing:?}");
    }

    #[test]
    fn a_plugin_scorer_s_entry_takes_the_keys_every_entry_takes_and_any_other() {
        let plugin = plugin_score_entry();
        let own: Vec<_> = plugin.keys.iter().map(|key| key.name).collect();
        assert_eq!(own, ["scorer", "of", "threshold", "weight"], "as link's `OWN_KEYS`");
        assert!(plugin.open && !score_entry().open);
        let (key, variant) = score_entry().variant.unwrap();
        assert_eq!((key, variant().title), ("scorer", "pluginScoreEntry"));
        let firsts: Vec<_> = score_entry().keys.iter().take(4).map(|key| key.name).collect();
        assert_eq!(firsts, own, "the entry's docs still start with the keys every entry takes");
    }
}
