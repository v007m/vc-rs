//! `--by-tag <ns>` (D1452, D1490): the namespaces a run rolls its instances up by. A namespace
//! is a tag's leading words, in lower kebab-case: `owasp`, `acme-pii`.

use crate::EngineError;

/// Refuses a namespace that is not lower kebab-case words.
///
/// # Errors
///
/// [`EngineError::Setting`] naming the first such namespace.
pub fn check(namespaces: &[String]) -> Result<(), EngineError> {
    let Some(bad) = namespaces.iter().find(|namespace| !vc_compiler::is_tag(namespace)) else { return Ok(()) };
    Err(EngineError::Setting {
        origin: "--by-tag".to_owned(),
        reason: format!("`{bad}` is not a tag namespace"),
        help: Some("name a tag's leading words in lower kebab-case: `--by-tag owasp`, `--by-tag acme-pii`".to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::check;
    use crate::EngineError;

    #[test]
    fn a_namespace_is_lower_kebab_case_words() {
        assert!(check(&["owasp".to_owned(), "acme-pii".to_owned(), "nist600".to_owned()]).is_ok());
        for bad in ["OWASP", "owasp-", "owasp-*", "", "acme pii"] {
            let refused = check(&["owasp".to_owned(), bad.to_owned()]);
            let Err(EngineError::Setting { origin, reason, .. }) = refused else { panic!("{bad} refused") };
            assert_eq!((origin.as_str(), reason), ("--by-tag", format!("`{bad}` is not a tag namespace")));
        }
    }
}
