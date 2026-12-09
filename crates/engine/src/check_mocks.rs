//! `vc check`'s findings on the recordings `vc mock --record` saves (D1000): each
//! `mocks/<fileId>.yaml` must name an api file of the project, and each `responses[].api` in it
//! an api of that file, or `vc mock` never answers with it (V2324). A recording that is not
//! YAML keeps its syntax errors. A recording file joins the checked files only with a finding.

use vc_diagnostics::{Code, Diagnostic};
use vc_interfaces::content_hash;
use vc_model::{Program, SourceFile, SourceFileId, SourceFiles};
use vc_parser::{Node, Syntax};

use crate::Engine;
use crate::project::Compiled;

impl Engine {
    /// The findings on every recording under `mocks/` that `compiled`'s discovery found, each
    /// file they are on added to its files.
    pub(crate) fn mock_findings(&self, program: &Program, compiled: &mut Compiled) -> Vec<Diagnostic> {
        let mut findings = Vec::new();
        for path in compiled.assets.iter().filter(|path| recorded_file(path.as_str()).is_some()) {
            let Ok(bytes) = self.sources.read_bytes(path) else { continue };
            let Ok(text) = String::from_utf8(bytes) else { continue };
            let file = SourceFile { path: path.clone(), hash: content_hash(text.as_bytes()), text };
            findings.extend(on_file(program, file, &mut compiled.files));
        }
        findings
    }
}

/// The file ID a recording at `path` is for: `mocks/<fileId>.yaml`, with no deeper folder.
fn recorded_file(path: &str) -> Option<&str> {
    let file = path.strip_prefix("mocks/")?.strip_suffix(".yaml")?;
    (!file.is_empty() && !file.contains('/')).then_some(file)
}

/// The findings on one recording; the file is added to `files` when there are any.
fn on_file(program: &Program, file: SourceFile, files: &mut SourceFiles) -> Vec<Diagnostic> {
    let id = u32::try_from(files.len()).map_or_else(|_| SourceFileId::new(0), SourceFileId::new);
    let (root, syntax) = vc_parser::parse(id, Syntax::Yaml, &file.text);
    let mut findings: Vec<Diagnostic> = syntax.into_iter().collect();
    let owner = recorded_file(file.path.as_str()).unwrap_or_default().to_owned();
    if let Some(root) = root {
        findings.extend(unknown_names(program, &owner, &root));
    }
    if findings.is_empty() || files.push(file).is_err() {
        return Vec::new();
    }
    findings
}

fn unknown_names(program: &Program, owner: &str, root: &Node) -> Vec<Diagnostic> {
    let word = |sym| program.str(sym).unwrap_or_default();
    if !program.api_groups.keys().any(|group| word(group.sym()) == owner) {
        let reason = format!("no api file is called `{owner}`, so `vc mock` never reads this recording");
        let help = "a recording is `mocks/<fileId>.yaml` for an api file; rename it or record it again";
        return vec![finding(root, reason, help)];
    }
    let apis: Vec<&str> = program.apis.values().map(|api| word(api.id.sym())).collect();
    let known = |name: &str| apis.iter().any(|id| *id == format!("{owner}#{name}") || *id == name);
    let named = root.get("responses").map(Node::items).unwrap_or_default().iter().filter_map(|item| item.get("api"));
    let unknown = named.filter(|api| api.as_str().is_some_and(|name| !known(name)));
    let found = unknown.map(|api| {
        let name = api.as_str().unwrap_or_default();
        let reason = format!("`{owner}` has no api `{name}`, so `vc mock` never answers with this response");
        finding(api, reason, "name an api of the file, such as its local ID, or record it again")
    });
    found.collect()
}

fn finding(node: &Node, reason: String, help: &str) -> Diagnostic {
    Diagnostic::new(Code::V2324, node.span, reason).label("not in the project").help(help.to_owned())
}

#[cfg(test)]
#[path = "check_mocks_tests.rs"]
mod tests;
