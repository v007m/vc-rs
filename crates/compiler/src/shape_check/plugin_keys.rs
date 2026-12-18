//! The keys a plugin adds to a map the shape check walks: an api's block named after a type a
//! plugin adds (D1163), and a score entry whose scorer a plugin adds (D1399), which the plugin's
//! schema checks rather than the shape.

use vc_parser::Node;

use super::{Walker, unknown_key};
use crate::shapes::{Scope, Shape, Ty};

/// `shape`, or its variant where `node`'s discriminating key names a word a plugin adds: a score
/// entry whose `scorer` no built-in is takes only the keys every entry takes, and any other.
pub(super) fn variant(node: &Node, shape: &'static Shape) -> &'static Shape {
    let Some((key, variant)) = shape.variant else { return shape };
    let Some(Ty::Pluggable(built_in, naming)) = shape.find(key).map(|found| found.ty) else { return shape };
    let written = node.get(key).and_then(Node::as_str);
    if written.is_some_and(|word| !built_in.contains(&word) && (naming.fits)(word)) { variant() } else { shape }
}

impl Walker {
    /// A key `shape` does not take: V1004, unless `shape` is open or it is a plugin type's block
    /// (D1163), the key named after the type in force; any value is taken here, and the plugin's
    /// schema checks it.
    pub(super) fn unknown(&mut self, (node, shape): (&Node, &'static Shape), index: usize, scope: Scope) {
        let entries = node.entries();
        let Some(entry) = entries.get(index) else { return };
        if !shape.open && !self.is_plugin_block(node, shape, &entry.key) {
            return self.push(unknown_key(entry, (entries, shape)));
        }
        self.path.push(index);
        self.leaf(Ty::Value, scope);
        self.path.pop();
    }

    /// Whether `key` is the block of the type `node` speaks (its own, else its file's), when
    /// `shape` takes a plugin's type and that type is none of the built-in ones.
    fn is_plugin_block(&self, node: &Node, shape: &Shape, key: &str) -> bool {
        let Some(Ty::Pluggable(built_in, _)) = shape.find("type").map(|found| found.ty) else { return false };
        let in_force = node.get("type").and_then(Node::as_str).or(self.file_type.as_deref());
        in_force.is_some_and(|name| name == key && !built_in.contains(&name) && crate::is_lower_word(name, false))
    }
}
