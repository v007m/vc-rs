//! What `vc import dataset` makes of the rows it reads, and the dataset file it drafts
//! (D1470-D1472, D1494): JSON Lines under `datasets/`, which `examples` and `forEach` read with
//! `$file`.

/// What `vc import dataset` was asked to make of the rows it reads. The steps run in this
/// order: map, where, sample, limit, tags, keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct DatasetOptions {
    /// `--format`: `jsonl`, `json`, `csv`, `tsv` or `parquet`; from the source's suffix when not
    /// given.
    pub format: Option<String>,
    /// `--id`: the dataset's name, written as `datasets/<name>.jsonl`; the source's file name,
    /// kebab-cased, when not given.
    pub name: Option<String>,
    /// `--out`: the project-relative `.jsonl` to write instead of `datasets/<name>.jsonl`.
    pub out: Option<String>,
    /// `--map <to>=<from>`, in order: column `to` from the dotted path `from`.
    pub map: Vec<(String, String)>,
    /// `--where <column>=<value>`: only rows whose cell, as text, is the value; all must hold.
    pub filters: Vec<(String, String)>,
    /// `--sample <n>`: n rows drawn with `seed`, in source order.
    pub sample: Option<usize>,
    /// `--seed`: what `--sample` draws with; the engine picks a fresh one when not given.
    pub seed: Option<u64>,
    /// `--limit <n>`: only the first n rows.
    pub limit: Option<usize>,
    /// `--tags <column>`: a `tags` list column from that column's values, kebab-cased.
    pub tags: Option<String>,
    /// `--tag-prefix <ns>`: each tag from `--tags` as `<ns>-<value>`.
    pub tag_prefix: Option<String>,
    /// `--keep`: only these columns, in this order.
    pub keep: Vec<String>,
    /// `--config`: a Hugging Face folder's config; its `default: true` one, else its only one.
    pub config: Option<String>,
    /// `--split`: a Hugging Face folder's split; `test`, else its only one.
    pub split: Option<String>,
    /// `--licence`: the licence the provenance note records when the card names none.
    pub licence: Option<String>,
    /// `--replace`: the engine writes over a dataset file already there, which it otherwise
    /// refuses; the importer reads nothing from it.
    pub replace: bool,
}

/// One dataset file of a draft: JSON Lines, a row per line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct DraftDataset {
    /// The project-relative path: `datasets/<name>.jsonl`, or `--out`.
    pub path: String,
    /// The file's text: a JSON object per line.
    pub text: String,
    /// The rows read from the source.
    pub read: usize,
    /// The rows written.
    pub written: usize,
    /// The columns written, in order.
    pub columns: Vec<String>,
    /// The seed `--sample` drew with.
    pub seed: Option<u64>,
    /// The provenance note written beside it, `<name>.source.md` (D1473): never an absolute path.
    pub note: String,
}

impl DraftDataset {
    /// Where the provenance note goes: the dataset's path with `.source.md` for `.jsonl`.
    #[must_use]
    pub fn note_path(&self) -> String {
        format!("{}.source.md", self.path.strip_suffix(".jsonl").unwrap_or(&self.path))
    }
}
