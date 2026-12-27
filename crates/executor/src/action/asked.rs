//! A call's asking pipes answered before it renders for real (D1448, D1462): a call the compiler
//! marked `asks` renders its request once collecting what its `paraphrase` pipes ask, gets each
//! rewrite through [`crate::ask::rounds`], and gives the answers, with the fake values that render
//! drew, to the render that sends. A rewrite that cannot be made fails the call before anything
//! is sent (V5159). An unmarked call renders once, as before.

use std::sync::Arc;

use vc_diagnostics::Code;
use vc_model::{AskedNote, Failure};
use vc_template::Ask;

use super::{CallExecutor, Nested, called};
use crate::ask::{self, AskMemo};
use crate::{ActionRequest, Render, Saved};

/// What the render that sends reads besides its scope: the answers to its asking pipes and the
/// fake values drawn while they were collected.
#[derive(Debug, Default)]
pub(in crate::action) struct Rewritten {
    answers: AskMemo,
    fakes: Saved,
    /// What reports keep of each answer (D1468).
    pub(in crate::action) notes: Vec<AskedNote>,
    /// The call's URL, when its api reflects: rendered once, to ask the server, and bound and
    /// sent to as it is (D1770).
    pub(in crate::action) url: Option<http::Uri>,
}

impl Rewritten {
    /// Gives `render` these answers and fake values.
    pub(in crate::action) fn apply(self, render: &mut Render<'_>) {
        if !self.answers.is_empty() {
            render.remembering(self.fakes);
            render.answers = self.answers;
        }
    }
}

impl CallExecutor {
    /// The answers to the asking pipes `request`'s call renders; none for a call not marked
    /// `asks`.
    ///
    /// # Errors
    ///
    /// V5159: a rewrite could not be made, naming why.
    pub(in crate::action) async fn rewritten(&self, request: &ActionRequest) -> Result<Rewritten, Failure> {
        if !request.cx.action(request.action).is_some_and(|action| action.asks) {
            return Ok(Rewritten::default());
        }
        let nested = Nested::new(Arc::clone(&request.cx), self.clone(), request.action);
        let mut fakes = Saved::new();
        let (answers, notes) =
            ask::rounds(&nested, |memo| self.collect(request, memo, &mut fakes)).await.map_err(|why| unmade(&why))?;
        Ok(Rewritten { answers, fakes, notes, url: None })
    }

    /// What rendering `request`'s call with `memo`, which collects, asks that has no answer; the
    /// fake values it drew are kept in `fakes`. A render that fails stops collecting: the render
    /// that sends reports it.
    fn collect(&self, request: &ActionRequest, memo: AskMemo, fakes: &mut Saved) -> Vec<Ask> {
        let Ok(mut render) = Render::new(request) else { return Vec::new() };
        render.remembering(fakes.clone());
        render.answers = memo;
        let cx = &request.cx;
        let Some(action) = cx.action(request.action) else { return Vec::new() };
        let Some(api) = called(&cx.program, action) else { return Vec::new() };
        drop(self.ready(cx, &mut render, (request.action, action, api, None)));
        let asked = render.answers.take_asked();
        *fakes = render.into_memo();
        asked
    }
}

/// A rewrite that could not be made, as the call's V5159 failure.
fn unmade(why: &str) -> Failure {
    Failure::new(format!("paraphrase: {why}")).with_code(Code::V5159.to_string())
}

#[cfg(test)]
#[path = "asked_tests.rs"]
mod tests;
