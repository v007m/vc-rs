//! CSV and TSV datasets: a header row, then a row per record, every cell text.

use serde_json::Value;

use super::formats::{Row, text};

/// Comma-separated values, quoted as RFC 4180 quotes them.
pub fn csv(bytes: &[u8]) -> Result<Vec<Row>, String> {
    rows(&csv::ReaderBuilder::new(), bytes)
}

/// Tab-separated values, which quote nothing.
pub fn tsv(bytes: &[u8]) -> Result<Vec<Row>, String> {
    let mut reader = csv::ReaderBuilder::new();
    reader.delimiter(b'\t').quoting(false);
    rows(&reader, bytes)
}

fn rows(builder: &csv::ReaderBuilder, bytes: &[u8]) -> Result<Vec<Row>, String> {
    let mut reader = builder.from_reader(text(bytes)?.as_bytes());
    let headers: Vec<String> = reader.headers().map_err(|error| error.to_string())?.iter().map(str::to_owned).collect();
    if let Some(twice) = headers.iter().enumerate().find(|(at, name)| headers[..*at].contains(name)) {
        return Err(format!("the header names the column `{}` twice", twice.1));
    }
    let row = |record: csv::StringRecord| -> Row {
        headers.iter().cloned().zip(record.iter().map(|cell| Value::String(cell.to_owned()))).collect()
    };
    reader.records().map(|record| record.map(row).map_err(|error| error.to_string())).collect()
}
