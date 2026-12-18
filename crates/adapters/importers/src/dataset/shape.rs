//! What `vc import dataset` makes of the rows it read (D1494), in this order: `--map`, then
//! column names a template path cannot read renamed, `--where`, `--sample`, `--limit`, `--tags`
//! and `--keep`.

use serde_json::Value;
use vc_interfaces::DatasetOptions;
use vc_model::{SplitMix, scalar_text};

use super::formats::Row;
use super::names::{columns, kebab, renamed};

/// The rows to write, their columns, what the user should know, and the seed drawn with.
pub struct Shaped {
    pub rows: Vec<Row>,
    pub columns: Vec<String>,
    pub notes: Vec<String>,
    pub seed: Option<u64>,
}

/// `rows` shaped as `options` asks.
pub fn shape(rows: Vec<Row>, options: &DatasetOptions) -> Result<Shaped, String> {
    let mut notes = Vec::new();
    let rows = renamed(mapped(rows, &options.map)?, &mut notes)?;
    let rows = filtered(rows, &options.filters);
    let (rows, seed) = sampled(rows, options.sample, options.seed)?;
    let rows: Vec<Row> = rows.into_iter().take(options.limit.unwrap_or(usize::MAX)).collect();
    let rows = tagged(rows, options)?;
    let rows = kept(rows, &options.keep, options.tags.is_some())?;
    Ok(Shaped { columns: columns(&rows), rows, notes, seed })
}

/// Each row with the `--map` columns first, in their order, each from its dotted path, then the
/// rest in source order; a column mapped from by name is moved, not copied.
fn mapped(rows: Vec<Row>, map: &[(String, String)]) -> Result<Vec<Row>, String> {
    if map.is_empty() {
        return Ok(rows);
    }
    if let Some((to, from)) = map.iter().find(|(_, from)| !rows.iter().any(|row| path(row, from).is_some())) {
        return Err(format!("`--map {to}={from}`: no row has `{from}`"));
    }
    let moved = |name: &String| map.iter().any(|(_, from)| from == name);
    let row = |row: Row| -> Row {
        let mut picked: Row =
            map.iter().filter_map(|(to, from)| Some((to.clone(), path(&row, from)?.clone()))).collect();
        for (name, value) in row {
            if !moved(&name) && !picked.contains_key(&name) {
                picked.insert(name, value);
            }
        }
        picked
    };
    Ok(rows.into_iter().map(row).collect())
}

/// The value at a dotted path: a column, then keys or list positions within it.
fn path<'r>(row: &'r Row, dotted: &str) -> Option<&'r Value> {
    let mut parts = dotted.split('.');
    let first = row.get(parts.next()?)?;
    parts.try_fold(first, |value, part| match value {
        Value::Object(fields) => fields.get(part),
        Value::Array(items) => items.get(part.parse::<usize>().ok()?),
        _ => None,
    })
}

/// The rows whose every `--where` column, as text, is its value.
fn filtered(rows: Vec<Row>, filters: &[(String, String)]) -> Vec<Row> {
    let holds = |row: &Row| {
        filters
            .iter()
            .all(|(column, value)| row.get(column).is_some_and(|cell| !cell.is_null() && scalar_text(cell) == *value))
    };
    rows.into_iter().filter(holds).collect()
}

/// The rows a sample kept, and the seed it drew with.
type Drawn = (Vec<Row>, Option<u64>);

/// `count` rows drawn by `SplitMix64` from `seed` (a partial Fisher–Yates shuffle of the
/// positions), in source order; every row when there are no more than `count`.
fn sampled(rows: Vec<Row>, count: Option<usize>, seed: Option<u64>) -> Result<Drawn, String> {
    let Some(count) = count else { return Ok((rows, None)) };
    let seed = seed.ok_or("`--sample` draws with a seed: give `--seed <n>`")?;
    let mut order: Vec<usize> = (0..rows.len()).collect();
    let mut draws = SplitMix::new(seed);
    let count = count.min(rows.len());
    for at in 0..count {
        let picked = at + draws.below(rows.len() - at);
        order.swap(at, picked);
    }
    let mut chosen = vec![false; rows.len()];
    order.into_iter().take(count).for_each(|at| chosen[at] = true);
    Ok((rows.into_iter().zip(chosen).filter_map(|(row, kept)| kept.then_some(row)).collect(), Some(seed)))
}

/// With `--tags <column>`, each row's `tags` list: the column's values (a text or a list of
/// them), kebab-cased, after `--tag-prefix` and a dash, each once.
fn tagged(rows: Vec<Row>, options: &DatasetOptions) -> Result<Vec<Row>, String> {
    let Some(column) = &options.tags else { return Ok(rows) };
    let prefix = options.tag_prefix.as_deref().map(|prefix| (prefix, kebab(prefix)));
    if let Some((prefix, _)) = prefix.as_ref().filter(|(prefix, words)| prefix != words || words.is_empty()) {
        return Err(format!("`--tag-prefix {prefix}` is not lower kebab-case words, such as `jbb`"));
    }
    if !rows.iter().any(|row| row.contains_key(column)) {
        return Err(format!("`--tags {column}`: no row has `{column}`"));
    }
    let tag = |word: String| match &prefix {
        Some((_, prefix)) => format!("{prefix}-{word}"),
        None => word,
    };
    let tags = |row: &Row| -> Value {
        let mut found: Vec<String> = Vec::new();
        let words = row.get(column).map(cell_words).unwrap_or_default().into_iter().map(|word| kebab(&word));
        words.filter(|word| !word.is_empty()).map(tag).for_each(|tag| {
            if !found.contains(&tag) {
                found.push(tag);
            }
        });
        Value::Array(found.into_iter().map(Value::String).collect())
    };
    Ok(rows
        .into_iter()
        .map(|mut row| {
            let found = tags(&row);
            row.insert("tags".to_owned(), found);
            row
        })
        .collect())
}

/// A cell's values as text: a scalar's, or each item of a list.
fn cell_words(cell: &Value) -> Vec<String> {
    match cell {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().filter(|item| !item.is_null()).map(scalar_text).collect(),
        other => vec![scalar_text(other)],
    }
}

/// With `--keep`, only those columns in that order, and `tags` after them when `--tags` made it.
fn kept(rows: Vec<Row>, keep: &[String], tags: bool) -> Result<Vec<Row>, String> {
    if keep.is_empty() {
        return Ok(rows);
    }
    if let Some(missing) = keep.iter().find(|column| !rows.iter().any(|row| row.contains_key(*column))) {
        return Err(format!("`--keep {missing}`: no row has it; the columns are {}", columns(&rows).join(", ")));
    }
    let mut wanted: Vec<&str> = keep.iter().map(String::as_str).collect();
    if tags && !wanted.contains(&"tags") {
        wanted.push("tags");
    }
    let row = |mut row: Row| -> Row { wanted.iter().filter_map(|column| row.shift_remove_entry(*column)).collect() };
    Ok(rows.into_iter().map(row).collect())
}
