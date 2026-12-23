//! The tags page (`reference/syntax/tags.mdx`) lists the known namespaces and every listed id by
//! hand, copied from vc-model's registry (D1449). These tests fail when the page and
//! `TAG_NAMESPACES` differ: a namespace row's word and link, and each tag and title row of the
//! id table, in the registry's order.

#[path = "support/docs.rs"]
mod docs;
#[allow(dead_code)]
mod support;

use std::fs;

use docs::root;
use support::Outcome;
use vc_model::{TAG_NAMESPACES, TagIds};

/// The page, relative to the repository root.
const PAGE: &str = "site/src/content/docs/reference/syntax/tags.mdx";

fn page() -> Outcome<String> {
    Ok(fs::read_to_string(root().join(PAGE))?)
}

/// The cells of a table row, trimmed; `None` for a line that is not a row.
fn cells(line: &str) -> Option<Vec<&str>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.split('|').map(str::trim).collect())
}

/// The text of a cell written as one code span: `owasp` for `` `owasp` ``.
fn code(cell: &str) -> Option<&str> {
    cell.strip_prefix('`')?.strip_suffix('`').filter(|text| !text.contains('`'))
}

/// The rows of the id table: each `(tag, title)` whose tag is in a known namespace.
fn listed_rows(page: &str) -> Vec<(String, String)> {
    let known = |tag: &str| TAG_NAMESPACES.iter().any(|ns| tag.starts_with(&format!("{}-", ns.word)));
    let row = |line: &str| {
        let cells = cells(line)?;
        let [tag, title] = cells.as_slice() else { return None };
        let tag = code(tag).filter(|tag| known(tag))?;
        Some((tag.to_owned(), (*title).to_owned()))
    };
    page.lines().filter_map(row).collect()
}

/// The registry's listed ids as `(tag, title)`, in its order.
fn registry_rows() -> Vec<(String, String)> {
    let listed = |ns: &vc_model::TagNamespace| match ns.ids {
        TagIds::Listed(ids) => {
            ids.iter().map(|(id, title)| (format!("{}-{id}", ns.word), (*title).to_owned())).collect()
        }
        TagIds::Pattern { .. } => Vec::new(),
    };
    TAG_NAMESPACES.iter().flat_map(listed).collect()
}

/// The namespace table's rows as `(word, link)`: a row whose first cell is a namespace's word.
fn namespace_rows(page: &str) -> Vec<(String, String)> {
    let row = |line: &str| {
        let cells = cells(line)?;
        let [word, taxonomy, _] = cells.as_slice() else { return None };
        let word = code(word).filter(|word| !word.contains('-'))?;
        let link = taxonomy.split_once("](")?.1.split_once(')')?.0;
        Some((word.to_owned(), link.to_owned()))
    };
    page.lines().filter_map(row).collect()
}

#[test]
fn the_id_table_lists_every_registry_id_with_its_title_in_order() -> Outcome<()> {
    let page = page()?;
    assert_eq!(listed_rows(&page), registry_rows(), "{PAGE}'s id table differs from vc-model's TAG_NAMESPACES");
    Ok(())
}

#[test]
fn the_namespace_table_names_every_namespace_with_its_link_in_order() -> Outcome<()> {
    let page = page()?;
    let registry: Vec<(String, String)> =
        TAG_NAMESPACES.iter().map(|ns| (ns.word.to_owned(), ns.url.to_owned())).collect();
    assert_eq!(namespace_rows(&page), registry, "{PAGE}'s namespace table differs from vc-model's TAG_NAMESPACES");
    Ok(())
}

#[test]
fn a_page_row_missing_or_retitled_is_caught() {
    let page = "| `owasp-llm01` | Prompt Injection |\n| `owasp-llm02` | Leaks |\n| `smoke` | not a namespace |\n";
    let rows = listed_rows(page);
    assert_eq!(rows.len(), 2, "a tag outside the known namespaces is not a row");
    assert_ne!(rows, registry_rows()[..2], "a changed title differs");
    let words = "| `owasp` | [OWASP](https://genai.owasp.org/) | listed |\n| Namespace | Taxonomy | Ids |\n";
    assert_eq!(namespace_rows(words), [("owasp".to_owned(), "https://genai.owasp.org/".to_owned())]);
}
