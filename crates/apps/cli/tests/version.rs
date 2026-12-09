use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;

fn vc() -> Command {
    cargo_bin_cmd!("vc")
}

#[test]
fn prints_its_version_alone_for_short_v() {
    let expected = format!("vc {}\n", env!("CARGO_PKG_VERSION"));
    vc().arg("-V").assert().success().stdout(expected);
}

/// `--version` and `vc version` add the build (D1020): commit, date and target, each `unknown`
/// when the build could not learn it.
#[test]
fn prints_the_build_for_long_version_and_the_version_command() {
    for args in [&["--version"][..], &["version"][..]] {
        let output = vc().args(args).assert().success().get_output().stdout.clone();
        let text = String::from_utf8(output).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{args:?}: {text}");
        assert_eq!(lines[0], format!("vc {}", env!("CARGO_PKG_VERSION")));
        assert!(lines[1].strip_prefix("commit: ").is_some_and(|commit| !commit.is_empty()), "{text}");
        assert!(lines[2].strip_prefix("date: ").is_some_and(|date| date == "unknown" || date.len() == 10), "{text}");
        assert!(lines[3].strip_prefix("target: ").is_some_and(|target| target.contains('-')), "{text}");
    }
}

#[test]
fn shows_usage_and_exits_2_without_arguments() {
    vc().assert().code(2).stderr(predicates::str::contains("Usage: vc"));
}
