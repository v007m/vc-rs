//! Prose on the docs site and in the skill names real things: the root of a `${word.…}` is a
//! template root, a matcher table writes `$eq` and not `eq`, an `OpenAPI` document written in a
//! block has no `$` key but `$ref` and `$schema`, and no internal link points at a slug that
//! `site/astro.config.mjs` redirects.

#[path = "support/docs.rs"]
mod docs;
#[allow(dead_code)]
mod support;

use docs::{prose, root, site_pages};
use support::Outcome;

/// The `$` keys an `OpenAPI` document may hold.
const OPENAPI_DOLLARS: [&str; 2] = ["$ref", "$schema"];

/// Where the site is served: the prefix of its internal links.
const BASE: &str = "/vc-rs";

/// The roots of the `${word.…}` references in `line`: the word before a dot.
fn roots_in(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for (at, _) in line.match_indices("${").filter(|(at, _)| !line[..*at].ends_with('$')) {
        let rest = &line[at + 2..];
        let word = rest.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')).next().unwrap_or_default();
        if !word.is_empty() && rest[word.len()..].starts_with('.') {
            found.push(word);
        }
    }
    found
}

/// The words that stand for a root in prose that explains the syntax.
const PLACEHOLDERS: [&str; 2] = ["namespace", "root"];

/// The roots among `lines` that are not template roots, but for placeholders and for a line that
/// names the bad spelling as V1019.
fn unknown_roots(lines: &[(usize, &str)]) -> Vec<(usize, String)> {
    let known: Vec<&str> = vc_template::root_names().collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().filter(|(_, line)| !line.contains("V1019")) {
        let unknown = roots_in(line).into_iter().filter(|root| !known.contains(root) && !PLACEHOLDERS.contains(root));
        found.extend(unknown.map(|root| (*at, root.to_owned())));
    }
    found
}

#[test]
fn the_root_of_a_prose_reference_is_a_template_root() -> Outcome<()> {
    let mut problems = Vec::new();
    for (name, page) in site_pages()? {
        for (at, root) in unknown_roots(&prose(&page)) {
            problems.push(format!("{name}:{at}: `${{{root}.…}}` is not a template root"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// The first cell of a table row, without its backticks, when it is one backticked word.
fn first_cell(line: &str) -> Option<&str> {
    let cell = line.trim().strip_prefix('|')?.split('|').next()?.trim();
    cell.strip_prefix('`')?.strip_suffix('`')
}

/// The bare matcher names written as the first cell in a table that also writes `$` ones.
fn bare_matchers(lines: &[(usize, &str)]) -> Vec<(usize, String)> {
    let names = vc_compiler::matcher_names();
    let mut found = Vec::new();
    let mut table: Vec<(usize, &str)> = Vec::new();
    for (at, line) in lines.iter().copied().chain(std::iter::once((0, ""))) {
        if line.trim_start().starts_with('|') {
            table.push((at, line));
            continue;
        }
        let cells: Vec<(usize, &str)> =
            std::mem::take(&mut table).into_iter().filter_map(|(at, line)| Some((at, first_cell(line)?))).collect();
        if cells.iter().any(|(_, cell)| names.contains(cell)) {
            let bare = |cell: &str| names.iter().any(|name| name.strip_prefix('$') == Some(cell));
            found.extend(cells.iter().filter(|(_, cell)| bare(cell)).map(|(at, cell)| (*at, (*cell).to_owned())));
        }
    }
    found
}

#[test]
fn a_matcher_table_writes_the_dollar_name() -> Outcome<()> {
    let mut problems = Vec::new();
    for (name, page) in site_pages()? {
        for (at, cell) in bare_matchers(&prose(&page)) {
            problems.push(format!("{name}:{at}: the matcher table writes `{cell}`, not `${cell}`"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// The `$` keys in `text` (a YAML block) other than [`OPENAPI_DOLLARS`].
fn stray_dollars(text: &str) -> Vec<String> {
    let key = |line: &str| {
        let line = line.trim_start().trim_start_matches("- ").trim_start_matches(['"', '\'']);
        let (name, _) = line.split_once(':')?;
        let name = name.trim_end_matches(['"', '\'']);
        let word = name.strip_prefix('$')?;
        (!word.is_empty() && word.chars().all(|ch| ch.is_ascii_alphanumeric())).then(|| name.to_owned())
    };
    text.lines().filter_map(key).filter(|key| !OPENAPI_DOLLARS.contains(&key.as_str())).collect()
}

#[test]
fn an_openapi_block_has_no_dollar_key_but_ref_and_schema() -> Outcome<()> {
    let mut problems = Vec::new();
    for (name, page) in site_pages()? {
        for (_, _, block) in support::blocks(&page).into_iter().filter(|(_, _, block)| block.info.starts_with("yaml")) {
            let text = format!("{}\n{}", block.first, block.body);
            if text.lines().any(|line| line.starts_with("openapi:")) {
                for key in stray_dollars(&text) {
                    problems.push(format!("{name}:{}: an OpenAPI block has the key `{key}`", block.line));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// The slugs `astro.config.mjs` redirects from, as `/reference/syntax/keep`.
fn redirected(config: &str) -> Vec<String> {
    let lines = config.lines().skip_while(|line| !line.trim_start().starts_with("redirects:"));
    let body = lines.skip(1).take_while(|line| !line.trim_start().starts_with('}'));
    let from = |line: &str| {
        let (key, _) = line.trim().split_once(':')?;
        Some(key.trim_matches(['\'', '"']).trim_end_matches('/').to_owned())
    };
    body.filter_map(from).collect()
}

/// The internal slugs `line` links to, as `/reference/syntax/keep`.
fn slugs_in(line: &str) -> Vec<String> {
    let slug_end = |ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_' | '.'));
    let found = line.match_indices(BASE).filter(|(at, _)| line[at + BASE.len()..].starts_with('/'));
    found
        .map(|(at, _)| {
            line[at + BASE.len()..].split(slug_end).next().unwrap_or_default().trim_end_matches('/').to_owned()
        })
        .collect()
}

#[test]
fn no_link_points_at_a_redirected_slug() -> Outcome<()> {
    let config = std::fs::read_to_string(root().join("site/astro.config.mjs"))?;
    let gone = redirected(&config);
    assert!(gone.len() > 3, "no redirects read from the config: {gone:?}");
    let mut problems = Vec::new();
    for (name, page) in site_pages()? {
        for (at, line) in page.lines().enumerate() {
            for slug in slugs_in(line).into_iter().filter(|slug| gone.contains(slug)) {
                problems.push(format!("{name}:{}: links to `{slug}`, which is redirected", at + 1));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

#[test]
fn the_prose_guards_catch_what_they_name() {
    let lines = [
        (1, "see `${item.id}` and `${made.up}` and `$${nope.x}`"),
        (2, "`${step.a.body}`, `${getUser.body}`, `${root.path}`"),
        (3, "`${create.body}` is V1019"),
    ];
    assert_eq!(unknown_roots(&lines), vec![(1, "made".to_owned()), (2, "getUser".to_owned())]);
    let table =
        [(5, "| Matcher | Meaning |"), (6, "| `$eq` | equal |"), (7, "| `gt` | greater |"), (8, "| `size` | a key |")];
    assert_eq!(bare_matchers(&table), vec![(7, "gt".to_owned())]);
    assert_eq!(bare_matchers(&[(1, "| `gt` | not a matcher table |")]), Vec::<(usize, String)>::new());
    assert_eq!(stray_dollars("openapi: 3.1.0\nx:\n  $ref: '#/a'\n  $eq: 1\n  - $or: 2\n"), vec!["$eq", "$or"]);
    let config =
        "x: {\n  redirects: {\n    '/reference/syntax/keep/': `${base}/y/`,\n    '/a/': `${base}/b/`,\n  },\n}\n";
    assert_eq!(redirected(config), vec!["/reference/syntax/keep", "/a"]);
    let link = "see [keep](/vc-rs/reference/syntax/keep/#top) and (/vc-rs/reference/syntax/saves/)";
    assert_eq!(slugs_in(link), vec!["/reference/syntax/keep", "/reference/syntax/saves"]);
}
