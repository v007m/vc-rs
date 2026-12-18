//! Keeping a program's folder inside the project (D1149): links are resolved before the check.

use std::path::{Path, PathBuf};

use vc_interfaces::{CommandError, CommandSpec};

/// `Ok` when `spec` names no confining folder or no `cwd`, or when its `cwd`, links resolved, lies
/// inside that folder.
///
/// # Errors
///
/// [`CommandError::Escaped`] when the folder leads outside, and [`CommandError::Failed`] when
/// either folder cannot be opened.
pub fn inside(spec: &CommandSpec) -> Result<Option<PathBuf>, CommandError> {
    let (Some(root), Some(cwd)) = (&spec.confined, &spec.cwd) else { return Ok(None) };
    let (root, resolved) = (resolved(spec, root)?, resolved(spec, cwd)?);
    if resolved.starts_with(&root) { Ok(Some(resolved)) } else { Err(CommandError::Escaped { dir: cwd.clone() }) }
}

fn resolved(spec: &CommandSpec, folder: &Path) -> Result<PathBuf, CommandError> {
    std::fs::canonicalize(folder).map_err(|error| CommandError::Failed {
        program: spec.program.clone(),
        reason: format!("cannot open the folder `{}`: {error}", folder.display()),
    })
}

#[cfg(test)]
mod tests {
    use vc_interfaces::{CommandError, CommandSpec};

    use super::inside;

    fn spec(root: &std::path::Path, dir: &std::path::Path) -> CommandSpec {
        CommandSpec::new("sh", ["-c", "true"]).in_dir(dir).confined(root)
    }

    #[test]
    fn a_folder_inside_the_root_passes_and_one_outside_is_escaped() {
        let root = tempfile::tempdir().unwrap();
        let sub = root.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        assert_eq!(inside(&spec(root.path(), &sub)), Ok(Some(sub.canonicalize().unwrap())));
        assert_eq!(inside(&spec(root.path(), root.path())), Ok(Some(root.path().canonicalize().unwrap())));
        let above = sub.join("../..");
        assert_eq!(inside(&spec(root.path(), &above)), Err(CommandError::Escaped { dir: above.clone() }));
        assert_eq!(inside(&CommandSpec::new("sh", ["-c"]).in_dir(&above)), Ok(None), "not confined");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_outside_is_escaped() {
        let (root, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let link = root.path().join("out");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        assert_eq!(inside(&spec(root.path(), &link)), Err(CommandError::Escaped { dir: link.clone() }));
    }

    #[test]
    fn a_missing_folder_fails_and_names_it() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("nope");
        let Err(CommandError::Failed { reason, .. }) = inside(&spec(root.path(), &missing)) else {
            panic!("a missing folder fails");
        };
        assert!(reason.contains("nope"), "{reason}");
    }
}
