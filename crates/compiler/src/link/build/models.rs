//! The model scores' [`ModelRef`]s (D1232): the api a `judge` or `embedding` entry names, and a
//! judge's rubric, resolved as the checks are read. Each rubric a judge grades against is added
//! to the program, so the executor needs no files (D1236).

use vc_model::{ApiId, Expect, Matcher, ModelRef, Origin, RubricId, ScoreSpec, TemplateValue};
use vc_parser::Node;

use super::{Build, Built, expect};
use crate::link::model_scores;
use crate::link::project::Source;
use crate::link::rubrics::Lookup;

impl<'a> Build<'_, 'a> {
    /// The checks `node` writes, each naming `origin`, with every model score's api and rubric
    /// resolved.
    pub(super) fn expect(&mut self, source: &Source<'a>, node: Option<&Node>, origin: Origin) -> Built<Expect> {
        let mut expect = expect::read((source, &self.project.plugin_scorers), node, origin);
        for check in &mut expect.checks {
            if let Matcher::Score(spec) = &mut check.matcher {
                spec.model = self.model(source, spec)?;
            }
        }
        Ok(expect)
    }

    /// The api and rubric `spec` names, taken out of its settings; `None` for a scorer that asks no
    /// api.
    fn model(&mut self, source: &Source<'a>, spec: &mut ScoreSpec) -> Built<Option<ModelRef>> {
        let Some(key) = model_scores::api_key(spec.scorer) else { return Ok(None) };
        let Some(written) = spec.config.shift_remove(key).and_then(literal) else { return Ok(None) };
        let api = ApiId::new(self.sym(&source.resolve(&written))?);
        let rubric = spec.config.shift_remove("rubric").and_then(literal).map(|id| self.rubric(&id));
        Ok(Some(ModelRef { api, rubric }))
    }

    /// The rubric `id`, added to the program once it is read.
    fn rubric(&mut self, id: &str) -> RubricId {
        if let Lookup::Read(rubric) = self.data.rubrics().get(id) {
            self.builder.rubric(rubric);
        }
        RubricId::new(id)
    }
}

/// The text of `value` when it is a literal one.
fn literal(value: TemplateValue) -> Option<String> {
    let TemplateValue::String(template) = value else { return None };
    template.as_literal().map(str::to_owned)
}
