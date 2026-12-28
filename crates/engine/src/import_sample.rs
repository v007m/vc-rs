//! An engine over files in memory for the import tests, and what they read from its changes.

use std::sync::Arc;

use vc_interfaces::SourceProvider;
use vc_model::HttpResponse;
use vc_testkit::{FakeTransport, FakeVcs, MemorySources};

use crate::sample::builder;
use crate::{Changes, Engine, EngineError};

/// An engine over `files` (path, text) whose transport gives `answers` in turn.
pub fn engine(files: &[(&str, &str)], answers: Vec<HttpResponse>) -> Engine {
    let files: Vec<(&str, &[u8])> = files.iter().map(|(path, text)| (*path, text.as_bytes())).collect();
    let sources: Arc<dyn SourceProvider> = Arc::new(MemorySources::new(&files));
    let transport = FakeTransport::scripted(answers.into_iter().map(Ok).collect());
    builder(FakeVcs::default()).sources(sources).transport(Arc::new(transport)).build().unwrap()
}

/// The text `changes` writes at `path`, empty when it writes none there.
pub fn file<'c>(changes: &'c Changes, path: &str) -> &'c str {
    changes.files.iter().find(|file| file.path == path).map_or("", |file| file.after.as_str())
}

/// The reason and help of a refused edit.
pub fn refusal(result: Result<Changes, EngineError>) -> (String, String) {
    match result {
        Err(EngineError::Edit { reason, help }) => (reason, help.unwrap_or_default()),
        other => panic!("expected a refusal: {other:?}"),
    }
}
