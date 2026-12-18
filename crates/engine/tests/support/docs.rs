//! What the docs tests share: where the pages are, which fenced blocks they read and how a block
//! is classified, and a page's prose. Included by `#[path = "support/docs.rs"] mod docs;`.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use crate::support::{Block, Outcome};
use vc_model::{FileKind, SourcePath};

/// The word in a fence's info string that leaves its block out.
pub const SKIP: &str = "skip";

/// The word in a fence's info string that marks its block wrong on purpose.
pub const WRONG: &str = "wrong";

/// The secret schema's path: a `dotenv` block titled with it is a whole file.
pub const SCHEMA: &str = ".env.schema";

/// The languages other than YAML whose blocks are whole files when titled with their path.
pub const ATTACHED: [&str; 6] = ["dotenv", "ts", "js", "json", "graphql", "proto"];

/// The mark at the end of a title that makes its block a fragment.
pub const EXCERPT: &str = "(excerpt)";

/// The folders a project keeps at its root, which a path written from a file under
/// `services/<service>/` does not reach without a leading `/` or `../../`.
pub const ROOT_FOLDERS: [&str; 5] = ["schemas", "hooks", "certs", "specs", "datasets"];

/// Whether `path` (a project path) is a root folder nested under `services/<service>/`: a path
/// that was meant from the project root and was read from the file's folder.
pub fn nested_root_folder(path: &str) -> bool {
    let mut parts = path.split('/');
    parts.next() == Some("services") && parts.nth(1).is_some_and(|folder| ROOT_FOLDERS.contains(&folder))
}

/// The repository root.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The files under `dir`, at any depth, whose extension is `extension`, sorted.
pub fn files_under(dir: &Path, extension: &str) -> Outcome<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(files_under(&path, extension)?);
        } else if path.extension().is_some_and(|ext| ext == extension) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// `text` when it is the path of a definition file, or of a project rubric
/// (`rubrics/<name>.yaml`, D1236), which a `judge` score on the same page reads.
pub fn definition(text: &str) -> Option<String> {
    let path = SourcePath::new(text).ok()?;
    let rubric =
        text.starts_with("rubrics/") && std::path::Path::new(text).extension().is_some_and(|ext| ext == "yaml");
    (FileKind::from_path(&path).is_some() || rubric).then(|| text.to_owned())
}

/// The path a title names: the title, less a note in parentheses other than [`EXCERPT`] (`(as imported)`).
fn titled_path(title: &str) -> Option<&str> {
    if title.ends_with(EXCERPT) {
        return None;
    }
    match title.rsplit_once(" (") {
        Some((path, note)) if note.ends_with(')') && !path.contains(' ') => Some(path),
        _ => Some(title),
    }
}

/// Whether the check reads `block`: fenced as `yaml`, or in an [`ATTACHED`] language and titled
/// with its path, without [`SKIP`].
pub fn checked(block: &Block) -> bool {
    let mut words = block.info.split_whitespace();
    let language = words.next().unwrap_or_default();
    let read = language == "yaml" || (ATTACHED.contains(&language) && attached(block).is_some());
    read && !words.any(|word| word == SKIP)
}

/// The project file a block in another language than YAML is, by its title: the secret schema
/// or a path in a folder, not marked [`EXCERPT`].
pub fn attached(block: &Block) -> Option<String> {
    let title = title(&block.info).and_then(titled_path)?;
    SourcePath::new(title).ok()?;
    (title == SCHEMA || title.contains('/')).then(|| title.to_owned())
}

/// Whether `block` is marked [`WRONG`].
pub fn wrong(block: &Block) -> bool {
    block.info.split_whitespace().any(|word| word == WRONG)
}

/// The `title="…"` of a fence's info string.
pub fn title(info: &str) -> Option<&str> {
    let (_, rest) = info.split_once("title=\"")?;
    rest.split_once('"').map(|(title, _)| title)
}

/// The path a block names as its file, by its title, its first line or the heading over it; none
/// when its title is marked [`EXCERPT`].
pub fn named_path(heading: &str, block: &Block) -> Option<String> {
    if !block.info.starts_with("yaml") {
        return attached(block);
    }
    let given = title(&block.info);
    if given.is_some_and(|title| title.ends_with(EXCERPT)) {
        return None;
    }
    let titled = given.and_then(titled_path).and_then(definition);
    let first = block.first.strip_prefix("# ").and_then(definition);
    let headed = || heading.strip_prefix('`').and_then(|rest| rest.strip_suffix('`')).and_then(definition);
    titled.or(first).or_else(headed)
}

/// Whether `text` is an excerpt though it names its file: its top level is a list or indented,
/// or a line of just `...` stands for lines left out.
pub fn excerpt(text: &str) -> bool {
    let content = |line: &&str| !line.trim().is_empty() && !line.trim_start().starts_with('#');
    let first = text.lines().find(content);
    let listed = first.is_some_and(|line| line.starts_with([' ', '\t']) || line.starts_with("- "));
    listed || text.lines().any(|line| line.trim() == "...")
}

/// The pages the docs guards read: the docs site's, the agent skill's and the README, as (name, text).
pub fn site_pages() -> Outcome<Vec<(String, String)>> {
    let root = root();
    let mut paths = files_under(&root.join("site/src/content/docs"), "mdx")?;
    paths.extend(files_under(&root.join("skills"), "md")?);
    paths.push(root.join("README.md"));
    let mut pages = Vec::new();
    for path in paths {
        // Forward slashes on every OS, so a page name compares equal to a path written in a test.
        let name = path.strip_prefix(&root).unwrap_or(&path).display().to_string().replace('\\', "/");
        pages.push((name, fs::read_to_string(&path)?));
    }
    Ok(pages)
}

/// The lines of `page` outside fenced blocks, with their line numbers from 1.
pub fn prose(page: &str) -> Vec<(usize, &str)> {
    let mut fenced = false;
    let mut lines = Vec::new();
    for (at, line) in page.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            lines.push((at + 1, line));
        }
    }
    lines
}
