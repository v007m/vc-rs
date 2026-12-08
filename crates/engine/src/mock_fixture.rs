//! The projects the `mock_*` unit tests compile.

use std::sync::Arc;
use std::sync::mpsc::Sender;

use vc_interfaces::{SourceError, SourceWriter};
use vc_model::{Api, ContentHash, Program, SourcePath};
use vc_testkit::{FakeVcs, MemorySources};

use crate::Engine;
use crate::sample::builder;

pub const CONFIG: (&str, &[u8]) = (
    "vibranium.config.yaml",
    b"syntaxVersion: 2\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n",
);

pub fn engine(files: &[(&str, &[u8])]) -> Engine {
    builder(FakeVcs::default()).sources(Arc::new(MemorySources::new(files))).build().unwrap()
}

/// The program of `api_file` (at `services/users/users.api.yaml`) and any other `files`.
pub fn program(api_file: &str, files: &[(&str, &[u8])]) -> Arc<Program> {
    let mut all = vec![CONFIG, ("services/users/users.api.yaml", api_file.as_bytes())];
    all.extend_from_slice(files);
    engine(&all).program().unwrap().0
}

/// The api whose full ID is `id`.
pub fn api<'p>(program: &'p Program, id: &str) -> &'p Api {
    program.apis.values().find(|api| program.str(api.id.sym()) == Some(id)).unwrap()
}

/// A writer that hands each write (path, text) to the test.
pub struct Written(pub Sender<(String, String)>);

impl SourceWriter for Written {
    fn write(&self, path: &SourcePath, text: &str) -> Result<(), SourceError> {
        let _ = self.0.send((path.as_str().to_owned(), text.to_owned()));
        Ok(())
    }

    fn write_unchanged(&self, path: &SourcePath, text: &str, _: Option<ContentHash>) -> Result<(), SourceError> {
        self.write(path, text)
    }

    fn remove(&self, path: &SourcePath) -> Result<(), SourceError> {
        Err(SourceError::Write { path: path.as_str().to_owned(), reason: "not here".to_owned() })
    }

    fn trash(&self, path: &SourcePath, _: ContentHash) -> Result<String, SourceError> {
        Err(SourceError::Write { path: path.as_str().to_owned(), reason: "not here".to_owned() })
    }
}
