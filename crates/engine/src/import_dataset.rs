//! `vc import dataset` (D1470-D1473, D1495): the dataset file an importer drafted, through the
//! compile guard, and its provenance note beside it. A file already there is refused unless
//! `--replace` is given; `--out` must be a path in the project.

use indexmap::IndexMap;
use serde_json::{Map, Value};
use vc_interfaces::{DraftDataset, ImportDraft};
use vc_model::SourcePath;

use crate::authoring::{Authoring, refused};
use crate::edit::FileChange;
use crate::{Changes, Engine, EngineError, ImportRequest};

/// The rows `--dry-run` shows of a dataset, and how much of each.
const SHOWN_ROWS: usize = 3;
const SHOWN_CHARS: usize = 200;

/// The warning every dataset import ends with.
const SHIPS_NONE: &str = "vc ships none of this data; check the licence and terms before you commit or share this file";

impl Engine {
    /// The files `draft`'s datasets become: each dataset through the compile guard, then its
    /// note, which the guard does not read.
    pub(crate) fn dataset_changes(
        &self,
        project: &Authoring,
        draft: &ImportDraft,
        request: &ImportRequest,
    ) -> Result<Changes, EngineError> {
        let mut files = Vec::new();
        let mut notes = Vec::new();
        let mut titles = Vec::new();
        let replace = request.dataset.as_ref().is_some_and(|options| options.replace);
        for dataset in &draft.datasets {
            files.push(self.dataset_file(&dataset.path, &dataset.text, replace)?);
            notes.push(self.dataset_file(&dataset.note_path(), &dataset.note, replace)?);
            titles.extend(dataset_titles(dataset, &request.source));
        }
        titles.extend(draft.notes.iter().map(|note| format!("  {}", note.message)));
        titles.push(format!("  {SHIPS_NONE}"));
        let mut changes = self.guarded(project, Changes { files, titles })?;
        changes.files.extend(notes);
        Ok(changes)
    }

    /// The first rows of the dataset `changes` writes, masked leaf by leaf as a run's values
    /// are (a column named like a secret whole), and cut at 200 characters: what
    /// `vc import dataset --dry-run` shows instead of a diff. Every value is masked when the
    /// project's secrets cannot be loaded.
    pub async fn dataset_rows(&self, changes: &Changes) -> Vec<String> {
        let Some(file) = changes.files.first() else { return Vec::new() };
        let mut rows = Vec::new();
        for row in file.after.lines().take(SHOWN_ROWS) {
            let masked = match serde_json::from_str::<IndexMap<String, Value>>(row) {
                Ok(cells) => self.masked_row(cells).await,
                Err(_) => self.masked_text(row).await,
            };
            let cut: String = masked.chars().take(SHOWN_CHARS).collect();
            rows.push(if cut.len() < masked.len() { format!("{cut}…") } else { cut });
        }
        rows
    }

    /// `cells` masked one by one, each under its column's name, in column order.
    async fn masked_row(&self, cells: IndexMap<String, Value>) -> String {
        let mut masked = IndexMap::with_capacity(cells.len());
        for (column, cell) in cells {
            let mut one = self.masked_json(Value::Object(Map::from_iter([(column.clone(), cell)]))).await;
            masked.insert(column.clone(), one.get_mut(&column).map(Value::take).unwrap_or_default());
        }
        serde_json::to_string(&masked).unwrap_or_default()
    }

    /// The change that writes `text` at `path`, a path in the project; one already there is
    /// refused unless `replace`.
    fn dataset_file(&self, path: &str, text: &str, replace: bool) -> Result<FileChange, EngineError> {
        let help = "give `--out` a .jsonl path in the project, such as `datasets/rows.jsonl`";
        let path =
            SourcePath::new(path).map_err(|_| refused(format!("`{path}` is not a path in the project"), help))?;
        let before = self.kept_text(path.as_str());
        if before.is_some() && !replace {
            return Err(refused(format!("{path} exists"), "give `--replace` to write over it"));
        }
        Ok(FileChange { path: path.to_string(), before, after: text.to_owned(), moved_from: None })
    }
}

/// `Import 24 of 120 rows from dl/jbb into datasets/jbb.jsonl`, then its columns, seed and note.
fn dataset_titles(dataset: &DraftDataset, source: &str) -> Vec<String> {
    let mut titles =
        vec![format!("Import {} of {} rows from {source} into {}", dataset.written, dataset.read, dataset.path)];
    titles.push(format!("  columns: {}", dataset.columns.join(", ")));
    titles.extend(dataset.seed.map(|seed| format!("  seed: {seed} (`--seed {seed}` draws the same rows)")));
    titles.push(format!("  provenance: {}", dataset.note_path()));
    titles
}

#[cfg(test)]
#[path = "import_dataset_tests.rs"]
mod tests;
