//! Whether a project uses the Go SDK, for `vc build` and `vc sdk generate` (D1900, D1901,
//! D1909, D1912): a `go.mod` at or above the root that requires `github.com/v007m/vc-rs/sdks/go`,
//! whether the module is vendored without the build entry as a tool, and whether any test file
//! names a `TestVibranium` function.

use std::path::Path;

use crate::build_detect;

/// The Go SDK's module path.
const GO_SDK: &str = "github.com/v007m/vc-rs/sdks/go";

/// The Go SDK's build entry, which `go run` starts at the version the project requires (D1901).
pub const GO_BUILD: &str = "github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build";

/// Whether the folder's own `go.mod` requires the Go SDK.
fn lists_go(root: &Path) -> bool {
    std::fs::read_to_string(root.join("go.mod")).is_ok_and(|text| go_mod_requires(&text))
}

/// The nearest folder at or above the root with a `go.mod`: the module the root is in.
fn go_module(root: &Path) -> Option<&Path> {
    root.ancestors().find(|folder| folder.join("go.mod").is_file())
}

/// The root's own manifests of another SDK's language. A root with one is a project of its own,
/// so a `go.mod` above it is not its SDK.
const OTHER_MANIFESTS: [&str; 2] = ["package.json", "pyproject.toml"];

/// Whether the project uses the Go SDK: how both `vc build` and `vc sdk generate` find Go (D1900,
/// D1901, D1912). The root's own `go.mod` decides when it has one; a `go.mod` above the root, the
/// module it is in, counts only when the root has no `package.json`, `pyproject.toml` or
/// `requirements*.txt` of its own, whose SDK then wins.
pub fn lists_go_module(root: &Path) -> bool {
    match go_module(root) {
        Some(module) if module == root => lists_go(root),
        Some(module) => !has_other_manifest(root) && lists_go(module),
        None => false,
    }
}

/// Whether the root has a manifest of another SDK's language: a `package.json`, a
/// `pyproject.toml` or a `requirements*.txt`.
fn has_other_manifest(root: &Path) -> bool {
    OTHER_MANIFESTS.iter().any(|name| root.join(name).is_file()) || !build_detect::requirement_files(root).is_empty()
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

#[cfg(test)]
mod tests {
    use super::{go_mod_lists, go_mod_requires, lists_go_module};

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
    fn a_go_mod_above_the_root_counts_only_when_the_root_has_no_manifest_of_its_own() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("api-tests");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(top.path().join("go.mod"), "module shop\n\nrequire github.com/v007m/vc-rs/sdks/go v0.5.0\n")
            .unwrap();
        for manifest in ["package.json", "pyproject.toml", "requirements-dev.txt"] {
            std::fs::write(root.join(manifest), "").unwrap();
            assert!(!lists_go_module(&root), "{manifest} makes the root a project of its own");
            std::fs::remove_file(root.join(manifest)).unwrap();
        }
        std::fs::write(root.join("requirements.md"), "").unwrap();
        assert!(lists_go_module(&root), "not a manifest");
        std::fs::write(root.join("package.json"), "").unwrap();
        std::fs::write(root.join("go.mod"), "module shop\n\nrequire github.com/v007m/vc-rs/sdks/go v0.5.0\n").unwrap();
        assert!(lists_go_module(&root), "the root's own go.mod decides");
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
}
