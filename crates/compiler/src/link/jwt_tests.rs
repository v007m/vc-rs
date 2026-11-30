use vc_parser::{Entry, Node};

use super::{literal_keys, short_secrets};

fn parsed(yaml: &str) -> Node {
    vc_parser::parse(vc_model::SourceFileId::new(0), vc_parser::Syntax::Yaml, yaml).0.unwrap()
}

fn lines<'e>(entries: impl IntoIterator<Item = &'e Entry>) -> Vec<u32> {
    entries.into_iter().map(|entry| entry.key_span.start.line).collect()
}

#[test]
fn a_key_written_as_text_counts_in_any_auth_and_in_a_client_assertion() {
    let root = parsed(concat!(
        "auth:\n",
        "  - {type: jwt, alg: HS256, key: short}\n",
        "  - {type: jwt, alg: RS256, key: '${secret.KEY}'}\n",
        "  - {type: jwtt, key: typo}\n",
        "  - {type: jwt, key: ''}\n",
        "  - {type: oauth2ClientCredentials, clientAssertion: {alg: ES256, key: pem}}\n",
    ));
    assert_eq!(lines(literal_keys(&root)), [2, 4, 6], "a template and an empty key are left out");
}

#[test]
fn an_hs_key_shorter_than_its_hash_is_measured_in_bytes() {
    let root = parsed(concat!(
        "auth:\n",
        "  - {type: jwt, alg: HS256, key: 'é-short'}\n",
        "  - {type: jwt, alg: HS256, key: '0123456789abcdef0123456789abcdef'}\n",
        "  - {type: jwt, alg: HS512, key: '0123456789abcdef0123456789abcdef'}\n",
        "  - {type: jwt, alg: HS256, key: '{\"kty\":\"oct\",\"k\":\"c2hvcnQ\"}'}\n",
        "  - {type: jwt, alg: RS256, key: short}\n",
        "  - {type: jwt, alg: HS256, key: '${secret.KEY}'}\n",
        "  - {type: x, clientAssertion: {alg: HS384, key: '$${a}'}}\n",
        "  - {type: jwt, alg: HS256, key: '{brace}'}\n",
    ));
    let found: Vec<_> = short_secrets(&root)
        .into_iter()
        .map(|short| (short.entry.key_span.start.line, short.alg, short.length, short.least))
        .collect();
    assert_eq!(found, [(2, "HS256", 8, 32), (4, "HS512", 32, 64), (8, "HS384", 4, 48), (9, "HS256", 7, 32)]);
}
