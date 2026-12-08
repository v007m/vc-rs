//! The `.proto` files a compile was given, as `protox` reads them (D782): an import names a file
//! under one of the config's `grpc.protoRoots`, else one of the well-known types `protox` bundles.
//! Nothing is read from disk here (D132); the engine preloaded every text.

use std::collections::BTreeMap;
use std::sync::Arc;

use miette::Diagnostic as _;
use prost_reflect::DescriptorPool;
use protox::Compiler;
use protox::file::{ChainFileResolver, File, FileResolver, GoogleFileResolver};

/// The `.proto` texts by project path, and the roots an import name is looked up under.
#[derive(Debug, Default)]
pub struct Tree {
    texts: BTreeMap<String, String>,
    roots: Vec<String>,
}

/// Why a `.proto` does not build: what `protox` said, and the project path and byte range it
/// points at, when it points at one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    pub message: String,
    pub at: Option<(String, std::ops::Range<usize>)>,
}

impl Tree {
    /// The tree of `texts` (project path to text), with imports looked up under `roots`.
    pub const fn new(texts: BTreeMap<String, String>, roots: Vec<String>) -> Self {
        Self { texts, roots }
    }

    /// The project path of the file an import `name` reaches: the first root that has it.
    pub fn path(&self, name: &str) -> Option<&str> {
        let paths = self.roots.iter().map(|root| joined(root, name));
        paths.into_iter().find_map(|path| self.texts.get_key_value(&path).map(|(path, _)| path.as_str()))
    }

    /// The descriptors of the file `name` and everything it imports.
    ///
    /// # Errors
    ///
    /// [`Broken`] for the first problem `protox` finds.
    pub fn build(self: &Arc<Self>, name: &str) -> Result<DescriptorPool, Broken> {
        let mut chain = ChainFileResolver::new();
        chain.add(Shared(Arc::clone(self)));
        chain.add(GoogleFileResolver::new());
        let mut compiler = Compiler::with_file_resolver(chain);
        compiler.include_imports(true);
        match compiler.open_file(name) {
            Ok(_) => Ok(compiler.descriptor_pool()),
            Err(error) => Err(self.broken(&error)),
        }
    }

    /// `error` as a [`Broken`], pointing at the file and the first span it names.
    fn broken(&self, error: &protox::Error) -> Broken {
        let path = error.file().and_then(|name| self.path(name)).map(str::to_owned);
        let mut labels = error.labels().into_iter().flatten();
        let range = labels.next().map(|label| label.offset()..label.offset() + label.len());
        Broken { message: error.to_string(), at: path.map(|path| (path, range.unwrap_or(0..0))) }
    }
}

/// `name` under `root`; the root `.` or an empty one is the project root.
pub fn joined(root: &str, name: &str) -> String {
    let root = root.trim_end_matches('/');
    if root.is_empty() || root == "." { name.to_owned() } else { format!("{root}/{name}") }
}

/// The import name of `path` when it is under `root`.
pub fn inside<'p>(root: &str, path: &'p str) -> Option<&'p str> {
    let root = root.trim_end_matches('/');
    if root.is_empty() || root == "." {
        return Some(path);
    }
    path.strip_prefix(root)?.strip_prefix('/')
}

/// The tree as `protox` resolves files: by import name, never from disk.
struct Shared(Arc<Tree>);

impl FileResolver for Shared {
    fn open_file(&self, name: &str) -> Result<File, protox::Error> {
        let text = self.0.path(name).and_then(|path| self.0.texts.get(path));
        let text = text.ok_or_else(|| protox::Error::file_not_found(name))?;
        File::from_source(name, text)
    }
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
