//! The Load tab's reads: the project's load scenarios.

use vc_engine::{Engine, FileKind, ListKind, ListRequest};

use crate::screen::Update;

/// The project's load scenarios: the load files `vc list files` lists.
pub fn scenarios(engine: &Engine) -> Update {
    match engine.list(&ListRequest { kind: ListKind::Files, ..ListRequest::default() }) {
        Ok(report) => {
            Update::Scenarios(report.items.into_iter().filter(|file| file.kind() == Some(FileKind::Load)).collect())
        }
        Err(error) => Update::ScenariosFailed(error.to_string()),
    }
}
