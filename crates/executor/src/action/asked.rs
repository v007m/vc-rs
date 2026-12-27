//! A call's asking pipes answered before it renders for real (D1448, D1462): a call the compiler
//! marked `asks` renders its request once collecting what its `paraphrase` pipes ask, gets each
//! rewrite through [`crate::ask::rounds`], and gives the answers, with the fake values that render
//! drew, to the render that sends. A rewrite that cannot be made fails the call before anything
//! is sent (V5159). An unmarked call renders once, as before.

use std::sync::Arc;

use vc_diagnostics::Code;
use vc_model::{AskedNote, Failure};
use vc_template::Ask;

use super::{CallExecutor, Nested, ReflectedAt, called, request};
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
    /// The call's URL, when its api reflects: rendered once, to find its server's reflection,
    /// and bound and sent to as it is (D1770); `Debug` does not show it (D1807).
    pub(in crate::action) url: Option<ReflectedAt>,
}

impl Rewritten {
    /// Gives `render` these answers and fake values.
    pub(in crate::action) fn apply(self, render: &mut Render<'_>) {
        render.remembering(self.fakes);
        if !self.answers.is_empty() {
            render.answers = self.answers;
        }
    }

    /// A render of `request`'s action that reads these answers and fake values, which stay here.
    ///
    /// # Errors
    ///
    /// The instance's example row does not render.
    pub(in crate::action) fn render<'r>(&self, request: &'r ActionRequest) -> Result<Render<'r>, Failure> {
        let mut render = Render::new(request).map_err(request::failed)?;
        render.remembering(self.fakes.clone());
        render.answers = self.answers.copied();
        Ok(render)
    }

    /// Keeps the fake values `render` drew, and `url`, the call's URL it rendered (D1771).
    pub(in crate::action) fn keep(&mut self, render: Render<'_>, url: http::Uri) {
        self.fakes = render.into_memo();
        self.url = Some(url.into());
    }
}

impl CallExecutor {
    /// What `request`'s call renders with besides its scope (D1771): the answers to its asking
    /// pipes, the fake values drawn and, when its api reflects, its URL, rendered with those
    /// answers and values, whose server's reflection was asked. The request is collected again
    /// once the server has answered, since a call not yet bound to its rpc renders no body.
    ///
    /// # Errors
    ///
    /// V5159: a rewrite could not be made; or the URL does not render, or its server's
    /// reflection fails, as [`CallExecutor::reflected`] says.
    pub(in crate::action) async fn prepared(&self, request: &ActionRequest) -> Result<Rewritten, Failure> {
        let mut rewritten = self.rewritten(request, Rewritten::default()).await?;
        self.reflected(request, &mut rewritten).await?;
        self.rewritten(request, rewritten).await
    }

    /// `prior` with the answers to the asking pipes `request`'s call renders that it has none
    /// for, rendered at its URL when it has one; `prior` as it is for a call not marked `asks`.
    ///
    /// # Errors
    ///
    /// V5159: a rewrite could not be made, naming why.
    async fn rewritten(&self, request: &ActionRequest, prior: Rewritten) -> Result<Rewritten, Failure> {
        if !request.cx.action(request.action).is_some_and(|action| action.asks) {
            return Ok(prior);
        }
        let nested = Nested::new(Arc::clone(&request.cx), self.clone(), request.action);
        let Rewritten { answers, mut fakes, mut notes, url } = prior;
        let collect = |memo| self.collect((request, url.as_ref().map(ReflectedAt::url)), memo, &mut fakes);
        let (answers, more) = ask::rounds(&nested, answers, collect).await.map_err(|why| unmade(&why))?;
        notes.extend(more);
        Ok(Rewritten { answers, fakes, notes, url })
    }

    /// What rendering `request`'s call with `memo`, which collects, at `pinned` when it is
    /// given, asks that has no answer; the fake values it drew are kept in `fakes`. A render
    /// that fails stops collecting: the render that sends reports it.
    fn collect(
        &self,
        (request, pinned): (&ActionRequest, Option<&http::Uri>),
        memo: AskMemo,
        fakes: &mut Saved,
    ) -> Vec<Ask> {
        let Ok(mut render) = Render::new(request) else { return Vec::new() };
        render.remembering(fakes.clone());
        render.answers = memo;
        let cx = &request.cx;
        let Some(action) = cx.action(request.action) else { return Vec::new() };
        let Some(api) = called(&cx.program, action) else { return Vec::new() };
        drop(self.ready(cx, &mut render, (request.action, action, api, pinned)));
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
