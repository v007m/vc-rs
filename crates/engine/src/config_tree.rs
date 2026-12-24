//! The config's YAML tree for the checks only the engine makes (alerts, schedules, profiles,
//! plugins and `http.tls`): parsed the first time one of them asks, then shared, so one check
//! parses the config once at most (#138).

use std::cell::OnceCell;

use vc_model::SourceFiles;
use vc_parser::{Node, Syntax};

use crate::check_alerts;

/// The config of a check's files, parsed on first use.
pub struct ConfigTree<'f> {
    files: &'f SourceFiles,
    root: OnceCell<Option<Node>>,
}

impl<'f> ConfigTree<'f> {
    /// The config among `files`, not parsed yet.
    pub const fn new(files: &'f SourceFiles) -> Self {
        Self { files, root: OnceCell::new() }
    }

    /// The config's root node; `None` when there is no config or it does not parse.
    pub fn root(&self) -> Option<&Node> {
        self.root.get_or_init(|| self.parse()).as_ref()
    }

    fn parse(&self) -> Option<Node> {
        let (id, file) = check_alerts::config(self.files)?;
        vc_parser::parse(id, Syntax::of(&file.path), &file.text).0
    }
}

#[cfg(test)]
pub mod tests {
    use vc_model::{ContentHash, SourceFile, SourceFiles, SourcePath};

    use super::ConfigTree;

    /// A project of one file, `vibranium.config.yaml` holding `config`.
    pub fn files(config: &str) -> SourceFiles {
        let mut files = SourceFiles::new();
        let path = SourcePath::new("vibranium.config.yaml").unwrap();
        files.push(SourceFile { path, text: config.to_owned(), hash: ContentHash::new([0; 32]) }).unwrap();
        files
    }

    #[test]
    fn parses_the_config_once_and_gives_the_same_tree_each_time() {
        let files = files("syntaxVersion: 2\nprofiles:\n  - id: dev\n");
        let tree = ConfigTree::new(&files);
        let first = tree.root().map(std::ptr::from_ref);
        assert!(first.is_some());
        assert_eq!(tree.root().map(std::ptr::from_ref), first, "the second ask reads the first parse");
        assert!(tree.root().and_then(|root| root.get("profiles")).is_some());
    }

    #[test]
    fn a_project_without_a_config_has_no_tree() {
        assert!(ConfigTree::new(&SourceFiles::new()).root().is_none());
    }
}
