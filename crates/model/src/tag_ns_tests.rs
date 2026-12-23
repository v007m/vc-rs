use super::{TAG_NAMESPACES, TagIds, in_namespace, namespace_of, tag_link, tag_title};

#[test]
fn a_known_first_word_names_the_namespace_and_the_rest_is_the_id() {
    let (namespace, id) = namespace_of("owasp-llm01").unwrap();
    assert_eq!((namespace.word, id), ("owasp", "llm01"));
    let (namespace, id) = namespace_of("nist600-data-privacy").unwrap();
    assert_eq!((namespace.word, id), ("nist600", "data-privacy"));
    assert!(namespace_of("acme-pii-email").is_none(), "a user namespace is not known");
    assert!(namespace_of("owasp").is_none(), "no id");
    assert!(namespace_of("owasp-").is_none());
}

#[test]
fn listed_ids_carry_titles_and_unknown_ids_none() {
    assert_eq!(tag_title("owasp-llm01"), Some("Prompt Injection"));
    assert_eq!(tag_title("owasp-llm07"), Some("System Prompt Leakage"));
    assert_eq!(tag_title("owasp-asi01"), Some("Agent Goal Hijack"));
    assert_eq!(tag_title("nist600-cbrn"), Some("CBRN Information or Capabilities"));
    assert_eq!(tag_title("ailuminate-vcr"), Some("Violent Crimes"));
    assert_eq!(tag_title("owasp-llm1"), None);
    assert_eq!(tag_title("owasp-llm11"), None);
    assert_eq!(tag_title("atlas-aml-t0051"), None, "ATLAS ships no titles");
}

#[test]
fn each_listed_namespace_has_its_published_count_of_ids() {
    let count = |word: &str| {
        let found = TAG_NAMESPACES.iter().find(|namespace| namespace.word == word).unwrap();
        let TagIds::Listed(ids) = found.ids else { return 0 };
        ids.len()
    };
    assert_eq!([count("owasp"), count("nist600"), count("ailuminate")], [20, 12, 12]);
}

#[test]
fn atlas_ids_fit_the_technique_and_tactic_patterns_and_link_to_their_page() {
    let (atlas, _) = namespace_of("atlas-aml-t0051").unwrap();
    for id in ["aml-t0051", "aml-t0051-000", "aml-ta0001"] {
        assert!(atlas.knows(id), "{id}");
    }
    for id in ["t0051", "aml-t051", "aml-t0051-00", "aml-ta001", "aml-tx0051", "aml-t0051-000-1"] {
        assert!(!atlas.knows(id), "{id}");
    }
    assert_eq!(atlas.link("aml-t0051-000").unwrap(), "https://atlas.mitre.org/techniques/AML.T0051.000");
    assert_eq!(atlas.link("aml-ta0001").unwrap(), "https://atlas.mitre.org/tactics/AML.TA0001");
    assert_eq!(atlas.link("aml-t51"), None);
}

#[test]
fn a_namespace_matches_by_whole_leading_words() {
    assert!(in_namespace("owasp-llm01", "owasp"));
    assert!(in_namespace("owasp-asi01", "owasp"));
    assert!(in_namespace("owasp-llm01", "owasp-llm01"));
    assert!(in_namespace("acme-pii-email", "acme-pii"));
    assert!(!in_namespace("owasp-llm01", "owasp-llm0"));
    assert!(!in_namespace("owaspx-llm01", "owasp"));
    assert!(!in_namespace("smoke", "owasp"));
}

#[test]
fn every_namespace_word_is_one_lower_case_word_and_listed_ids_are_kebab_case() {
    let kebab = |text: &str| {
        text.split('-')
            .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
    };
    for namespace in TAG_NAMESPACES {
        assert!(kebab(namespace.word) && !namespace.word.contains('-'), "{}", namespace.word);
        if let TagIds::Listed(ids) = namespace.ids {
            assert!(ids.iter().all(|(id, title)| kebab(id) && !title.is_empty()), "{}", namespace.word);
        }
    }
}

#[test]
fn a_known_tag_links_to_its_taxonomy_and_an_unknown_one_to_nothing() {
    assert_eq!(tag_link("owasp-llm01").as_deref(), Some("https://genai.owasp.org/"));
    assert_eq!(tag_link("atlas-aml-t0051-000").as_deref(), Some("https://atlas.mitre.org/techniques/AML.T0051.000"));
    assert_eq!(tag_link("owasp-llm11"), None, "an id the namespace does not list");
    assert_eq!(tag_link("atlas-aml-x1"), None, "an id that does not fit");
    assert_eq!(tag_link("acme-pii-email"), None, "a user namespace");
    assert_eq!(tag_link("smoke"), None);
}
