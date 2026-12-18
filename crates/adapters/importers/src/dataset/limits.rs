//! The limits of `vc import dataset` (D1472): each refuses with a reason, never cuts silently.

use serde_json::Value;

use super::formats::Row;

/// The limits a dataset is read and written within.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    /// The source's bytes.
    pub source: usize,
    /// The rows written.
    pub rows: usize,
    /// One cell's bytes, as JSON.
    pub cell: usize,
    /// How deep one cell's lists and objects nest.
    pub depth: usize,
    /// The written file's bytes.
    pub output: usize,
}

impl Caps {
    /// 512 MiB read, 100 000 rows, 64 KiB a cell, 32 deep, 64 MiB written.
    pub const STANDARD: Self = Self { source: 512 << 20, rows: 100_000, cell: 64 << 10, depth: 32, output: 64 << 20 };

    /// Refused when the source is over the cap.
    pub fn source(&self, bytes: usize) -> Result<(), String> {
        if bytes > self.source {
            return Err(format!("it is {} MiB, over the {} MiB vc reads", bytes >> 20, self.source >> 20));
        }
        Ok(())
    }

    /// The rows as JSON Lines, refused when there are too many, a cell is too large or too deep,
    /// or the text would be over the cap.
    pub fn written(&self, rows: &[Row]) -> Result<String, String> {
        if rows.len() > self.rows {
            let help = "keep fewer with `--sample <n>` or `--limit <n>`";
            return Err(format!("{} rows would be written, over the {} vc writes; {help}", rows.len(), self.rows));
        }
        let mut text = String::new();
        for (row, at) in rows.iter().zip(1..) {
            self.cells(row, at)?;
            let line = serde_json::to_string(row).map_err(|error| format!("row {at}: {error}"))?;
            if text.len() + line.len() + 1 > self.output {
                return Err(format!("the file would be over {} MiB; keep fewer rows or columns", self.output >> 20));
            }
            text.push_str(&line);
            text.push('\n');
        }
        Ok(text)
    }

    fn cells(&self, row: &Row, at: usize) -> Result<(), String> {
        for (column, cell) in row {
            if depth(cell) > self.depth {
                return Err(format!("row {at}'s `{column}` nests more than {} deep", self.depth));
            }
            let size = cell.as_str().map_or_else(|| cell.to_string().len(), str::len);
            if size > self.cell {
                return Err(format!("row {at}'s `{column}` is over {} KiB", self.cell >> 10));
            }
        }
        Ok(())
    }
}

/// How deep `value`'s lists and objects nest: 0 for a scalar.
fn depth(value: &Value) -> usize {
    match value {
        Value::Array(items) => 1 + items.iter().map(depth).max().unwrap_or(0),
        Value::Object(fields) => 1 + fields.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}
