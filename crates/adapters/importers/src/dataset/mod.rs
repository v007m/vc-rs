//! `vc import dataset` (D1470-D1472, D1494): a local JSON Lines, JSON, CSV, TSV or Parquet file
//! as a dataset file of JSON Lines, shaped by `--map`, `--where`, `--sample`, `--limit`, `--tags`
//! and `--keep`, within the limits of [`Caps`]. Nothing is fetched: a URL or `hf:` source is
//! refused with download help.

mod formats;
mod limits;
mod names;
mod parquet;
mod shape;
mod table;

use async_trait::async_trait;
use vc_interfaces::{
    DatasetOptions, DraftDataset, ImportDraft, ImportError, ImportNote, ImportOptions, ImportSource, Importer,
};

use limits::Caps;
use names::kebab;

/// Above this many rows a note says `vc check` reads the whole file on every compile.
const MANY_ROWS: usize = 10_000;

/// Why a URL or Hub source is refused.
const LOCAL_ONLY: &str = "vc reads a local copy of a dataset; download it with `huggingface-cli download <id> \
                          --repo-type dataset --local-dir <dir>` or `git clone https://huggingface.co/datasets/<id>`, \
                          then import the folder or a file in it";

/// Reads a local dataset file into one [`DraftDataset`].
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct DatasetImporter;

#[async_trait]
impl Importer for DatasetImporter {
    async fn read(&self, source: &ImportSource, opts: &ImportOptions) -> Result<ImportDraft, ImportError> {
        let invalid = |reason: String| ImportError::Invalid { location: source.location.clone(), reason };
        let options = opts.dataset.as_ref().ok_or_else(|| invalid("no dataset options were given".to_owned()))?;
        let (dataset, notes) = drafted(source, options, &Caps::STANDARD).map_err(invalid)?;
        let notes = notes.into_iter().map(|message| ImportNote { at: dataset.path.clone(), message }).collect();
        Ok(ImportDraft { datasets: vec![dataset], notes, ..ImportDraft::default() })
    }

    fn source_help(&self) -> Option<&'static str> {
        Some("give a .jsonl, .json, .csv, .tsv or .parquet file in the project")
    }
}

/// The dataset `source` makes under `options`, within `caps`, and the notes on it.
fn drafted(
    source: &ImportSource,
    options: &DatasetOptions,
    caps: &Caps,
) -> Result<(DraftDataset, Vec<String>), String> {
    if source.location.contains("://") || source.location.starts_with("hf:") {
        return Err(LOCAL_ONLY.to_owned());
    }
    caps.source(source.bytes.len())?;
    let rows = formats::reader(options.format.as_deref(), &source.location)?(&source.bytes)?;
    let read = rows.len();
    let shaped = shape::shape(rows, options)?;
    let text = caps.written(&shaped.rows)?;
    let mut notes = shaped.notes;
    if shaped.rows.len() > MANY_ROWS {
        notes.push(format!("{} rows: `vc check` reads the whole file on every compile", shaped.rows.len()));
    }
    let path = path(&source.location, options)?;
    let dataset =
        DraftDataset { path, text, read, written: shaped.rows.len(), columns: shaped.columns, seed: shaped.seed };
    Ok((dataset, notes))
}

/// `--out`, else `datasets/<name>.jsonl`, the name `--id` or the source's file name up to its
/// first dot, kebab-cased.
fn path(location: &str, options: &DatasetOptions) -> Result<String, String> {
    if let Some(out) = &options.out {
        let fits = std::path::Path::new(out).extension().is_some_and(|suffix| suffix == "jsonl");
        return if fits { Ok(out.clone()) } else { Err(format!("`--out {out}` is not a .jsonl file")) };
    }
    let file = location.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default();
    let name = options.name.clone().unwrap_or_else(|| kebab(file.split('.').next().unwrap_or_default()));
    if name.is_empty() || kebab(&name) != name {
        return Err(format!("`--id {name}` is not lower kebab-case words; try `--id {}`", kebab(&name)));
    }
    Ok(format!("datasets/{name}.jsonl"))
}

#[cfg(test)]
mod tests;
