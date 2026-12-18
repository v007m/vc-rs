//! `vc import dataset` (D1470-D1473, D1494, D1495): a local JSON Lines, JSON, CSV, TSV or
//! Parquet file, or a Hugging Face dataset folder, as a dataset file of JSON Lines, shaped by
//! `--map`, `--where`, `--sample`, `--limit`, `--tags` and `--keep`, within the limits of
//! [`Caps`], with a provenance note beside it. Nothing is fetched: a URL or `hf:` source is
//! refused with download help.

mod formats;
mod hf;
mod limits;
mod names;
mod note;
mod parquet;
mod shape;
mod table;

use std::sync::Arc;

use async_trait::async_trait;
use vc_interfaces::{
    DatasetOptions, DraftDataset, ImportDraft, ImportError, ImportNote, ImportOptions, ImportSource, Importer,
    SpecFetcher,
};

use limits::Caps;
use names::kebab;

/// Above this many rows a note says `vc check` reads the whole file on every compile.
const MANY_ROWS: usize = 10_000;

/// Why a URL or Hub source is refused.
const LOCAL_ONLY: &str = "vc reads a local copy of a dataset; download it with `huggingface-cli download <id> \
                          --repo-type dataset --local-dir <dir>` or `git clone https://huggingface.co/datasets/<id>`, \
                          then import the folder or a file in it";

/// Why a dataset import without options (the terminal UI's Import tab) is refused.
const NO_OPTIONS: &str =
    "a dataset is imported with `vc import dataset <file-or-folder>`; the terminal and web UIs do not import datasets";

/// What a dataset import reads.
const SOURCE_HELP: &str = "give a .jsonl, .json, .csv, .tsv or .parquet file, or a dataset folder, in the project; \
                           download a Hub dataset first with `huggingface-cli download <id> --repo-type dataset \
                           --local-dir <dir>`";

/// Reads a local dataset file, or a Hugging Face dataset folder through the fetcher, into one
/// [`DraftDataset`].
pub struct DatasetImporter {
    fetcher: Arc<dyn SpecFetcher>,
}

/// What was read: the source as written, each file's path and bytes, and for a folder the config
/// and split picked and its card.
pub struct Read {
    location: String,
    files: Vec<(String, Vec<u8>)>,
    folder: Option<hf::Picked>,
}

impl Read {
    /// One file, its bytes already read.
    fn file(source: &ImportSource) -> Self {
        Self {
            location: source.location.clone(),
            files: vec![(source.location.clone(), source.bytes.clone())],
            folder: None,
        }
    }
}

impl DatasetImporter {
    /// An importer that lists and reads a dataset folder's files through `fetcher`.
    #[must_use]
    pub fn new(fetcher: Arc<dyn SpecFetcher>) -> Self {
        Self { fetcher }
    }

    /// The folder at `location`: its card, the config and split `options` picks, and their files.
    async fn folder(&self, location: &str, listed: &[String], options: &DatasetOptions) -> Result<Read, String> {
        let at = |path: &str| format!("{}/{path}", location.trim_end_matches('/'));
        let card = match listed.iter().find(|path| path.as_str() == "README.md") {
            Some(readme) => self.card(&at(readme)).await?,
            None => hf::Card::default(),
        };
        let picked = hf::pick(listed, card, options)?;
        let mut files = Vec::new();
        for path in &picked.files {
            files.push((path.clone(), self.fetcher.fetch(&at(path)).await.map_err(|error| error.to_string())?));
        }
        Ok(Read { location: location.to_owned(), files, folder: Some(picked) })
    }

    /// The card in the `README.md` at `path`: its front matter, decoded as YAML.
    async fn card(&self, path: &str) -> Result<hf::Card, String> {
        let bytes = self.fetcher.fetch(path).await.map_err(|error| error.to_string())?;
        let text = String::from_utf8_lossy(&bytes);
        let Some(front) = hf::front_matter(&text) else { return Ok(hf::Card::default()) };
        let decoded = self.fetcher.decode(path, front.as_bytes()).map_err(|error| error.to_string())?;
        Ok(hf::Card::of(&decoded))
    }

    async fn read_source(&self, source: &ImportSource, options: &DatasetOptions) -> Result<Read, String> {
        if source.location.contains("://") || source.location.starts_with("hf:") {
            return Err(LOCAL_ONLY.to_owned());
        }
        let listed = if source.bytes.is_empty() { self.fetcher.list(&source.location).await } else { Ok(Vec::new()) };
        let listed = listed.map_err(|error| error.to_string())?;
        if !listed.is_empty() {
            return self.folder(&source.location, &listed, options).await;
        }
        if options.format.as_deref() == Some("hf") {
            return Err("`--format hf` reads a dataset folder; give the folder".to_owned());
        }
        Ok(Read::file(source))
    }
}

#[async_trait]
impl Importer for DatasetImporter {
    async fn read(&self, source: &ImportSource, opts: &ImportOptions) -> Result<ImportDraft, ImportError> {
        let invalid = |reason: String| ImportError::Invalid { location: source.location.clone(), reason };
        let options = opts.dataset.as_ref().ok_or_else(|| invalid(NO_OPTIONS.to_owned()))?;
        let read = self.read_source(source, options).await.map_err(invalid)?;
        let (dataset, notes) = drafted(&read, options, &Caps::STANDARD).map_err(invalid)?;
        let notes = notes.into_iter().map(|message| ImportNote { at: dataset.path.clone(), message }).collect();
        Ok(ImportDraft { datasets: vec![dataset], notes, ..ImportDraft::default() })
    }

    fn source_help(&self) -> Option<&'static str> {
        Some(SOURCE_HELP)
    }

    fn local_only(&self) -> bool {
        true
    }

    fn reads_folders(&self) -> bool {
        true
    }
}

/// The dataset `read` makes under `options`, within `caps`, and the notes on it.
fn drafted(read: &Read, options: &DatasetOptions, caps: &Caps) -> Result<(DraftDataset, Vec<String>), String> {
    if read.location.contains("://") || read.location.starts_with("hf:") {
        return Err(LOCAL_ONLY.to_owned());
    }
    caps.source(read.files.iter().map(|(_, bytes)| bytes.len()).sum())?;
    let format = options.format.as_deref().filter(|format| *format != "hf");
    let mut rows = Vec::new();
    for (path, bytes) in &read.files {
        let found = formats::reader(format, path)?(bytes);
        rows.extend(found.map_err(|why| if read.folder.is_some() { format!("{path}: {why}") } else { why })?);
    }
    let count = rows.len();
    let shaped = shape::shape(rows, options)?;
    let text = caps.written(&shaped.rows)?;
    let mut notes = shaped.notes;
    if shaped.rows.len() > MANY_ROWS {
        notes.push(format!("{} rows: `vc check` reads the whole file on every compile", shaped.rows.len()));
    }
    let path = path(&read.location, options)?;
    let written = shaped.rows.len();
    let mut dataset = DraftDataset {
        path,
        text,
        read: count,
        written,
        columns: shaped.columns,
        seed: shaped.seed,
        note: String::new(),
    };
    dataset.note = note::note(read, options, &dataset);
    Ok((dataset, notes))
}

/// `--out`, else `datasets/<name>.jsonl`, the name `--id` or the source's file or folder name up
/// to its first dot, kebab-cased.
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

#[cfg(test)]
mod hf_tests;
