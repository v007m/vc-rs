//! The dataset formats `vc import dataset` reads (D1494), a registry keyed by word: each turns a
//! file's bytes into rows, a JSON object each, in file order.

use indexmap::IndexMap;
use serde_json::Value;

use super::{parquet, table};

/// One row: its columns in source order.
pub type Row = IndexMap<String, Value>;

/// Reads a file's bytes into rows, or says why it cannot.
pub type ReadFn = fn(&[u8]) -> Result<Vec<Row>, String>;

/// A format: the word `--format` takes, the suffixes that choose it, and its reader.
struct Format {
    word: &'static str,
    suffixes: &'static [&'static str],
    read: ReadFn,
}

/// Why an Arrow file is refused.
const ARROW: &str = "vc does not read Arrow files; export the split as JSON Lines (`datasets`' `to_json`, or \
                     `duckdb -c \"COPY (FROM 'x.arrow') TO 'x.jsonl'\"`)";

const FORMATS: [Format; 6] = [
    Format { word: "jsonl", suffixes: &["jsonl", "ndjson"], read: json_lines },
    Format { word: "json", suffixes: &["json"], read: json },
    Format { word: "csv", suffixes: &["csv"], read: table::csv },
    Format { word: "tsv", suffixes: &["tsv"], read: table::tsv },
    Format { word: "parquet", suffixes: &["parquet"], read: parquet::read },
    Format { word: "arrow", suffixes: &["arrow"], read: |_| Err(ARROW.to_owned()) },
];

/// The reader `format` names, else the one the suffix of `location`'s file name chooses.
pub fn reader(format: Option<&str>, location: &str) -> Result<ReadFn, String> {
    let words = || FORMATS.iter().map(|format| format.word).collect::<Vec<_>>().join(", ");
    if let Some(word) = format {
        let found = FORMATS.iter().find(|format| format.word == word);
        return found.map(|format| format.read).ok_or_else(|| format!("`--format {word}` is not one of {}", words()));
    }
    let name = location.rsplit(['/', '\\']).next().unwrap_or_default();
    let suffix = name.rsplit_once('.').map(|(_, suffix)| suffix.to_ascii_lowercase()).unwrap_or_default();
    let found = FORMATS.iter().find(|format| format.suffixes.contains(&suffix.as_str()));
    found.map(|format| format.read).ok_or_else(|| format!("its suffix names no format; give `--format` ({})", words()))
}

/// The bytes as text, without a leading byte-order mark.
pub fn text(bytes: &[u8]) -> Result<&str, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| format!("it is not UTF-8 text: {error}"))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

/// JSON Lines: an object per line, blank lines skipped; `\r\n` ends a line too.
fn json_lines(bytes: &[u8]) -> Result<Vec<Row>, String> {
    let lines = text(bytes)?.lines().zip(1..).filter(|(line, _)| !line.trim().is_empty());
    lines.map(|(line, at)| serde_json::from_str(line).map_err(|error| format!("line {at}: {error}"))).collect()
}

/// A JSON array of objects; a file that does not start with `[` is read as JSON Lines, as
/// Hugging Face ships many `.json` files.
fn json(bytes: &[u8]) -> Result<Vec<Row>, String> {
    let text = text(bytes)?;
    if !text.trim_start().starts_with('[') {
        return json_lines(text.as_bytes());
    }
    serde_json::from_str(text).map_err(|error| format!("not an array of JSON objects: {error}"))
}
