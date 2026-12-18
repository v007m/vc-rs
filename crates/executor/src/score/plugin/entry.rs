//! A call's plugin scores, read while its render is at hand (D1401, D1407): each entry's `of` and
//! keys rendered and masked by the built-in masking, so the driver holds owned values only and
//! no secret value, hidden value or credential reaches a plugin. An image or audio `of` given
//! as data is binary and is not masked; a media URL is, as text is.

use serde_json::{Map, Value};
use vc_model::{Check, Matcher, PluginScoreRef, PluginScorerOf, ScoreSpec, TemplateValue};

use crate::{Redactor, Render};

/// One plugin score: where its check is among the call's, its entry, the plugin and scorer it
/// names, and its `of` and keys rendered and masked, or why they did not render.
pub struct Entry {
    pub at: usize,
    pub spec: ScoreSpec,
    pub plugin: PluginScoreRef,
    pub read: Result<Read, String>,
}

/// An entry's `of` and keys, rendered and masked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub of: Value,
    pub config: Map<String, Value>,
}

/// The plugin scores among `checks`, rendered by `render`.
pub fn entries(render: &Render<'_>, checks: &[Check]) -> Vec<Entry> {
    let plugin = |(at, check): (usize, &Check)| {
        let Matcher::Score(spec) = &check.matcher else { return None };
        let plugin = spec.plugin.clone()?;
        let read = read(render, spec, plugin.of);
        Some(Entry { at, spec: ScoreSpec::clone(spec), plugin, read })
    };
    checks.iter().enumerate().filter_map(plugin).collect()
}

/// `spec`'s `of` and keys, rendered and masked by the built-in masking.
fn read(render: &Render<'_>, spec: &ScoreSpec, kind: PluginScorerOf) -> Result<Read, String> {
    let rendered = |value: &TemplateValue| render.value(value).map_err(|error| error.message);
    let of = rendered(&spec.of)?;
    let config = spec
        .config
        .iter()
        .map(|(key, value)| Ok((key.clone(), rendered(value)?)))
        .collect::<Result<Map<_, _>, String>>()?;
    Ok(masked(render.redactor(), kind, Read { of, config }))
}

/// `read` with every secret value, hidden value and credential masked; an `of` of `kind` that
/// is media data is left as it is.
pub fn masked(redactor: &Redactor, kind: PluginScorerOf, read: Read) -> Read {
    let Read { of, config } = read;
    let of = if is_data(kind, &of) { of } else { redactor.value(of) };
    let config = config.into_iter().map(|(key, value)| (key, redactor.value(value))).collect();
    Read { of, config }
}

/// Whether `of`, an `of` of `kind`, is media data: an image or audio `of` that is no URL, which
/// masking would corrupt.
pub fn is_data(kind: PluginScorerOf, of: &Value) -> bool {
    let media = matches!(kind, PluginScorerOf::Image | PluginScorerOf::Audio);
    let url = of.as_str().is_some_and(|text| text.starts_with("https://") || text.starts_with("http://"));
    media && !url
}

#[cfg(test)]
#[path = "entry_tests.rs"]
mod tests;
