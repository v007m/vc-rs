//! Definition files written with `.yml`, which discovery does not read (D956): what a
//! composition root reports as V4003 warnings.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{Pos, SourceFile, SourceFiles, SourcePath, SourceSpan, yml_renamed};

/// Warns, as V4003 at the start of the path, of each of `assets` that is a misnamed definition
/// file. The file goes into `files` with no text, so the warning has a file to point at.
pub fn add_warnings(assets: &[SourcePath], diagnostics: &mut Diagnostics, files: &mut SourceFiles) {
    for path in assets {
        let Some(right) = yml_renamed(path.as_str()) else { continue };
        let right = right.rsplit('/').next().unwrap_or_default();
        let file = SourceFile { path: path.clone(), text: String::new(), hash: crate::content_hash(&[]) };
        let Ok(id) = files.push(file) else { break };
        let start = Pos::new(1, 1, 0);
        let message = "not read: definition files end in `.yaml` or `.json`";
        diagnostics.push(
            Diagnostic::new(Code::V4003, SourceSpan::new(id, start, start), message)
                .help(format!("rename it to `{right}`")),
        );
    }
}

#[cfg(test)]
mod tests {
    use vc_diagnostics::{Code, Diagnostics};
    use vc_model::{SourceFiles, SourcePath};

    use super::add_warnings;

    #[test]
    fn a_test_yml_file_is_a_v4003_warning() {
        let assets: Vec<SourcePath> = ["services/sample/j.test.yml", "services/sample/i.tests.yaml"]
            .iter()
            .map(|path| SourcePath::new(path).unwrap())
            .collect();
        let (mut diagnostics, mut files) = (Diagnostics::new(), SourceFiles::default());
        add_warnings(&assets, &mut diagnostics, &mut files);
        let found: Vec<_> = diagnostics.iter().collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, Code::V4003);
        assert!(found[0].message.starts_with("not read: definition files end in `.yaml` or `.json`"));
        assert_eq!(found[0].help, ["rename it to `j.test.yaml`"]);
        assert_eq!(
            files.get(found[0].primary.span.file).map(|file| file.path.as_str()),
            Some("services/sample/j.test.yml")
        );
    }
}
