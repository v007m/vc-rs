//! Which SDKs `vc build` hands off to (D335, D1080): Node when `package.json` lists
//! `@v007m/vibranium-sdk` in `dependencies` or `devDependencies`, Python when `pyproject.toml` or
//! a root `requirements*.txt` has a requirement named exactly `vibranium`; and how each starts.
//! Names are matched exactly, so `pytest-vibranium` and `vibranium-cli` do not count.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The Node SDK's package name.
pub const NODE_SDK: &str = "@v007m/vibranium-sdk";

/// The Python SDK's distribution name.
const PYTHON_SDK: &str = "vibranium";

/// The bin of the Node SDK that runs its build.
const NODE_BIN: &str = "vibranium-sdk";

/// Whether the root's `package.json` lists the Node SDK.
pub fn lists_node(root: &Path) -> bool {
    let Some(manifest) = json(&root.join("package.json")) else { return false };
    ["dependencies", "devDependencies"]
        .iter()
        .any(|key| manifest.get(key).and_then(|deps| deps.get(NODE_SDK)).is_some())
}

/// Whether the root's `pyproject.toml` or a `requirements*.txt` there requires the Python SDK.
pub fn lists_python(root: &Path) -> bool {
    let pyproject = std::fs::read_to_string(root.join("pyproject.toml")).is_ok_and(|text| pyproject_requires(&text));
    pyproject || requirement_files(root).iter().any(|text| text.lines().any(requirement_line))
}

/// The script the installed Node SDK runs its build with: `bin["vibranium-sdk"]` of
/// `node_modules/@v007m/vibranium-sdk/package.json`, refused when the package resolves outside
/// the root or the bin outside the package.
pub fn node_script(root: &Path) -> Result<PathBuf, String> {
    let installed = root.join("node_modules").join(NODE_SDK);
    let package = std::fs::canonicalize(&installed).map_err(|_| format!("{NODE_SDK} is not installed"))?;
    let real_root = std::fs::canonicalize(root).map_err(|error| error.to_string())?;
    if !package.starts_with(&real_root) {
        return Err(format!("{NODE_SDK} resolves to a folder outside the project"));
    }
    let manifest = json(&package.join("package.json")).ok_or_else(|| format!("{NODE_SDK} has no package.json"))?;
    let bin = manifest.get("bin").and_then(|bin| bin.get(NODE_BIN)).and_then(Value::as_str);
    let bin = bin.ok_or_else(|| format!("{NODE_SDK} has no `{NODE_BIN}` bin"))?;
    let script = std::fs::canonicalize(package.join(bin)).map_err(|_| format!("the `{NODE_BIN}` bin is missing"))?;
    if !script.starts_with(&package) {
        return Err(format!("the `{NODE_BIN}` bin leads outside {NODE_SDK}"));
    }
    Ok(script)
}

/// The project's Python: `VIBRANIUM_PYTHON`, `$VIRTUAL_ENV`'s, the root's `.venv`'s, then
/// `python3` or `python` on `PATH`.
pub fn python(root: &Path) -> Option<PathBuf> {
    if let Some(chosen) = std::env::var_os("VIBRANIUM_PYTHON").filter(|chosen| !chosen.is_empty()) {
        return Some(PathBuf::from(chosen));
    }
    let venvs = std::env::var_os("VIRTUAL_ENV").into_iter().map(PathBuf::from).chain([root.join(".venv")]);
    if let Some(found) = venvs.map(|venv| venv_python(&venv)).find(|python| python.is_file()) {
        return Some(found);
    }
    ["python3", "python"].into_iter().find_map(on_path)
}

/// The interpreter of the virtual environment at `venv`.
fn venv_python(venv: &Path) -> PathBuf {
    if cfg!(windows) { venv.join("Scripts").join("python.exe") } else { venv.join("bin").join("python") }
}

/// The program `name` in a folder on `PATH`.
fn on_path(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { OsString::from(format!("{name}.exe")) } else { OsString::from(name) };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|folder| folder.join(&file)).find(|candidate| candidate.is_file())
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The text of each `requirements*.txt` at the root.
fn requirement_files(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    let paths = entries.filter_map(Result::ok).map(|entry| entry.path());
    let wanted = |path: &PathBuf| {
        let text = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("txt"));
        text && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("requirements"))
    };
    paths.filter(wanted).filter_map(|path| std::fs::read_to_string(path).ok()).collect()
}

/// Whether a requirements-file line requires the SDK; options (`-r`, `-e`) and comments do not.
fn requirement_line(line: &str) -> bool {
    let line = line.split(" #").next().unwrap_or_default().trim();
    !line.starts_with(['-', '#']) && names_sdk(line)
}

/// Whether `pyproject.toml` requires the SDK: a string in `[project]`'s `dependencies`, in
/// `[project.optional-dependencies]` or `[dependency-groups]`, or a `vibranium =` key in a Poetry
/// dependencies table. Other tables (`[tool.mypy]`, hatch envs) never count.
fn pyproject_requires(text: &str) -> bool {
    let (mut table, mut key) = (String::new(), String::new());
    let mut depth = 0_usize;
    for line in text.lines() {
        let trimmed = line.trim();
        if depth == 0 && trimmed.starts_with('[') {
            table = header(trimmed);
            continue;
        }
        if depth == 0 {
            key = assigned_key(trimmed);
            if poetry_table(&table) && normalized(&key) == PYTHON_SDK {
                return true;
            }
        }
        let strings = array_strings(trimmed, &mut depth);
        if lists_requirements(&table, &key) && strings.iter().any(|text| names_sdk(text)) {
            return true;
        }
    }
    false
}

/// The table a header line opens, its dotted parts unquoted: `[tool.poetry.dependencies]`.
fn header(line: &str) -> String {
    let inner = line.trim_start_matches('[').split(']').next().unwrap_or_default();
    inner.split('.').map(|part| part.trim().trim_matches(['"', '\''])).collect::<Vec<_>>().join(".")
}

/// The key a `key = value` line assigns, unquoted; empty for any other line.
fn assigned_key(line: &str) -> String {
    let key = line.split_once('=').map_or("", |(key, _)| key);
    key.trim().trim_matches(['"', '\'']).to_owned()
}

/// The tables whose every array lists requirements (PEP 621 extras, PEP 735 groups).
const REQUIREMENT_TABLES: &[&str] = &["project.optional-dependencies", "dependency-groups"];

/// Whether the arrays under `key` in `table` list requirements.
fn lists_requirements(table: &str, key: &str) -> bool {
    REQUIREMENT_TABLES.contains(&table)
        || (table == "project" && (key == "dependencies" || key.starts_with("optional-dependencies.")))
}

/// Whether `table` is a Poetry dependencies table, whose keys are requirement names.
fn poetry_table(table: &str) -> bool {
    matches!(table, "tool.poetry.dependencies" | "tool.poetry.dev-dependencies")
        || table.strip_prefix("tool.poetry.group.").is_some_and(|rest| rest.ends_with(".dependencies"))
}

/// The strings `line` holds inside an array, tracking the array depth across lines.
fn array_strings(line: &str, depth: &mut usize) -> Vec<String> {
    let mut found = Vec::new();
    let mut quoted: Option<(char, String)> = None;
    for c in line.chars() {
        match &mut quoted {
            Some((quote, text)) if c == *quote => {
                found.extend((*depth > 0).then(|| std::mem::take(text)));
                quoted = None;
            }
            Some((_, text)) => text.push(c),
            None if c == '"' || c == '\'' => quoted = Some((c, String::new())),
            None if c == '#' => break,
            None if c == '[' => *depth += 1,
            None if c == ']' => *depth = depth.saturating_sub(1),
            None => {}
        }
    }
    found
}

/// Whether the PEP 508 requirement `text` names the SDK: its name, normalized, is `vibranium`.
fn names_sdk(text: &str) -> bool {
    let text = text.trim();
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))).unwrap_or(text.len());
    end > 0 && normalized(&text[..end]) == PYTHON_SDK
}

/// A distribution name as PEP 503 compares it: lowercase, each run of `-`, `_` and `.` as `-`.
fn normalized(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().map(|c| c.to_ascii_lowercase()) {
        let c = if matches!(c, '_' | '.') { '-' } else { c };
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{names_sdk, pyproject_requires, requirement_line};

    #[test]
    fn a_requirement_counts_only_when_its_name_is_exactly_vibranium() {
        for yes in ["vibranium", "Vibranium>=0.1", "vibranium[pytest] ; python_version>'3.9'", "vibranium @ file:///x"]
        {
            assert!(names_sdk(yes), "{yes}");
        }
        for no in ["pytest-vibranium", "vibranium-cli", "vibraniums", "", ">=1"] {
            assert!(!names_sdk(no), "{no}");
        }
        assert!(requirement_line("vibranium==0.1  # the SDK") && !requirement_line("-r vibranium.txt"));
        assert!(!requirement_line("# vibranium"));
    }

    #[test]
    fn a_pyproject_requires_it_only_in_its_dependency_tables_and_not_as_its_own_name() {
        let pep621 = "[project]\nname = \"shop\"\ndependencies = [\n  \"httpx\",\n  \"vibranium>=0.1\",\n]\n";
        let groups = "[dependency-groups]\ntest = ['pytest', 'vibranium']\n";
        let poetry = "[tool.poetry.group.dev.dependencies]\nvibranium = \"^0.1\"\n";
        let optional = "[project.optional-dependencies]  # extras\ntest = [\"vibranium\"]\n";
        let main_poetry = "[tool.poetry.dependencies]\npython = \"^3.12\"\nVibranium = { version = \"^0.1\" }\n";
        for yes in [pep621, groups, poetry, optional, main_poetry] {
            assert!(pyproject_requires(yes), "{yes}");
        }
        let own = "[project]\nname = \"vibranium\"\ndependencies = [\"pytest-vibranium\"] # vibranium\n";
        let elsewhere = "[tool.other]\nvibranium = \"x\"\n";
        let mypy = "[tool.mypy]\nplugins = [\"vibranium.mypy\", \"vibranium\"]\n";
        let hatch = "[tool.hatch.envs.test.dependencies]\nvibranium = \"*\"\n";
        let hatch_list = "[tool.hatch.envs.test]\ndependencies = [\"vibranium\"]\n";
        let keywords = "[project]\nkeywords = [\"vibranium\"]\ndependencies = [\"httpx\"]\n";
        for no in [own, elsewhere, mypy, hatch, hatch_list, keywords] {
            assert!(!pyproject_requires(no), "{no}");
        }
    }
}
