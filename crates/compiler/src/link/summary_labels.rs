//! The score labels a test's body gives (D1300): its own `expect.scores` and its `defaults`',
//! each step's, each called api's, and each reused test's, as merging leaves them (D123, D851).

use std::collections::HashSet;

use vc_parser::Node;

use super::project::{self, Item, Project, Source};
use super::protocol_keys::nested;
use super::saves;

/// One score label, and whether any entry of it gates its call.
pub struct Label {
    pub name: String,
    pub gates: bool,
}

/// The labels of `test`'s body, in the order they are first written.
pub fn of(project: &Project<'_>, source: &Source<'_>, test: &Node) -> Vec<Label> {
    let mut walk = Walk { project, open: HashSet::new(), labels: Vec::new() };
    walk.test(source, test);
    walk.labels
}

/// Follows a test's body to every `expect.scores` it merges.
struct Walk<'p, 'a> {
    project: &'p Project<'a>,
    open: HashSet<String>,
    labels: Vec<Label>,
}

impl Walk<'_, '_> {
    fn test(&mut self, source: &Source<'_>, test: &Node) {
        self.expect(test.get("defaults"));
        let steps = project::list(test, "steps").iter().flat_map(nested);
        for node in std::iter::once(test).chain(steps) {
            self.expect(Some(node));
            if let Some(api) = saves::called(self.project, (source, node)) {
                self.expect(Some(api.node));
            }
            if let Some((full, item)) = saves::reused(self.project, (source, node)) {
                self.reused(full, item);
            }
        }
    }

    fn reused(&mut self, full: String, item: Item<'_>) {
        if self.open.insert(full) {
            let project = self.project;
            self.test(project.source(item), item.node);
        }
    }

    /// The labels of `holder`'s `expect.scores`.
    fn expect(&mut self, holder: Option<&Node>) {
        let entries = holder.and_then(|holder| holder.get("expect")?.get("scores")).map(Node::entries);
        for entry in entries.unwrap_or_default() {
            let gates = gates(&entry.value);
            match self.labels.iter_mut().find(|label| label.name == entry.key) {
                Some(label) => label.gates |= gates,
                None => self.labels.push(Label { name: entry.key.clone(), gates }),
            }
        }
    }
}

/// Whether a score entry gates: a literal `threshold`, and a `weight` that is not a literal 0.
fn gates(entry: &Node) -> bool {
    let number = |key| entry.get(key).and_then(Node::as_scalar).and_then(|scalar| scalar.text.parse::<f64>().ok());
    number("threshold").is_some() && number("weight") != Some(0.0)
}
