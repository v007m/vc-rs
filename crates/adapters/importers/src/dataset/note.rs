//! The provenance note beside an imported dataset (D1473, D1495): where it came from (never an
//! absolute path, so a home folder is never committed), each file read with its sha256, the
//! licence and gated terms, the counts, the column map and seed, and the command to re-run.

use std::fmt::Write as _;

use sha2::{Digest, Sha256};
use vc_interfaces::{DatasetOptions, DraftDataset};

use super::Read;

/// The line every note ends its head with.
pub const SHIPS_NONE: &str =
    "vc ships none of this data; check the licence and terms before you commit or share this file.";

/// The note on `dataset`, made from `read` under `options`.
pub fn note(read: &Read, options: &DatasetOptions, dataset: &DraftDataset) -> String {
    let mut note = format!("# Where `{}` came from\n\n{SHIPS_NONE}\n\n", dataset.path);
    let _ = writeln!(note, "- Source: `{}`", shown(&read.location));
    if let Some(picked) = &read.folder {
        let _ = writeln!(note, "- Config: `{}`; split: `{}`", picked.config, picked.split);
    }
    let card = read.folder.as_ref().and_then(|picked| picked.card.licence.clone());
    let licence = card.map(|licence| format!("{licence} (from the card)"));
    let licence =
        licence.or_else(|| options.licence.as_ref().map(|licence| format!("{licence} (given with `--licence`)")));
    let _ = writeln!(note, "- Licence: {}", licence.as_deref().unwrap_or("unknown"));
    if let Some(gated) = read.folder.as_ref().and_then(|picked| picked.card.gated.as_deref()) {
        let _ = writeln!(note, "- Gated terms: {}", gated.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    let _ = writeln!(note, "- Rows: {} read, {} written", dataset.read, dataset.written);
    let _ = writeln!(note, "- Columns: {}", dataset.columns.join(", "));
    for (to, from) in &options.map {
        let _ = writeln!(note, "- Column `{to}` from `{from}`");
    }
    if let Some(seed) = dataset.seed {
        let _ = writeln!(note, "- Seed: {seed}");
    }
    note.push_str("- Files read:\n");
    for (path, bytes) in &read.files {
        let _ = writeln!(note, "  - `{}` sha256 {}", shown(path), hex(&Sha256::digest(bytes)));
    }
    let _ = writeln!(note, "\nTo make it again:\n\n```\n{}\n```", command(&read.location, options, dataset.seed));
    note
}

/// A path as the note shows it: as written when relative, else only its last part.
fn shown(path: &str) -> &str {
    let absolute = path.starts_with(['/', '\\', '~']) || path.get(1..2) == Some(":");
    if absolute { path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default() } else { path }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The `vc import dataset` command that makes the file again, with the seed drawn.
fn command(location: &str, options: &DatasetOptions, seed: Option<u64>) -> String {
    let one = |flag: &'static str, value: Option<String>| value.map(|value| (flag, value));
    let number = |value: Option<usize>| value.map(|n| n.to_string());
    let singles = [
        one("--format", options.format.clone()),
        one("--id", options.name.clone()),
        one("--out", options.out.clone()),
        one("--config", options.config.clone()),
        one("--split", options.split.clone()),
        one("--sample", number(options.sample)),
        one("--seed", seed.map(|n| n.to_string())),
        one("--limit", number(options.limit)),
        one("--tags", options.tags.clone()),
        one("--tag-prefix", options.tag_prefix.clone()),
        one("--licence", options.licence.clone()),
    ];
    let mapped = options.map.iter().map(|(to, from)| ("--map", format!("{to}={from}")));
    let filtered = options.filters.iter().map(|(column, value)| ("--where", format!("{column}={value}")));
    let kept = options.keep.iter().map(|column| ("--keep", column.clone()));
    let flags = singles.into_iter().flatten().chain(mapped).chain(filtered).chain(kept);
    let words = flags.map(|(flag, value)| format!("{flag} {}", quoted(&value)));
    std::iter::once(format!("vc import dataset {}", quoted(shown(location)))).chain(words).collect::<Vec<_>>().join(" ")
}

/// `text` as a shell word: as it is when plain, else in single quotes.
fn quoted(text: &str) -> String {
    let plain = !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c));
    if plain { text.to_owned() } else { format!("'{}'", text.replace('\'', r"'\''")) }
}
