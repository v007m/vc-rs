//! The `.proto` files of a `type: grpc` project (D782): the config's `grpc.protoRoots`, the
//! `grpc.proto` each api file names, and the descriptors of each, built once per compile.
//!
//! The engine reads every `.proto` under the roots when an api file names one ([`wanted`]);
//! until then a named file is unknown and nothing about it is checked.

#[cfg(test)]
mod import_tests;
mod tree;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use prost_reflect::DescriptorPool;
use vc_model::{FileKind, SourceFileId, SourceFiles, SourceSpan};
use vc_parser::Node;

pub use tree::{Broken, Tree, joined};

use crate::compile::numbered;
use crate::graphql::file_span;
use crate::link::{Listing, Project, Source};

/// The folder imports are looked up under when the config sets no `grpc.protoRoots`.
const DEFAULT_ROOT: &str = "proto";

/// Every `.proto` the compile was given, and the descriptors of each one an api file names.
pub struct Protos {
    tree: Arc<Tree>,
    ids: HashMap<String, SourceFileId>,
    built: BTreeMap<String, Result<DescriptorPool, Broken>>,
}

impl Protos {
    /// The `.proto` files among `files`, each one `project`'s api files name built.
    pub fn new(project: &Project<'_>, files: &SourceFiles) -> Self {
        let protos = numbered(files).filter(|(_, file)| is_proto(file.path.as_str()));
        let (mut texts, mut ids) = (BTreeMap::new(), HashMap::new());
        for (id, file) in protos {
            texts.insert(file.path.as_str().to_owned(), file.text.clone());
            ids.insert(file.path.as_str().to_owned(), id);
        }
        let tree = Arc::new(Tree::new(texts, roots(project)));
        let names: BTreeSet<&str> = api_files(project).filter_map(|source| Some(named(source)?.0)).collect();
        let given = names.into_iter().filter(|name| tree.path(name).is_some());
        let built = given.map(|name| (name.to_owned(), tree.build(name))).collect();
        Self { tree, ids, built }
    }

    /// What building the file an api file names by `name` gave; `None` when it was not given.
    pub fn built(&self, name: &str) -> Option<&Result<DescriptorPool, Broken>> {
        self.built.get(name)
    }

    /// Whether the compile was given the `.proto` at project path `path`.
    pub fn has(&self, path: &str) -> bool {
        self.ids.contains_key(path)
    }

    /// The project path of the file `name` reaches.
    pub fn path(&self, name: &str) -> Option<&str> {
        self.tree.path(name)
    }

    /// Where in its `.proto` `broken` points, when it points into a file the compile was given.
    pub fn span(&self, files: &SourceFiles, broken: &Broken) -> Option<SourceSpan> {
        let (path, at) = broken.at.as_ref()?;
        let id = *self.ids.get(path)?;
        Some(file_span(id, &files.get(id)?.text, at))
    }

    /// The descriptors of every file that builds, encoded, by its project path.
    pub fn encoded(&self) -> impl Iterator<Item = (String, Vec<u8>)> {
        let pools = self.built.iter().filter_map(|(name, built)| Some((self.path(name)?, built.as_ref().ok()?)));
        pools.map(|(path, pool)| (path.to_owned(), pool.encode_to_vec()))
    }
}

/// Whether `path` is a protocol buffers file.
#[must_use]
pub fn is_proto(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("proto"))
}

/// The config's `grpc.protoRoots`, else `[proto]`.
pub fn roots(project: &Project<'_>) -> Vec<String> {
    proto_roots(project.config().map(|config| config.root))
}

/// The `grpc.protoRoots` of the config file whose root is `config`, else `[proto]`.
#[must_use]
pub fn proto_roots(config: Option<&Node>) -> Vec<String> {
    let set = config.and_then(|root| root.get("grpc")?.get("protoRoots"));
    let written: Option<Vec<String>> =
        set.map(|roots| roots.items().iter().filter_map(Node::as_str).map(str::to_owned).collect());
    written.unwrap_or_else(|| vec![DEFAULT_ROOT.to_owned()])
}

/// The import name of the `.proto` at project path `path`, and the encoded descriptors of it and
/// everything it imports, built from `texts` (project path to text) under `roots`; for
/// `vc import grpc`.
///
/// # Errors
///
/// What is wrong, when `path` is under no root or does not build.
pub fn proto_descriptors(
    texts: BTreeMap<String, String>,
    roots: Vec<String>,
    path: &str,
) -> Result<(String, Vec<u8>), String> {
    let Some(name) = import_name(&roots, path) else {
        return Err(format!("it is under no proto root; `grpc.protoRoots` is {}", roots.join(", ")));
    };
    let pool = Arc::new(Tree::new(texts, roots)).build(&name).map_err(|broken| broken.message)?;
    Ok((name, pool.encode_to_vec()))
}

/// The `grpc.proto` an api file names, and where.
pub fn named<'n>(source: &Source<'n>) -> Option<(&'n str, &'n Node)> {
    let node = source.root.get("grpc")?.get("proto")?;
    Some((node.as_str()?, node))
}

/// The `.proto` files the engine should read: every one in `assets` under a root, once an api
/// file names one.
pub fn wanted(project: &Project<'_>, assets: &Listing<'_>) -> Vec<String> {
    if !api_files(project).any(|source| named(source).is_some()) {
        return Vec::new();
    }
    let roots = roots(project);
    let under = |path: &str| roots.iter().any(|root| tree::inside(root, path).is_some());
    let listed: BTreeSet<&str> = roots.iter().flat_map(|root| assets.under(&folder(root))).collect();
    listed.into_iter().filter(|path| is_proto(path) && under(path)).map(str::to_owned).collect()
}

/// The prefix of every path under `root`, as [`tree::inside`] reads a root: none for the project root.
fn folder(root: &str) -> String {
    let root = root.trim_end_matches('/');
    if root.is_empty() || root == "." { String::new() } else { format!("{root}/") }
}

/// The import name of the project path `path`: the part after the first root it is under.
#[must_use]
pub fn import_name(roots: &[String], path: &str) -> Option<String> {
    roots.iter().find_map(|root| tree::inside(root, path)).map(str::to_owned)
}

fn api_files<'s, 'a>(project: &'s Project<'a>) -> impl Iterator<Item = &'s Source<'a>> {
    project.sources.iter().filter(|source| source.kind == FileKind::Api)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_root_s_folder_is_its_path_and_a_slash_and_the_project_root_s_is_empty() {
        let folders = ["proto", "proto/", "a/b//", "", ".", "./"].map(super::folder);
        assert_eq!(folders, ["proto/", "proto/", "a/b/", "", "", ""]);
    }
}
