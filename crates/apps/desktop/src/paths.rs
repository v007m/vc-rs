//! Project folders in one form (D1820), so a folder the engine resolved and one a link names
//! compare equal when they are the same text. [`plain`] takes Windows' verbatim drive prefix off
//! a resolved folder (`\\?\C:\work` → `C:\work`) where the short form means the same; [`lexical`]
//! writes a link's path the same way without looking at the disk. A path that reaches the same
//! folder through a link (macOS `/tmp` is `/private/tmp`) is still another text, so a link
//! naming it asks first.

use std::path::{Component, Path, PathBuf, Prefix};

/// The longest path Windows takes without the verbatim prefix.
const MAX_PATH: usize = 260;

/// `path` without a verbatim drive prefix, when the short form names the same folder: short
/// enough, and no part that Windows reads otherwise without it. Elsewhere `path` itself.
pub fn plain(path: &Path) -> PathBuf {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else { return path.to_path_buf() };
    let Prefix::VerbatimDisk(drive) = prefix.kind() else { return path.to_path_buf() };
    let rest = parts.as_path();
    let ordinary = rest.components().all(|part| match part {
        Component::RootDir => true,
        Component::Normal(name) => name.to_str().is_some_and(ordinary),
        Component::Prefix(_) | Component::CurDir | Component::ParentDir => false,
    });
    if !ordinary || path.as_os_str().len() >= MAX_PATH {
        return path.to_path_buf();
    }
    let mut short = PathBuf::from(format!("{}:", char::from(drive)));
    short.extend(rest.components());
    short
}

/// `path` as [`plain`] writes a resolved folder, by its text alone: its parts joined again with
/// the platform's separator, and a drive letter in capitals.
pub fn lexical(path: &Path) -> PathBuf {
    path.components()
        .map(|part| match part {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(drive) => PathBuf::from(format!("{}:", char::from(drive.to_ascii_uppercase()))),
                _ => PathBuf::from(part.as_os_str()),
            },
            _ => PathBuf::from(part.as_os_str()),
        })
        .collect()
}

/// Whether Windows reads the file name `name` as written: not a device name such as `NUL` or
/// `COM1`, and not ending in a dot or a space, which it would drop.
fn ordinary(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let numbered = stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.ends_with(|c: char| c.is_ascii_digit());
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered;
    !device && !name.ends_with(['.', ' '])
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{lexical, ordinary, plain};

    #[test]
    fn a_device_name_or_a_trailing_dot_or_space_is_not_ordinary() {
        for name in ["NUL", "nul.txt", "COM1", "lpt9.log", "CON ", "shop.", "shop "] {
            assert!(!ordinary(name), "{name}");
        }
        for name in ["shop", "COM10", "console", "nullable.yaml", "LPTX"] {
            assert!(ordinary(name), "{name}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn elsewhere_a_folder_is_kept_as_it_is_and_a_link_s_loses_its_dots_and_trailing_slash() {
        assert_eq!(plain(Path::new("/private/tmp/shop")), PathBuf::from("/private/tmp/shop"));
        assert_eq!(lexical(Path::new("/work/./shop/")), PathBuf::from("/work/shop"));
        assert_eq!(lexical(Path::new("/work//shop")), PathBuf::from("/work/shop"));
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_verbatim_drive_prefix_comes_off_where_it_can() {
        assert_eq!(plain(Path::new(r"\\?\C:\work\shop")), PathBuf::from(r"C:\work\shop"));
        assert_eq!(plain(Path::new(r"\\?\C:\work\NUL")), PathBuf::from(r"\\?\C:\work\NUL"));
        assert_eq!(plain(Path::new(r"\\?\UNC\host\share")), PathBuf::from(r"\\?\UNC\host\share"));
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(plain(Path::new(&long)), PathBuf::from(&long));
        assert_eq!(lexical(Path::new("c:/work/./shop/")), PathBuf::from(r"C:\work\shop"));
        assert_eq!(lexical(&plain(Path::new(r"\\?\C:\work\shop"))), plain(Path::new(r"\\?\C:\work\shop")));
    }
}
