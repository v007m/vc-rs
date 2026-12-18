//! The model scores (D1232–D1243): a `judge` entry's api, rubric and mode, an `embedding` entry's
//! api. Each names its api by a literal reference: a template is V2302, an unknown api V2003.
//! The api must serve the score (V2219): it has an `ai` block, its request reads `${prompt…}`,
//! it has no `expect`, `save`, `cleanup`, `poll`, `stream` or `cache` (a model score's call is
//! not an action, D1235), and its format reads logprobs when the entry asks for them and vectors
//! for an `embedding` score. A rubric that neither a preset nor a project file has, or that needs
//! a `question` or `reference` the entry does not give, is V2220. `reference` mode without
//! `reference` and `pairwise` mode without `against` are V1005; `against` in another mode is V1004.
//! A loop's simulated user asks its api as a score does (D1371), so its api is held to the same
//! V2219 rules.

use std::collections::BTreeMap;

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::{AiFormatName, JudgeMode, Namespace, Rubric, RubricInput, ScorerName};
use vc_parser::{Entry, Node, ScalarKind};

use super::ai_reads::Answers;
use super::build::{ai_blocks, takes_ai};
use super::data::Data;
use super::project::{self, Item, Project, Source};
use super::protocol_keys::remove_fix;
use super::rubrics::{Lookup, Rubrics};
use super::template_reads::TemplateReads;
use super::uses::piece_refs;
use super::{refs, scores};
use crate::suggest::{self, Misspelling};
use crate::{shape_check, shapes};

/// Each model scorer, the key it names its api with, and the format the fix for an api with no
/// `ai` block writes.
const MODEL_APIS: [(ScorerName, &str, AiFormatName); 2] = [
    (ScorerName::Judge, "judge", AiFormatName::OpenaiChat),
    (ScorerName::Embedding, "api", AiFormatName::OpenaiEmbeddings),
];

/// The keys of an action that a model score's api may not have: its call is not one (D1235).
const NOT_ON_A_MODEL_API: [&str; 6] = ["expect", "save", "cleanup", "poll", "stream", "cache"];

/// The inputs a rubric may need that an entry gives only when it writes them, with the entry a fix
/// inserts: the answer is the one scored, and `contexts` defaults to `${response.ai.contexts}`.
const WRITTEN: [(RubricInput, &str); 2] =
    [(RubricInput::Question, "question: ${var.question}"), (RubricInput::Reference, "reference: ${var.reference}")];

/// `conversation`, which defaults to `${response.ai.messages}`, and the entry a fix inserts when
/// the api scored has no `ai` block to give it.
const CONVERSATION: (RubricInput, &str) = (RubricInput::Conversation, "conversation: ${var.conversation}");

/// The key each mode needs.
const MODE_KEYS: [(JudgeMode, &str); 2] = [(JudgeMode::Reference, "reference"), (JudgeMode::Pairwise, "against")];

/// Who asks a model api with a prompt it builds: a model score, or a loop's simulated user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    /// A `judge` or `embedding` score.
    Score(ScorerName),
    /// A `loop.user` (D1371).
    User,
    /// A `paraphrase` pipe (D1461).
    Paraphrase,
}

impl Asker {
    /// Who asks, as a message names it: "a `judge` score", "a simulated user".
    pub fn who(self) -> String {
        match self {
            Self::Score(scorer) => format!("a `{}` score", scorer.key()),
            Self::User => "a simulated user".to_owned(),
            Self::Paraphrase => "a `paraphrase` pipe".to_owned(),
        }
    }

    /// The format the fix for an api with no `ai` block writes.
    fn format(self) -> AiFormatName {
        let Self::Score(scorer) = self else { return AiFormatName::OpenaiChat };
        MODEL_APIS.iter().find(|(name, ..)| *name == scorer).map_or(AiFormatName::OpenaiChat, |(.., format)| *format)
    }
}

/// The key `scorer` names its api with; `None` for a scorer that asks no api.
pub fn api_key(scorer: ScorerName) -> Option<&'static str> {
    MODEL_APIS.iter().find(|(name, ..)| *name == scorer).map(|(_, key, _)| *key)
}

/// The model scorer of the entry `node` and the api reference it writes.
pub fn named(node: &Node) -> Option<(ScorerName, &Node)> {
    let scorer = ScorerName::from_key(project::text(node, "scorer")?)?;
    Some((scorer, node.get(api_key(scorer)?)?))
}

/// Every api a model score, a loop's simulated user or a `paraphrase` names, by full ID, with who
/// names it first.
pub type ModelApis = BTreeMap<String, Asker>;

/// Every api a model score, a loop's simulated user or a `paraphrase` names, by full ID, with
/// who names it first: the scores, then the users, then the paraphrases. The link finds them once
/// and hands them to each check that needs them.
pub fn model_apis(project: &Project<'_>, reads: &[TemplateReads<'_>]) -> ModelApis {
    let mut found = BTreeMap::new();
    for source in &project.sources {
        for entry in scores::entries(source) {
            let Some((scorer, written)) = named(&entry.value) else { continue };
            let Some(text) = written.as_str().filter(|text| !text.contains("${")) else { continue };
            found.entry(source.resolve(text)).or_insert(Asker::Score(scorer));
        }
    }
    for full in super::sim_user::user_apis(project) {
        found.entry(full).or_insert(Asker::User);
    }
    for full in super::asks::asked_apis(project, reads) {
        found.entry(full).or_insert(Asker::Paraphrase);
    }
    found
}

pub fn check(project: &Project<'_>, data: &Data<'_>, models: &ModelApis) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        for (entry, answers) in scores::answered(project, source) {
            diagnostics.extend(problems(project, data.rubrics(), (source, &entry.value, answers)));
        }
    }
    for (full, asker) in models {
        let Some(item) = project.apis.get(full) else { continue };
        diagnostics.extend(unfit(project, *item, *asker));
    }
    diagnostics
}

/// The problems of one entry, `node`, when it is a model score; `answers` is what the api it
/// scores answers with, when that is known.
fn problems(
    project: &Project<'_>,
    rubrics: &Rubrics,
    (source, node, answers): (&Source<'_>, &Node, Option<Answers>),
) -> Vec<Diagnostic> {
    let Some((scorer, written)) = named(node) else { return Vec::new() };
    let mut found = Vec::new();
    match api(project, (source, written)) {
        Ok(Some(item)) => found.extend(format(project, (source, node, scorer), item)),
        Ok(None) => {}
        Err(problem) => found.push(*problem),
    }
    if scorer == ScorerName::Judge {
        found.extend(modes(source, node));
        found.extend(rubric(rubrics, (source, node, answers)));
    }
    found
}

/// The api `written` names; V2302 when it is a template, V2003 when no api has its ID.
fn api<'a>(
    project: &Project<'a>,
    (source, written): (&Source<'_>, &Node),
) -> Result<Option<Item<'a>>, Box<Diagnostic>> {
    let Some(text) = written.as_str() else { return Ok(None) };
    if text.contains("${") {
        return Err(Box::new(templated(written)));
    }
    if let Some(unknown) = refs::api(project, (source, written)) {
        return Err(Box::new(unknown));
    }
    Ok(project.apis.get(&source.resolve(text)).copied())
}

/// V2302 at a `judge`, `api` or `rubric` written as a template.
pub fn templated(written: &Node) -> Diagnostic {
    Diagnostic::new(Code::V2302, written.span, "a model score names its api and rubric literally")
        .label("a template")
        .help("write the ID, such as `judges#strict` or `faithfulness`: what judges a score is known at `vc check`")
}

/// The `ai.format` the api `node` reads its answers with, its own or its file's.
fn ai_format(project: &Project<'_>, source: &Source<'_>, node: &Node) -> Option<AiFormatName> {
    let blocks = ai_blocks(project, source, node)?;
    blocks
        .iter()
        .flatten()
        .find_map(|block| block.get("format"))
        .and_then(Node::as_str)
        .and_then(AiFormatName::from_key)
}

/// V2219 when the format of `item`, the api the entry `node` names, cannot give what it asks.
fn format(
    project: &Project<'_>,
    (source, node, scorer): (&Source<'_>, &Node, ScorerName),
    item: Item<'_>,
) -> Vec<Diagnostic> {
    let Some(format) = ai_format(project, project.source(item), item.node) else { return Vec::new() };
    let mut found = Vec::new();
    let asked = node.entry("logprobs").filter(|entry| {
        entry.value.as_scalar().is_some_and(|value| value.kind == ScalarKind::Bool && value.text == "true")
    });
    if let Some(entry) = asked.filter(|_| !format.reads_logprobs()) {
        found.push(no_logprobs(source, node, (entry, format)));
    }
    let written = node.get("api").filter(|_| scorer == ScorerName::Embedding);
    if let Some(written) = written.filter(|_| !answers_vectors(project, item, format)) {
        let message = if format == AiFormatName::Custom {
            "the `custom` format's `paths` read no `vectors`, which an `embedding` score compares".to_owned()
        } else {
            format!("the `{}` format reads no vectors, which an `embedding` score compares", format.key())
        };
        let diagnostic = Diagnostic::new(Code::V2219, written.span, message).label("an api that answers no vectors");
        found.push(diagnostic.help(
            "name an api with `ai: {format: openai-embeddings}`, or a `custom` one whose `paths.vectors` says where the vectors are",
        ));
    }
    found
}

/// Whether the api `item` answers vectors: its format reads them, or it is `custom` and the
/// `paths` it reads (its own, else its file's) give `vectors` (D1243).
fn answers_vectors(project: &Project<'_>, item: Item<'_>, format: AiFormatName) -> bool {
    if format != AiFormatName::Custom {
        return format.reads_vectors();
    }
    let blocks = ai_blocks(project, project.source(item), item.node);
    let paths = blocks.and_then(|blocks| blocks.into_iter().flatten().find_map(|block| block.get("paths")));
    paths.is_some_and(|paths| paths.get("vectors").is_some())
}

/// V2219 at `logprobs: true` on a judge whose format reads none, with the fix that samples instead.
fn no_logprobs(source: &Source<'_>, node: &Node, (entry, format): (&Entry, AiFormatName)) -> Diagnostic {
    let message = format!("the `{}` format reads no logprobs", format.key());
    let diagnostic = Diagnostic::new(Code::V2219, entry.value.span, message)
        .label("the judge cannot give them")
        .help("logprobs are read from `openai-chat`, `openai-responses` and `gemini`; with another judge, sample it: `samples: 20` averages twenty verdicts");
    if node.get("samples").is_some() {
        return diagnostic;
    }
    let range = entry.key_span.start.offset..entry.value.span.end.offset;
    let edit = TextEdit { file: source.file, range, new_text: "samples: 20".to_owned() };
    diagnostic.fix(Fix::suggested("Sample the judge 20 times", vec![edit]))
}

/// V2219 for each way `item`, an api `asker` names, cannot serve it.
fn unfit(project: &Project<'_>, item: Item<'_>, asker: Asker) -> Vec<Diagnostic> {
    let (source, node) = (project.source(item), item.node);
    let at = node.get("id").map_or(node.span, |id| id.span);
    let who = asker.who();
    let actions = NOT_ON_A_MODEL_API.iter().filter_map(|key| node.entry(key));
    let mut found: Vec<Diagnostic> = actions.map(|entry| action_key(source, entry, &who)).collect();
    if !Answers::of(project, source, node).ai {
        found.push(no_ai(project, (source, node), (at, asker)));
    }
    if !reads_prompt(source, node) {
        let message = format!("the api {who} names reads no `${{prompt…}}`");
        let diagnostic = Diagnostic::new(Code::V2219, at, message).label("sends nothing of the prompt");
        found.push(diagnostic.help("its request carries the prompt vc builds: write `${prompt.messages}`, or `${prompt.system}` and `${prompt.user}`, in a judge's body, `${prompt.texts}` in an embeddings api's, `${prompt.messages}` or `${prompt.system}` and `${prompt.turns}` in a simulated user's"));
    }
    found
}

/// V2219 at a key a model score's or simulated user's api may not have, with the fix that drops
/// it.
fn action_key(source: &Source<'_>, entry: &Entry, who: &str) -> Diagnostic {
    let message = format!("the api {who} names has `{}`", entry.key);
    let diagnostic = Diagnostic::new(Code::V2219, entry.key_span, message).label("not on a model api").help(
        "a model score's or simulated user's call is not an action: vc reads its answer, and nothing checks, saves or undoes it",
    );
    remove_fix(diagnostic, source, entry)
}

/// V2219 at a model api with no `ai` block; the fix adds one when its type takes it.
fn no_ai(
    project: &Project<'_>,
    (source, node): (&Source<'_>, &Node),
    (at, asker): (vc_model::SourceSpan, Asker),
) -> Diagnostic {
    let format = asker.format();
    let message = format!("the api {} names has no `ai` block", asker.who());
    let diagnostic = Diagnostic::new(Code::V2219, at, message)
        .label("its answer cannot be read")
        .help(format!("add `ai: {{format: {}}}` with the format the api answers in, on it or its file", format.key()));
    let takes = node.get("ai").is_none() && takes_ai(project.protocol(source.root, node));
    match project::first_key(source, node, &format!("ai: {{format: {}}}", format.key())).filter(|_| takes) {
        Some(edit) => diagnostic.fix(Fix::suggested(format!("Add `ai: {{format: {}}}`", format.key()), vec![edit])),
        None => diagnostic,
    }
}

/// Whether the request of the api `node` reads `${prompt…}`.
fn reads_prompt(source: &Source<'_>, node: &Node) -> bool {
    let mut references = Vec::new();
    source.pieces(node.span, &[]).for_each(|piece| piece_refs(piece, &mut references));
    references.iter().any(|reference| reference.ns == Namespace::Prompt)
}

/// The mode of the `judge` entry `node`; `single` unless it writes another.
fn mode_of(node: &Node) -> JudgeMode {
    project::text(node, "mode").and_then(JudgeMode::from_key).unwrap_or(JudgeMode::Single)
}

/// V1005 for the key the entry's mode needs, V1004 at `against` outside `pairwise` mode.
fn modes(source: &Source<'_>, node: &Node) -> Vec<Diagnostic> {
    let mode = mode_of(node);
    let subject = format!("a `judge` score in `{}` mode", mode.key());
    let needed = MODE_KEYS.iter().filter(|(needs, key)| *needs == mode && node.get(key).is_none());
    let mut found: Vec<Diagnostic> =
        needed.map(|(_, key)| shape_check::missing_key(node, shapes::score_entry(), (key, Some(&subject)))).collect();
    if let Some(entry) = node.entry("against").filter(|_| mode != JudgeMode::Pairwise) {
        let diagnostic =
            Diagnostic::new(Code::V1004, entry.key_span, format!("`against` does not apply in `{}` mode", mode.key()))
                .label("only in `pairwise` mode")
                .help("`against` is the answer a `pairwise` judge compares with: write `mode: pairwise`, or remove it");
        found.push(remove_fix(diagnostic, source, entry));
    }
    found
}

/// V2302 at a templated `rubric`, V2220 at one no rubric has or whose needs the entry leaves out.
fn rubric(rubrics: &Rubrics, (source, node, answers): (&Source<'_>, &Node, Option<Answers>)) -> Vec<Diagnostic> {
    let Some(written) = node.get("rubric") else { return Vec::new() };
    let Some(id) = written.as_str() else { return Vec::new() };
    if id.contains("${") {
        return vec![templated(written)];
    }
    match rubrics.get(id) {
        Lookup::Read(rubric) => needs((source, answers), (node, written), &rubric),
        Lookup::Pending => Vec::new(),
        Lookup::Unknown => vec![unknown(rubrics, written, id)],
    }
}

/// V2220 at a rubric ID no rubric has, with the close IDs.
fn unknown(rubrics: &Rubrics, written: &Node, id: &str) -> Diagnostic {
    let diagnostic = Diagnostic::new(Code::V2220, written.span, format!("no rubric has the ID `{id}`"))
        .label("not a preset or a file under `rubrics/`");
    let known = rubrics.ids();
    suggest::hint(diagnostic, &Misspelling { word: id, span: written.span, known: &known })
}

/// V2220 at `rubric` for each input it needs that the entry `node` does not give: a written
/// one, and `conversation` when the api it scores has no `ai` block, so no
/// `${response.ai.messages}` stands in for it (D1475).
fn needs(
    (source, answers): (&Source<'_>, Option<Answers>),
    (node, written): (&Node, &Node),
    rubric: &Rubric,
) -> Vec<Diagnostic> {
    let given_by_mode = |input: RubricInput| input == RubricInput::Reference && mode_of(node) == JudgeMode::Reference;
    let unread = answers.is_some_and(|answers| !answers.ai);
    let conversation = std::iter::once(CONVERSATION).filter(|_| unread);
    let missing = WRITTEN.iter().copied().chain(conversation);
    let missing = missing.filter(|(input, _)| rubric.needs.contains(input) && node.get(input.key()).is_none());
    let missing = missing.filter(|(input, _)| !given_by_mode(*input));
    missing.map(|(input, entry)| needed(source, (node, written), (rubric, input, entry))).collect()
}

fn needed(
    source: &Source<'_>,
    (node, written): (&Node, &Node),
    (rubric, input, entry): (&Rubric, RubricInput, &str),
) -> Diagnostic {
    let (id, key) = (rubric.id.as_str(), input.key());
    let diagnostic = Diagnostic::new(
        Code::V2220,
        written.span,
        format!("the rubric `{id}` needs `{key}`, which the entry does not give"),
    )
    .label(format!("needs `{key}`"))
    .help(format!("add `{key}` to the entry, such as `{entry}`"));
    match project::first_key(source, node, entry) {
        Some(edit) => diagnostic.fix(Fix::suggested(format!("Add `{key}`"), vec![edit])),
        None => diagnostic,
    }
}

#[cfg(test)]
#[path = "model_scores_tests.rs"]
mod tests;
