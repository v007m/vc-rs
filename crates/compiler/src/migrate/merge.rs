//! Sibling rewrites that write the same key (`defaults.concurrency` and `hooks.threads` both
//! write `limits`): the later one folds its map into the earlier one's, so the tree and the text
//! get one entry, and both diagnostics carry the one fix that writes it.

use vc_diagnostics::{Fix, TextEdit};
use vc_parser::Entry;

use super::Cx;
use super::apply::{self, Plan, Tree, read};
use super::{block, edits};
use crate::shapes::Written;

/// What a value rewrite wrote, kept so a later sibling can add to it.
pub(super) struct Product {
    /// The entry as the author wrote it.
    old: Entry,
    /// Its diagnostic, in `Cx::diagnostics`, then the diagnostics of the siblings folded into it:
    /// they all carry the one fix.
    diagnostics: Vec<usize>,
    pairs: Written,
    /// Edits of the siblings folded into it.
    extra: Vec<TextEdit>,
    /// Whether the entry or a sibling folded into it is a block, so the merged value is too.
    block: bool,
}

impl Product {
    pub(super) fn new(old: Option<&Entry>, (diagnostic, pairs): (usize, Written)) -> Option<Self> {
        let old = old?.clone();
        let block = block::is_block(&old);
        Some(Self { old, diagnostics: vec![diagnostic], pairs, extra: Vec::new(), block })
    }

    /// Whether `entry` is what this wrote under `key`.
    fn wrote(&self, key: &str, entry: &Entry) -> bool {
        self.pairs.iter().any(|(written, _)| written == key) && entry.key_span == self.old.key_span
    }

    /// The fix that writes the merged pairs and the folded siblings' edits.
    fn fix(&self, text: &str) -> Option<Fix> {
        let mut edits = edits::rewrite_in(text, (&self.old, self.block), &self.pairs)?;
        edits.extend(self.extra.clone());
        Some(Fix::certain(format!("Write `{}`", self.written()), edits))
    }

    /// The help when no fix writes the merged pairs, as in a JSON file: what to write by hand.
    fn by_hand(&self, json: bool) -> String {
        if json {
            return apply::json_help(edits::written(&self.old, &self.pairs));
        }
        format!("write `{}` by hand", self.written())
    }

    /// The merged pairs as written: `limits: {concurrency: 4, hookThreads: 2}`.
    fn written(&self) -> String {
        let shown = edits::written(&self.old, &self.pairs);
        shown.iter().map(|(key, value)| format!("{key}: {value}")).collect::<Vec<_>>().join(", ")
    }
}

/// A rewrite about to happen: the map's entries, the index of the entry it rewrites and its plan.
pub(super) struct Site<'a> {
    pub(super) entries: &'a mut [Entry],
    pub(super) index: usize,
    pub(super) plan: &'a mut Plan,
}

/// Folds the pair of `plan` that an earlier rewrite already wrote into that rewrite, when both are
/// flow maps: the tree, the earlier diagnostic's fix and the plan's fix are updated. `false` when
/// the rewrite must not happen: it would write a key the author wrote, or one that cannot be folded.
pub(super) fn fold(site: Site<'_>, cx: &mut Cx<'_>) -> bool {
    let mut taken = None;
    for (at, (key, _)) in site.plan.pairs.iter().enumerate() {
        let sibling = site.entries.iter().enumerate().find(|(other, entry)| *other != site.index && entry.key == *key);
        let Some((_, sibling)) = sibling else { continue };
        match cx.products.iter().position(|product| product.wrote(key, sibling)) {
            Some(slot) if taken.is_none() => taken = Some((at, slot)),
            _ => return false,
        }
    }
    taken.is_none_or(|(at, slot)| merge(site, (at, slot), cx))
}

/// Folds `plan`'s pair number `at` into the product `slot`.
fn merge(site: Site<'_>, (at, slot): (usize, usize), cx: &mut Cx<'_>) -> bool {
    let Site { entries, index, plan } = site;
    let Some(own) = entries.get(index).cloned() else { return false };
    let (key, new) = plan.pairs.remove(at);
    let Some(product) = cx.products.get_mut(slot) else { return false };
    let Some(pair) = product.pairs.iter_mut().find(|(written, _)| *written == key) else { return false };
    let Some(merged) = join(&pair.1, &new) else { return false };
    pair.1.clone_from(&merged);
    product.block |= block::is_block(&own);
    let more =
        if plan.pairs.is_empty() { edits::remove(cx.text, &own) } else { edits::rewrite(cx.text, &own, &plan.pairs) };
    product.extra.extend(more.filter(|_| !cx.json).unwrap_or_default());
    let fix = product.fix(cx.text).filter(|_| !cx.json && !product.extra.is_empty());
    let help = fix.as_ref().map_or_else(|| product.by_hand(cx.json), |fix| apply::lower_first(&fix.title));
    product.diagnostics.push(cx.diagnostics.len());
    for at in &product.diagnostics {
        if let Some(diagnostic) = cx.diagnostics.get_mut(*at) {
            diagnostic.fixes = fix.iter().cloned().collect();
            diagnostic.help = vec![help.clone()];
        }
    }
    plan.fix = fix;
    plan.help = help;
    if matches!(plan.tree, Tree::Replace(_)) {
        let slot = entries.iter_mut().find(|entry| entry.key == key && entry.key_span == product.old.key_span);
        if let Some(entry) = slot {
            entry.value = read(&product.old, &key, &merged).map_or_else(|| entry.value.clone(), |read| read.value);
        }
        plan.tree = Tree::Replace(plan.pairs.iter().filter_map(|(key, value)| read(&own, key, value)).collect());
    }
    true
}

/// Two flow maps as one: `{a: 1}` and `{b: 2}` are `{a: 1, b: 2}`.
fn join(first: &str, second: &str) -> Option<String> {
    let inner = |text: &str| Some(text.trim().strip_prefix('{')?.strip_suffix('}')?.trim().to_owned());
    let (first, second) = (inner(first)?, inner(second)?);
    let parts = vec![first, second];
    let both = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
    Some(format!("{{{both}}}"))
}
