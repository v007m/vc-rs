//! How every command prints the notices the engine hands back: one line each on stderr.

/// `warning: <notice>`, or `warning[V5118]: <rest>` for a notice that holds its code.
pub fn warning(notice: &str) -> String {
    vc_engine::coded_line("warning", notice)
}

/// Prints each of `notices` as a [`warning`].
pub fn print<'a>(notices: impl IntoIterator<Item = &'a String>) {
    for notice in notices {
        eprintln!("{}", warning(notice));
    }
}

#[cfg(test)]
mod tests {
    use super::warning;

    #[test]
    fn notices_print_warning_with_code_in_brackets() {
        assert_eq!(warning("V5118: plugin `report` failed: x"), "warning[V5118]: plugin `report` failed: x");
        assert_eq!(warning("V4020: `VC_PROFILE` is set"), "warning[V4020]: `VC_PROFILE` is set");
        assert_eq!(warning("history: locked"), "warning: history: locked");
        assert_eq!(warning("V51x8: odd"), "warning: V51x8: odd");
    }

    #[test]
    fn a_notice_without_a_code_keeps_its_words() {
        let old = "--set `defaults.concurrency` is now `limits.concurrency`; read as that";
        assert_eq!(warning(old), format!("warning: {old}"));
    }
}
