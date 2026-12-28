//! What an operation selects (V3209): the response keys of its selection set, by alias or name,
//! with each field's own selection, and the fragments it spreads read in.

use std::collections::{BTreeMap, HashMap};

use apollo_parser::cst::{self, FragmentSpread, SelectionSet};
use serde::{Deserialize, Serialize};

use crate::graphql_schema::MAX_DEPTH;

/// How many fields one operation's selection is read to; past it the rest is open, so a document
/// whose fragments spread each other many times over costs no more than this.
const MAX_FIELDS: usize = 10_000;

/// The keys a selection set puts in the response, each with what it selects in turn.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Selection {
    /// Each key selected here, by its alias or else its name.
    pub fields: BTreeMap<String, Self>,
    /// Whether more may be in the response here than `fields` holds: a field with no selection
    /// set of its own (a scalar, which may be a custom one holding anything), or a set that spreads
    /// a fragment the document does not define, or that was read past its limits.
    pub open: bool,
}

impl Selection {
    /// A field with no selection set: nothing under it is known.
    const fn leaf() -> Self {
        Self { fields: BTreeMap::new(), open: true }
    }
}

/// The fragments a document defines, by name.
pub type Fragments = HashMap<String, SelectionSet>;

/// The fragments `document` defines.
pub fn fragments(document: &cst::Document) -> Fragments {
    let defined = document.definitions().filter_map(|definition| match definition {
        cst::Definition::FragmentDefinition(fragment) => {
            Some((fragment.fragment_name()?.name()?.text().to_string(), fragment.selection_set()?))
        }
        _ => None,
    });
    defined.collect()
}

/// What `set` selects, with the document's `fragments` read in.
pub fn selection(set: Option<SelectionSet>, fragments: &Fragments) -> Selection {
    let Some(set) = set else { return Selection::leaf() };
    let mut found = Selection::default();
    gather(&mut found, &set, &mut Walk { fragments, within: Vec::new(), left: MAX_FIELDS });
    found
}

/// A read of one operation's selection: the fragments it may spread, the ones it is inside, and
/// how many more fields it may read.
struct Walk<'f> {
    fragments: &'f Fragments,
    within: Vec<String>,
    left: usize,
}

/// Adds what `set` selects to `into`.
fn gather(into: &mut Selection, set: &SelectionSet, walk: &mut Walk<'_>) {
    for item in set.selections() {
        match item {
            cst::Selection::Field(field) => add(into, &field, walk),
            cst::Selection::InlineFragment(inline) => {
                if let Some(set) = inline.selection_set() {
                    gather(into, &set, walk);
                }
            }
            cst::Selection::FragmentSpread(spread) => spread_into(into, &spread, walk),
        }
    }
}

/// Adds `field` to `into` under its response key, merged with the same key selected before.
fn add(into: &mut Selection, field: &cst::Field, walk: &mut Walk<'_>) {
    let alias = field.alias().and_then(|alias| alias.name());
    let Some(name) = alias.or_else(|| field.name()) else { return };
    if walk.left == 0 {
        into.open = true;
        return;
    }
    walk.left -= 1;
    let entry = into.fields.entry(name.text().to_string()).or_default();
    match field.selection_set() {
        Some(set) => gather(entry, &set, walk),
        None => entry.open = true,
    }
}

/// Adds what the fragment `spread` names selects to `into`; one the document does not define, or
/// one already being read (a cycle), or past the depth or field limit, leaves `into` open.
fn spread_into(into: &mut Selection, spread: &FragmentSpread, walk: &mut Walk<'_>) {
    let name = spread.fragment_name().and_then(|name| name.name()).map(|name| name.text().to_string());
    let fresh = name.filter(|name| walk.left > 0 && walk.within.len() < MAX_DEPTH && !walk.within.contains(name));
    let Some((name, set)) = fresh.and_then(|name| walk.fragments.get(&name).cloned().map(|set| (name, set))) else {
        into.open = true;
        return;
    };
    walk.within.push(name);
    gather(into, &set, walk);
    walk.within.pop();
}

#[cfg(test)]
mod tests {
    use super::Selection;
    use crate::parse_document;

    /// The keys selected at each level of the first operation of `text`, dotted, with `*` after an
    /// open one.
    fn keys(text: &str) -> Vec<String> {
        let document = parse_document(text).unwrap();
        let mut found = Vec::new();
        walk(&document.operations[0].selection, "", &mut found);
        found
    }

    fn walk(selection: &Selection, at: &str, found: &mut Vec<String>) {
        for (key, inner) in &selection.fields {
            let path = if at.is_empty() { key.clone() } else { format!("{at}.{key}") };
            found.push(if inner.open && inner.fields.is_empty() { path.clone() } else { format!("{path}{{}}") });
            walk(inner, &path, found);
        }
        if selection.open && !selection.fields.is_empty() {
            found.push(format!("{at}.*"));
        }
    }

    #[test]
    fn selects_each_key_by_alias_or_name_with_what_it_selects() {
        let text = "query Q { me: user(id: 1) { id name } users { id } }";
        assert_eq!(keys(text), ["me{}", "me.id", "me.name", "users{}", "users.id"]);
    }

    #[test]
    fn reads_in_inline_fragments_and_the_fragments_it_spreads() {
        let text = "query Q { user(id: 1) { ...Who ... on User { role } } }\nfragment Who on User { id name }";
        assert_eq!(keys(text), ["user{}", "user.id", "user.name", "user.role"]);
    }

    #[test]
    fn merges_a_key_selected_twice() {
        assert_eq!(keys("{ user { id } user { name } }"), ["user{}", "user.id", "user.name"]);
    }

    #[test]
    fn an_unknown_or_cyclic_fragment_leaves_its_level_open() {
        assert_eq!(keys("{ user { id ...Elsewhere } }"), ["user{}", "user.id", "user.*"]);
        let cycle = "{ user { ...A } }\nfragment A on User { id ...B }\nfragment B on User { name ...A }";
        assert_eq!(keys(cycle), ["user{}", "user.id", "user.name", "user.*"]);
    }

    #[test]
    fn fragments_spread_many_times_over_stop_at_the_field_limit() {
        let fragments: Vec<String> = (0..30)
            .map(|level| format!("fragment F{level} on Q {{ a{level} ...F{n} ...F{n} }}", n = level + 1))
            .collect();
        let fragments = fragments.join("\n") + "\n";
        let text = format!("{{ ...F0 }}\n{fragments}fragment F30 on Q {{ last }}\n");
        let document = parse_document(&text).unwrap();
        let selection = &document.operations[0].selection;
        assert!(selection.open);
        assert_eq!(selection.fields.len(), 31);
    }
}
