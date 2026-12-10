//! A diagnostic in a file `vc build` wrote points back at the code that wrote it (D1081): the
//! `<file>.map.json` beside the file gives, per YAML line, the source line and column, and the
//! diagnostic gets a note naming the last entry at or before its line.

use std::collections::BTreeMap;

use serde_json::Value;
use vc_diagnostics::Diagnostics;
use vc_interfaces::{SourceError, SourceProvider};
use vc_model::{SourceFiles, SourcePath, build_mirror};

use crate::edit::FileChange;

/// The largest map read; a larger one is ignored with a notice.
const LARGEST: usize = 1 << 20;

/// A built file's map: the source it was built from, and `[yamlLine, sourceLine, sourceColumn]`
/// entries, 1-based.
struct SourceMap {
    source: String,
    lines: Vec<[u64; 3]>,
}

impl SourceMap {
    /// The note for a diagnostic at YAML line `line`, from the last entry at or before it.
    fn note(&self, line: u32) -> Option<String> {
        let [_, at, column] = self.lines.iter().rev().find(|entry| entry[0] <= u64::from(line))?;
        Some(format!("built by `vc build` from {}:{at}:{column}", self.source))
    }
}

/// Adds a note to each diagnostic in a built file that `files` holds and `changes` does not
/// overlay, from its map; the notices say which maps were ignored and why.
pub fn point_back(
    sources: &dyn SourceProvider,
    (files, changes): (&SourceFiles, &[FileChange]),
    diagnostics: &mut Diagnostics,
) -> Vec<String> {
    let mut maps: BTreeMap<String, Option<SourceMap>> = BTreeMap::new();
    let mut notices = Vec::new();
    for diagnostic in diagnostics.iter_mut() {
        let Some(file) = files.get(diagnostic.primary.span.file) else { continue };
        let path = file.path.as_str();
        if build_mirror(path).is_none() || changes.iter().any(|change| change.path == path) {
            continue;
        }
        let map = maps.entry(path.to_owned()).or_insert_with(|| read_map(sources, path, &mut notices));
        if let Some(note) = map.as_ref().and_then(|map| map.note(diagnostic.primary.span.start.line)) {
            diagnostic.notes.push(note);
        }
    }
    notices
}

/// The map beside the built file at `path`: none when there is none, and none with a notice
/// when it cannot be used. A notice never quotes the map.
fn read_map(sources: &dyn SourceProvider, path: &str, notices: &mut Vec<String>) -> Option<SourceMap> {
    let map_path = SourcePath::new(&format!("{path}.map.json")).ok()?;
    let read = match sources.read_bytes(&map_path) {
        Ok(bytes) => parse(&bytes),
        Err(SourceError::Missing { .. }) => return None,
        Err(_) => Err("it cannot be read"),
    };
    read.map_err(|reason| notices.push(format!("the source map {map_path} is ignored: {reason}"))).ok()
}

/// `bytes` as a map: at most 1 MiB, version 1, its source a path in the project.
fn parse(bytes: &[u8]) -> Result<SourceMap, &'static str> {
    if bytes.len() > LARGEST {
        return Err("it is over 1 MiB");
    }
    let map: Value = serde_json::from_slice(bytes).map_err(|_| "it is not JSON")?;
    if map.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("its version is not 1");
    }
    let source = map.get("source").and_then(Value::as_str).and_then(|source| SourcePath::new(source).ok());
    let Some(source) = source.filter(|source| !source.is_outside() && !source.is_hidden()) else {
        return Err("its source is not a path in the project");
    };
    let lines = map.get("lines").and_then(Value::as_array).ok_or("it has no lines")?;
    let lines = lines.iter().map(entry).collect::<Option<Vec<_>>>().ok_or("a line is not three numbers")?;
    Ok(SourceMap { source: source.to_string(), lines })
}

/// One `[yamlLine, sourceLine, sourceColumn]` entry.
fn entry(value: &Value) -> Option<[u64; 3]> {
    match value.as_array()?.as_slice() {
        [yaml, line, column] => Some([yaml.as_u64()?, line.as_u64()?, column.as_u64()?]),
        _ => None,
    }
}

#[cfg(test)]
#[path = "build_map_tests.rs"]
mod tests;
