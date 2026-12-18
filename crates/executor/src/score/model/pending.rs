//! A call's model and plugin scores, read while its render is at hand (D1232, D1244, D1407):
//! each entry's `of` and keys rendered and masked, so the driver that sends their calls holds
//! owned values only. The two kinds are two lists, driven one after the other.

use serde_json::{Map, Value};
use vc_model::{Check, Matcher, Program, RubricInput, ScoreSpec, TemplateValue};

use super::judge;
use crate::score::plugin;
use crate::{Nested, Render};

/// The key a judge reads its contexts from, and the answer's field it defaults to.
const CONTEXTS: &str = "contexts";
/// The key a judge reads the conversation from (D1475); `response.ai.messages` by default.
const CONVERSATION: &str = "conversation";

/// The model and plugin scores of one call, ready for [`Pending::drive`].
pub struct Pending {
    pub(super) nested: Nested,
    pub(super) entries: Vec<Entry>,
    pub(super) plugins: Vec<plugin::Entry>,
}

/// One model score: where its check is among the call's, its entry, and its `of` and keys
/// rendered and masked, or why they did not render.
pub(super) struct Entry {
    pub at: usize,
    pub spec: ScoreSpec,
    pub read: Result<Read, String>,
}

/// An entry's `of` and keys, rendered and masked.
pub(super) struct Read {
    pub of: Value,
    pub config: Map<String, Value>,
}

impl Pending {
    /// The model and plugin scores among `checks`, rendered by `render` against `response`, the
    /// call's `response` root, and sent through `nested`; `None` when there are none.
    pub fn new(render: &Render<'_>, checks: &[Check], (response, nested): (&Value, &Nested)) -> Option<Self> {
        let model = |(at, check): (usize, &Check)| {
            let Matcher::Score(spec) = &check.matcher else { return None };
            (spec.scorer.settles_later() && spec.plugin.is_none()).then(|| Entry {
                at,
                spec: ScoreSpec::clone(spec),
                read: read(render, spec, (response, nested)),
            })
        };
        let entries: Vec<Entry> = checks.iter().enumerate().filter_map(model).collect();
        let plugins = plugin::entries(render, checks);
        let none = entries.is_empty() && plugins.is_empty();
        (!none).then(|| Self { nested: nested.clone(), entries, plugins })
    }

    /// What asking the call's plugins needs, from the run's.
    pub(super) fn asker(&self) -> plugin::Asker {
        let nested = &self.nested;
        plugin::Asker::new(nested.scoring().cloned(), nested.limits().clone(), nested.shared_redactor())
    }
}

/// `spec`'s `of` and keys, rendered and masked (D1244). A judge whose rubric needs `contexts`
/// and that does not write it reads the answer's `response.ai.contexts` (D1269); one whose rubric
/// needs `conversation` reads `response.ai.messages` when it does not write it, and the list is
/// read into rows through the scored api's format (D1475).
fn read(render: &Render<'_>, spec: &ScoreSpec, (response, nested): (&Value, &Nested)) -> Result<Read, String> {
    let masked = |value: Value| render.redactor().value(value);
    let rendered = |value: &TemplateValue| render.value(value).map(masked).map_err(|error| error.message);
    let of = rendered(&spec.of)?;
    let mut config = spec
        .config
        .iter()
        .map(|(key, value)| Ok((key.clone(), rendered(value)?)))
        .collect::<Result<Map<_, _>, String>>()?;
    let answered = response.pointer("/ai/contexts").filter(|contexts| !contexts.is_null());
    if let Some(contexts) =
        answered.filter(|_| needs(render.program(), spec, RubricInput::Contexts) && !config.contains_key(CONTEXTS))
    {
        config.insert(CONTEXTS.to_owned(), masked(contexts.clone()));
    }
    if needs(render.program(), spec, RubricInput::Conversation) {
        let answered = || response.pointer("/ai/messages").filter(|messages| !messages.is_null()).cloned().map(masked);
        if let Some(conversation) = config.get(CONVERSATION).cloned().or_else(answered) {
            let format = nested.format();
            let text = judge::conversation_text(&conversation, format.as_ref().and_then(|format| format.turns()))?;
            config.insert(CONVERSATION.to_owned(), Value::String(text));
        }
    }
    Ok(Read { of, config })
}

/// Whether `spec` is a judge whose rubric reads `input`.
fn needs(program: &Program, spec: &ScoreSpec, input: RubricInput) -> bool {
    let rubric = spec.model.as_ref().and_then(|model| model.rubric.as_ref()).and_then(|id| program.rubrics.get(id));
    rubric.is_some_and(|rubric| rubric.needs.contains(&input))
}
