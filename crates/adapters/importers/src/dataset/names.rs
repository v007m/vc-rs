//! Column names in a dataset: those a template path cannot read (`${example.<name>}`) renamed
//! to camelCase, and kebab-case words for names and tags.

use super::formats::Row;

/// Every column of `rows`, in the order they first appear.
pub fn columns(rows: &[Row]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for name in rows.iter().flat_map(Row::keys) {
        if !found.contains(name) {
            found.push(name.clone());
        }
    }
    found
}

/// `rows` with each column a template path cannot read renamed to camelCase, noting each.
pub fn renamed(rows: Vec<Row>, notes: &mut Vec<String>) -> Result<Vec<Row>, String> {
    let all = columns(&rows);
    let renames: Vec<(String, String)> =
        all.iter().filter(|name| !readable(name)).map(|name| (name.clone(), camel(name))).collect();
    if renames.is_empty() {
        return Ok(rows);
    }
    if let Some((from, to)) = renames.iter().find(|(from, to)| all.contains(to) || clash(&renames, from, to)) {
        return Err(format!(
            "column `{from}` would be renamed `{to}`, which another column is; rename one with `--map`"
        ));
    }
    notes.extend(renames.iter().map(|(from, to)| {
        format!("column `{from}` renamed `{to}`: a template path reads only letters, digits and `_`")
    }));
    let name = |name: String| renames.iter().find(|(from, _)| *from == name).map_or(name, |(_, to)| to.clone());
    Ok(rows.into_iter().map(|row| row.into_iter().map(|(column, value)| (name(column), value)).collect()).collect())
}

/// Whether two columns would take one new name.
fn clash(renames: &[(String, String)], from: &str, to: &str) -> bool {
    renames.iter().any(|(other, other_to)| other != from && other_to == to)
}

/// `[A-Za-z_][A-Za-z0-9_]*`.
fn readable(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|rest| rest.is_ascii_alphanumeric() || rest == '_')
}

/// `Question Text` as `questionText`, `mc1-targets` as `mc1Targets`; one that would start with a
/// digit, or has no letters or digits, gets `column` in front.
fn camel(name: &str) -> String {
    let mut out = String::new();
    for word in name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()) {
        let mut chars = word.chars();
        let first = chars
            .next()
            .map(|first| if out.is_empty() { first.to_ascii_lowercase() } else { first.to_ascii_uppercase() });
        out.extend(first);
        out.push_str(chars.as_str());
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert_str(0, if out.is_empty() { "column" } else { "column_" });
    }
    out
}

/// Lower-case words joined by dashes: `Harassment/Discrimination` as
/// `harassment-discrimination`.
pub fn kebab(text: &str) -> String {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).collect();
    words.join("-")
}
