//! Rubrics (D1236): the presets that ship in the binary, and the project's `rubrics/*.yaml`, by
//! ID. A project rubric is read like a data file (D1263): the compile names each listed rubric
//! file it was not given ([`Rubrics::paths`]), and the engine reads it for the next pass. A
//! rubric file that does not read, that takes a preset's ID or that another file's ID clashes
//! with is V2220.

use std::collections::{BTreeMap, HashMap};

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{Rubric, RubricId};
use vc_parser::Node;

use super::reads::Listing;

/// Where the project's rubrics live.
const FOLDER: &str = "rubrics/";
/// The suffixes a file under [`FOLDER`] has to be a rubric.
const SUFFIXES: [&str; 2] = [".yaml", ".yml"];

/// What a rubric ID names.
pub enum Lookup {
    /// A preset, or a project rubric that read cleanly.
    Read(Rubric),
    /// A project rubric not given yet or that does not read, or any ID while the project's files
    /// are not all listed: nothing to check against.
    Pending,
    /// No preset and no project rubric.
    Unknown,
}

/// The project's rubric files by ID, and the problems reading them found.
pub struct Rubrics {
    /// Each rubric's file, and the rubric once that file was given and read.
    files: BTreeMap<String, (String, Option<Rubric>)>,
    problems: Vec<Diagnostic>,
    /// Whether the project's other files were listed, so every rubric is known.
    complete: bool,
}

impl Rubrics {
    /// The rubrics among the `assets` the project lists and the data files it was `given`.
    pub fn new(given: &HashMap<&str, &Node>, assets: Option<&Listing<'_>>) -> Self {
        let mut rubrics = Self { files: BTreeMap::new(), problems: Vec::new(), complete: assets.is_some() };
        let given: BTreeMap<&str, &Node> =
            given.iter().filter(|(path, _)| folder_id(path).is_some()).map(|(path, root)| (*path, *root)).collect();
        let listed = assets.into_iter().flat_map(|assets| assets.under(FOLDER)).chain(given.keys().copied());
        for (path, id) in listed.filter_map(|path| Some((path, folder_id(path)?))) {
            rubrics.files.entry(id).or_insert_with(|| (path.to_owned(), None));
        }
        for (path, root) in given {
            rubrics.read(path, root);
        }
        rubrics
    }

    /// What `id` names: a preset first, then a project rubric.
    pub fn get(&self, id: &str) -> Lookup {
        if let Some(preset) = vc_parser::preset(id) {
            return Lookup::Read(preset);
        }
        match self.files.get(id) {
            Some((_, Some(rubric))) => Lookup::Read(rubric.clone()),
            None if self.complete => Lookup::Unknown,
            Some((_, None)) | None => Lookup::Pending,
        }
    }

    /// Every rubric ID, the presets first.
    pub fn ids(&self) -> Vec<&str> {
        vc_parser::preset_ids().into_iter().chain(self.files.keys().map(String::as_str)).collect()
    }

    /// The problems the rubric files have.
    pub fn problems(&self) -> &[Diagnostic] {
        &self.problems
    }

    /// The file of each project rubric, for the compile to ask for those it was not given.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.values().map(|(path, _)| path.as_str())
    }

    /// Reads the rubric file at `path`, whose tree is `root`.
    fn read(&mut self, path: &str, root: &Node) {
        let Some(id) = folder_id(path) else { return };
        let at = root.entries().first().map_or(root.span, |entry| entry.key_span);
        if vc_parser::preset(&id).is_some() {
            self.problems.push(preset_id(at, (path, &id)));
            return;
        }
        let Some((first, read)) = self.files.get_mut(&id) else { return };
        if first != path {
            let message = format!("`{path}` and `{first}` both name the rubric `{id}`");
            let diagnostic = Diagnostic::new(Code::V2220, at, message).label("an ID another rubric has");
            self.problems.push(diagnostic.help("rename one of the files: a rubric's ID is its file name in camelCase"));
            return;
        }
        match vc_parser::read_rubric(root, RubricId::new(&id), false) {
            Ok(rubric) => *read = Some(rubric),
            Err(problems) => self.problems.extend(problems),
        }
    }
}

/// V2220 at a project rubric named like a preset.
fn preset_id(at: vc_model::SourceSpan, (path, id): (&str, &str)) -> Diagnostic {
    let message = format!("the rubric `{path}` takes the ID of the preset `{id}`");
    Diagnostic::new(Code::V2220, at, message)
        .label("a preset's ID")
        .help("rename the file: a preset's ID always names the preset, so this rubric could never be used")
}

/// The ID a file under `rubrics/` has: its path below the folder without its suffix, each word in
/// camelCase and dotted (`rubrics/support-tone.yaml` is `supportTone`, D1236).
fn folder_id(path: &str) -> Option<String> {
    let inside = path.strip_prefix(FOLDER)?;
    let stem = SUFFIXES.iter().find_map(|suffix| inside.strip_suffix(suffix)).filter(|stem| !stem.is_empty())?;
    Some(stem.split('/').map(crate::naming::camel_id).collect::<Vec<_>>().join("."))
}

#[cfg(test)]
mod tests {
    use super::folder_id;

    #[test]
    fn files_under_the_folder_are_named_by_their_path() {
        assert_eq!(folder_id("rubrics/support-tone.yaml").as_deref(), Some("supportTone"));
        assert_eq!(folder_id("rubrics/billing/refund_policy.yml").as_deref(), Some("billing.refundPolicy"));
        for other in ["rubrics/tone.json", "datasets/tone.yaml", "rubrics/.yaml"] {
            assert_eq!(folder_id(other), None, "{other}");
        }
    }
}
