//! `vc sdk generate [--lang ts|py|go] [--out <path>] [--watch] [fileId...]` (D1077, D1078, D1900): typed
//! helpers for the SDKs, written from the api files. A file whose text is already what it would
//! be is left alone, so a watch is not woken by its own writes.

use std::path::{Path, PathBuf};

use clap::Args;
use clap::builder::{PossibleValue, PossibleValuesParser};
use vc_engine::{Engine, SdkGenerateRequest, SdkLang, SourcePath};

use crate::go_detect::lists_go_module;
use crate::{Outcome, outcome, project};

/// One SDK `vc sdk generate` writes for: a registry entry.
struct Sdk {
    /// Its `--lang` value.
    name: &'static str,
    /// What `--lang <name>` writes, for the help.
    about: &'static str,
    lang: SdkLang,
    /// Whether the root's manifest names it.
    detect: fn(&Path) -> bool,
}

/// Every SDK `vc sdk generate` writes for.
const SDKS: [Sdk; 3] = [
    Sdk {
        name: "ts",
        about: "`vc.gen.ts`, for `@v007m/vibranium-sdk`.",
        lang: SdkLang::Ts,
        detect: |root| root.join("package.json").is_file(),
    },
    Sdk {
        name: "py",
        about: "The `vc_gen` package, for `vibranium`.",
        lang: SdkLang::Py,
        detect: |root| root.join("pyproject.toml").is_file(),
    },
    Sdk {
        name: "go",
        about: "The `vcgen` packages, for `github.com/v007m/vc-rs/sdks/go`.",
        lang: SdkLang::Go,
        detect: lists_go_module,
    },
];

/// The `--lang` values, one per SDK.
fn lang_names() -> PossibleValuesParser {
    PossibleValuesParser::new(SDKS.map(|sdk| PossibleValue::new(sdk.name).help(sdk.about)))
}

/// `vc sdk generate`.
#[derive(Args)]
pub struct GenerateArgs {
    /// The SDK: `ts` when the root has a `package.json`, `py` when it has a `pyproject.toml`, `go`
    /// when its `go.mod` requires the Go SDK, or with no manifest of its own the `go.mod` above it.
    #[arg(long, value_parser = lang_names())]
    lang: Option<String>,
    /// The folder to write into; the project root when left out.
    #[arg(long, value_name = "PATH")]
    out: Option<PathBuf>,
    /// Writes again each time an api file, the config or a hook file is saved, until Ctrl-C.
    #[arg(long)]
    watch: bool,
    /// The api files to write for, by file ID; every one when none is given.
    #[arg(value_name = "FILE_ID")]
    files: Vec<String>,
}

/// `vc sdk generate`: exit 0 once written, 2 when the SDK cannot be told, an ID names no api
/// file, or an api file has errors (nothing is written then).
pub fn run(args: &GenerateArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let root = located.engine.root().to_path_buf();
    let Some(lang) = args.lang.as_deref().map_or_else(|| detected(&root), named) else {
        return Ok(Outcome::Helped(
            "cannot tell which SDK to write for".to_owned(),
            Some("give `--lang ts`, `--lang py` or `--lang go`".to_owned()),
        ));
    };
    let out = args.out.as_ref().map_or_else(|| root.clone(), |out| vc_engine::under(&located.base, out));
    let request = SdkGenerateRequest { lang, files: args.files.clone() };
    if !args.watch {
        return Ok(write(&located.engine, &request, &out));
    }
    watch(&located.engine, &request, &out)
}

/// Writes, then again after each save that can change what is written, printing what a write
/// refused, until the watcher stops. The watch starts before the first write, as `vc watch`'s
/// does before its first run: the OS reports no save made before it (inotify on Linux), so a
/// save made as soon as the first write lands would be lost.
fn watch(engine: &Engine, request: &SdkGenerateRequest, out: &Path) -> anyhow::Result<Outcome> {
    let batches = match engine.watch() {
        Ok(batches) => batches,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    let written = write(engine, request, out);
    if !matches!(written, Outcome::Done) {
        return Ok(written);
    }
    eprintln!("watching for saves; press Ctrl-C to stop");
    for batch in batches {
        if batch.iter().any(feeds_generate) {
            // The watch goes on: what a write refused is printed and its exit code is not used.
            _ = outcome::finish(Ok(write(engine, request, out)));
        }
    }
    anyhow::bail!("the file watcher stopped, so no save can be seen; start `vc sdk generate --watch` again")
}

/// Whether a save of `path` can change what is written: an api file, the config or a hook.
fn feeds_generate(path: &SourcePath) -> bool {
    let path = path.as_str();
    path.starts_with("hooks/")
        || path.starts_with("vibranium.config.")
        || [".api.yaml", ".api.yml", ".api.json"].iter().any(|suffix| path.ends_with(suffix))
}

/// Writes the files for `request` into `out`, each only when its text changed.
fn write(engine: &Engine, request: &SdkGenerateRequest, out: &Path) -> Outcome {
    let generated = match engine.sdk_generate(request) {
        Ok(generated) => generated,
        Err(error) => return Outcome::Engine(error),
    };
    let mut wrote = 0_usize;
    for (relative, text) in &generated.files {
        let path = vc_engine::under(out, relative);
        if std::fs::read_to_string(&path).is_ok_and(|old| old == *text) {
            continue;
        }
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, text));
        if let Err(error) = made {
            return Outcome::Refused(format!("{}: {error}", path.display()));
        }
        wrote += 1;
    }
    eprintln!("wrote {wrote} of {} generated files to {}", generated.files.len(), out.display());
    Outcome::Done
}

/// The SDK `--lang <name>` names.
fn named(name: &str) -> Option<SdkLang> {
    SDKS.iter().find(|sdk| sdk.name == name).map(|sdk| sdk.lang)
}

/// The SDK the root's manifest names: `package.json`, `pyproject.toml` or a `go.mod` requiring
/// the Go SDK (the one above the root only for a root with no manifest of its own), but only one.
fn detected(root: &Path) -> Option<SdkLang> {
    let mut found = SDKS.iter().filter(|sdk| (sdk.detect)(root));
    match (found.next(), found.next()) {
        (Some(sdk), None) => Some(sdk.lang),
        _ => None,
    }
}
