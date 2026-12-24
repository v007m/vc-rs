//! The Call tab's work (D1573, D1592): the project's apis, and one call through `Engine::call`,
//! which stores it as an adhoc run (D478).

use vc_engine::{CallRequest, Engine, EngineError, ListKind, ListRequest};

use crate::screen::Update;

/// The project's apis, as `vc list apis` has them.
pub fn apis(engine: &Engine) -> Update {
    match engine.list(&ListRequest { kind: ListKind::Apis, ..ListRequest::default() }) {
        Ok(listed) => Update::Apis(listed.items),
        Err(error) => Update::ApisFailed(error.to_string()),
    }
}

/// What `request` got, or why it was refused and what to do about it.
pub async fn called(engine: &Engine, request: &CallRequest) -> Update {
    match engine.call(request).await {
        Ok(report) => Update::Called(Box::new(report)),
        Err(error) => refused(&error),
    }
}

/// The refusal of a call: the error, then its `help:` when it has one.
fn refused(error: &EngineError) -> Update {
    Update::CallFailed { reason: error.to_string(), help: error.help() }
}
