//! Which SDKs `vc build` hands off to (D335, D1080): Node when `package.json` lists
//! `@v007m/vibranium-sdk` in `dependencies` or `devDependencies`, Python when `pyproject.toml` or
//! a root `requirements*.txt` has a requirement named exactly `vibranium`, Go when `go.mod`
//! requires `github.com/v007m/vc-rs/sdks/go`; and how each starts.
//! Names are matched exactly, so `pytest-vibranium` and `vibranium-cli` do not count.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The Node SDK's package name.
pub const NODE_SDK: &str = "@v007m/vibranium-sdk";

/// The Python SDK's distribution name.
const PYTHON_SDK: &str = "vibranium";

/// The Go SDK's module path.
const GO_SDK: &str = "github.com/v007m/vc-rs/sdks/go";

/// The Go SDK's build entry, which `go run` starts at the version the project requires (D1901).
pub const GO_BUILD: &str = "github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build";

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

/// Whether the folder's own `go.mod` requires the Go SDK.
fn lists_go(root: &Path) -> bool {
    std::fs::read_to_string(root.join("go.mod")).is_ok_and(|text| go_mod_requires(&text))
}

/// The nearest folder at or above the root with a `go.mod`: the module the root is in.
fn go_module(root: &Path) -> Option<&Path> {
    root.ancestors().find(|folder| folder.join("go.mod").is_file())
}

/// Whether the nearest `go.mod` at or above the root, the module the root is in, requires the Go
/// SDK: how both `vc build` and `vc sdk generate` find Go (D1900, D1901).
pub fn lists_go_module(root: &Path) -> bool {
    go_module(root).is_some_and(lists_go)
}

/// Whether the module the root is in is vendored (`vendor/modules.txt`, so `go` builds from
/// `vendor/` alone) without the build entry as a `tool`, which `go mod vendor` would then have
/// vendored, so `go run` of it cannot work; `GOFLAGS` with a `-mod=` of its own leaves it to the
/// user (D1909).
pub fn go_vendored_without_build(root: &Path) -> bool {
    let Some(module) = go_module(root) else { return false };
    let own_mode = std::env::var("GOFLAGS").is_ok_and(|flags| flags.contains("-mod="));
    let tool = std::fs::read_to_string(module.join("go.mod")).is_ok_and(|text| go_mod_lists(&text, "tool", GO_BUILD));
    module.join("vendor").join("modules.txt").is_file() && !tool && !own_mode
}

/// Folders the Go entry's package listing never reaches (`./...` skips dot and `_` folders,
/// `testdata` and `vendor`) and `node_modules`.
const GO_SKIPPED: [&str; 3] = ["testdata", "vendor", "node_modules"];

/// Whether a `_test.go` file under the root names a `TestVibranium` function, so the Go build has
/// something to build. It is a text search, which the entry's parse settles; it decides only
/// whether a vendored module without the entry as a tool is refused or left alone (D1909).
pub fn has_go_entries(root: &Path) -> bool {
    let Ok(read) = std::fs::read_dir(root) else { return false };
    read.flatten().any(|entry| {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                !name.starts_with(['.', '_']) && !GO_SKIPPED.contains(&name.as_str()) && has_go_entries(&path)
            }
            Ok(kind) if kind.is_file() && name.ends_with("_test.go") => {
                std::fs::read_to_string(&path).is_ok_and(|text| text.contains("func TestVibranium"))
            }
            _ => false,
        }
    })
}

/// Whether a `go.mod` requires the Go SDK.
fn go_mod_requires(text: &str) -> bool {
    go_mod_lists(text, "require", GO_SDK)
}

/// Whether a `go.mod` lists `path` under `directive`: a `<directive> <path>` line, or a line of a
/// `<directive> ( ... )` block, whose first word is exactly `path`.
fn go_mod_lists(text: &str, directive: &str, path: &str) -> bool {
    let mut block = false;
    text.lines().any(|line| {
        let line = line.split("//").next().unwrap_or_default().trim();
        let mut words = line.split_whitespace();
        match (block, words.next()) {
            (true, Some(")")) => block = false,
            (true, first) => return first == Some(path),
            (false, Some(word)) if word == directive => match words.next() {
                Some("(") => block = true,
                found => return found == Some(path),
            },
            _ => {}
        }
        false
    })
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

/// Whether `pyproject.toml` requires the SDK: a string in one of the [`REQUIREMENT_ARRAYS`], or a
/// `vibranium` key in a Poetry dependencies table, inline tables included. Other tables
/// (`[tool.mypy]`, hatch envs) never count.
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
            if poetry_names_sdk(&table, &key, trimmed) {
                return true;
            }
        }
        let strings = array_strings(trimmed, &mut depth);
        if lists_requirements(&joined(&table, &key)) && strings.iter().any(|text| names_sdk(text)) {
            return true;
        }
    }
    false
}

/// Whether `line`, assigning `key` in `table`, names the SDK in a Poetry dependencies table:
/// `vibranium = "^1"` under `[tool.poetry.dependencies]`, or `dependencies = { vibranium = "^1" }`
/// under `[tool.poetry]`.
fn poetry_names_sdk(table: &str, key: &str, line: &str) -> bool {
    let is_sdk = |name: &str| normalized(name) == PYTHON_SDK;
    (poetry_table(table) && is_sdk(key)) || (poetry_table(&joined(table, key)) && inline_keys(line).any(is_sdk))
}

/// The dotted path of `key` in `table`.
fn joined(table: &str, key: &str) -> String {
    if table.is_empty() { key.to_owned() } else { format!("{table}.{key}") }
}

/// The keys of the inline table `line` assigns, unquoted: `a` and `b` in `x = { a = 1, b = 2 }`.
fn inline_keys(line: &str) -> impl Iterator<Item = &str> {
    let value = line.split_once('=').map_or("", |(_, value)| value.trim());
    let inner = value.strip_prefix('{').unwrap_or_default();
    inner.split(',').filter_map(|part| part.split_once('=')).map(|(key, _)| key.trim().trim_matches(['"', '\'']))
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

/// The arrays that list requirements, by dotted path; `.*` takes every key below, or an inline
/// table in its place: PEP 621 dependencies and extras, PEP 735 groups, uv's and PDM's dev
/// dependencies.
const REQUIREMENT_ARRAYS: &[&str] = &[
    "project.dependencies",
    "project.optional-dependencies.*",
    "dependency-groups.*",
    "tool.uv.dev-dependencies",
    "tool.pdm.dev-dependencies.*",
];

/// Whether the array at dotted `path` lists requirements.
fn lists_requirements(path: &str) -> bool {
    let below = |table: &str| path == table || path.strip_prefix(table).is_some_and(|rest| rest.starts_with('.'));
    REQUIREMENT_ARRAYS.iter().any(|array| array.strip_suffix(".*").map_or(path == *array, below))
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
    use super::{go_mod_lists, go_mod_requires, lists_go_module, names_sdk, pyproject_requires, requirement_line};

    #[test]
    fn a_go_mod_lists_a_tool_in_a_tool_line_or_block() {
        let entry = "github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build";
        assert!(go_mod_lists(&format!("module shop\n\ntool {entry}\n"), "tool", entry));
        assert!(go_mod_lists(
            &format!("tool (\n\tgolang.org/x/tools/cmd/stringer\n\t{entry} // vc build\n)\n"),
            "tool",
            entry
        ));
        assert!(!go_mod_lists(&format!("require {entry} v0.5.0\n"), "tool", entry), "a require is not a tool");
        assert!(!go_mod_lists("tool github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build-old\n", "tool", entry));
    }

    #[test]
    fn the_nearest_go_mod_at_or_above_the_root_decides() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("api-tests");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(top.path().join("go.mod"), "module shop\n\nrequire github.com/v007m/vc-rs/sdks/go v0.5.0\n")
            .unwrap();
        assert!(lists_go_module(&root), "the module above the root");
        std::fs::write(root.join("go.mod"), "module shop/api\n").unwrap();
        assert!(!lists_go_module(&root), "the root's own module, which does not require it");
    }

    #[test]
    fn a_go_mod_requires_the_go_sdk_only_by_its_exact_module_path() {
        for yes in [
            "module shop\n\nrequire github.com/v007m/vc-rs/sdks/go v0.5.0\n",
            "module shop\n\nrequire (\n\tgolang.org/x/text v0.1.0\n\tgithub.com/v007m/vc-rs/sdks/go v0.5.0 // indirect\n)\n",
        ] {
            assert!(go_mod_requires(yes), "{yes}");
        }
        for no in [
            "module github.com/v007m/vc-rs/sdks/go\n",
            "module shop\n\nrequire github.com/v007m/vc-rs/sdks/gox v0.5.0\n",
            "module shop\n\nrequire (\n\tgolang.org/x/text v0.1.0\n)\n\nreplace github.com/v007m/vc-rs/sdks/go => ../go\n",
            "module shop\n\n// require github.com/v007m/vc-rs/sdks/go v0.5.0\n",
        ] {
            assert!(!go_mod_requires(no), "{no}");
        }
    }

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
        let uv = "[tool.uv]\ndev-dependencies = [\n  \"vibranium>=0.1\",\n]\n";
        let pdm = "[tool.pdm.dev-dependencies]\ntest = [\"pytest\", \"vibranium\"]\n";
        let inline_extras = "[project]\noptional-dependencies = { test = [\"pytest\", \"vibranium\"] }\n";
        let dotted_extras = "[project]\noptional-dependencies.test = [\"vibranium\"]\n";
        let inline_poetry = "[tool.poetry]\ndependencies = { python = \"^3.12\", vibranium = { version = \"^1\" } }\n";
        let inline_group = "[tool.poetry.group.dev]\ndependencies = { \"vibranium\" = \"^1\" }\n";
        for yes in [
            pep621,
            groups,
            poetry,
            optional,
            main_poetry,
            uv,
            pdm,
            inline_extras,
            dotted_extras,
            inline_poetry,
            inline_group,
        ] {
            assert!(pyproject_requires(yes), "{yes}");
        }
        let own = "[project]\nname = \"vibranium\"\ndependencies = [\"pytest-vibranium\"] # vibranium\n";
        let elsewhere = "[tool.other]\nvibranium = \"x\"\n";
        let mypy = "[tool.mypy]\nplugins = [\"vibranium.mypy\", \"vibranium\"]\n";
        let hatch = "[tool.hatch.envs.test.dependencies]\nvibranium = \"*\"\n";
        let hatch_list = "[tool.hatch.envs.test]\ndependencies = [\"vibranium\"]\n";
        let keywords = "[project]\nkeywords = [\"vibranium\"]\ndependencies = [\"httpx\"]\n";
        let uv_sources = "[tool.uv.sources]\nvibranium = { path = \"../sdk\" }\n";
        let pdm_scripts = "[tool.pdm.scripts]\ntest = [\"vibranium\"]\n";
        let poetry_scripts = "[tool.poetry]\nscripts = { vibranium = \"x:main\" }\n";
        for no in [own, elsewhere, mypy, hatch, hatch_list, keywords, uv_sources, pdm_scripts, poetry_scripts] {
            assert!(!pyproject_requires(no), "{no}");
        }
    }
}
