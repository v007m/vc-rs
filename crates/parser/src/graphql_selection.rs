//! What an operation selects (V3209): the response keys of its selection set, by alias or name,
//! with each field's own selection, and the fragments it spreads read in.

use std::collections::{BTreeMap, HashMap};

use apollo_parser::cst::{self, FragmentSpread, SelectionSet};
use serde::{Deserialize, Serialize};

use crate::graphql_schema::MAX_DEPTH;

/// How many fields, spreads and inline fragments one operation's selection is read to; past it
/// the rest is open, so a document whose fragments spread each other many times over costs no
/// more than this.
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
    gather(&mut found, &set, &mut Walk { fragments, within: Vec::new(), left: MAX_FIELDS, depth: 0 });
    found
}

/// A read of one operation's selection: the fragments it may spread, the ones it is inside, how
/// many more fields, spreads and inline fragments it may read, and how many selection sets deep
/// it is.
struct Walk<'f> {
    fragments: &'f Fragments,
    within: Vec<String>,
    left: usize,
    depth: usize,
}

impl Walk<'_> {
    /// Takes one item from what is left to read; `false` when nothing is.
    const fn charge(&mut self) -> bool {
        let Some(left) = self.left.checked_sub(1) else { return false };
        self.left = left;
        true
    }
}

/// Adds what `set` selects to `into`; past [`MAX_DEPTH`] sets deep, `into` is left open, so the
/// read never nests deeper than that, however its fragments chain.
fn gather(into: &mut Selection, set: &SelectionSet, walk: &mut Walk<'_>) {
    if walk.depth >= MAX_DEPTH {
        into.open = true;
        return;
    }
    walk.depth += 1;
    for item in set.selections() {
        match item {
            cst::Selection::Field(field) => add(into, &field, walk),
            cst::Selection::InlineFragment(inline) => inline_into(into, &inline, walk),
            cst::Selection::FragmentSpread(spread) => spread_into(into, &spread, walk),
        }
    }
    walk.depth -= 1;
}

/// Adds what the inline fragment `inline` selects to `into`; past the limit, `into` is open.
fn inline_into(into: &mut Selection, inline: &cst::InlineFragment, walk: &mut Walk<'_>) {
    if !walk.charge() {
        into.open = true;
        return;
    }
    if let Some(set) = inline.selection_set() {
        gather(into, &set, walk);
    }
}

/// Adds `field` to `into` under its response key, merged with the same key selected before.
fn add(into: &mut Selection, field: &cst::Field, walk: &mut Walk<'_>) {
    let alias = field.alias().and_then(|alias| alias.name());
    let Some(name) = alias.or_else(|| field.name()) else { return };
    if !walk.charge() {
        into.open = true;
        return;
    }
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
    let fresh = name.filter(|name| walk.within.len() < MAX_DEPTH && !walk.within.contains(name) && walk.charge());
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

    #[test]
    fn fragments_that_only_spread_each_other_stop_at_the_limit_too() {
        let fragments: Vec<String> =
            (0..64).map(|level| format!("fragment F{level} on Q {{ ...F{n} ...F{n} }}", n = level + 1)).collect();
        let text = format!(
            "{{ ...F0 ... on Q {{ ... on Q {{ id }} }} }}\n{}\nfragment F64 on Q {{ ...Missing }}\n",
            fragments.join("\n")
        );
        let started = std::time::Instant::now();
        let document = parse_document(&text).unwrap();
        assert!(document.operations[0].selection.open);
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    }

    #[test]
    fn a_deep_chain_of_fragments_and_fields_stays_within_a_small_stack() {
        let nested = |level: usize| {
            let open: Vec<String> = (0..100).map(|depth| format!("f{level}x{depth} {{")).collect();
            format!("fragment F{level} on Q {{ {} ...F{n} {} }}", open.join(" "), "} ".repeat(100), n = level + 1)
        };
        let fragments: Vec<String> = (0..60).map(nested).collect();
        let text = format!("{{ ...F0 }}\n{}\nfragment F60 on Q {{ last }}\n", fragments.join("\n"));
        let read = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
            let document = parse_document(&text).unwrap();
            let mut level = &document.operations[0].selection;
            let mut depth = 0;
            while let Some(inner) = level.fields.values().next() {
                level = inner;
                depth += 1;
            }
            (depth, level.open)
        });
        let (depth, open) = read.unwrap().join().unwrap();
        assert!(depth <= super::MAX_DEPTH, "{depth}");
        assert!(open);
    }
}
