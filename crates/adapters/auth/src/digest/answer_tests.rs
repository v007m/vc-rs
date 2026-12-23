//! The answer against the published examples: RFC 7616 section 3.9.1 (SHA-256 and MD5), section
//! 3.9.2 with erratum 4897 (SHA-512-256 and `userhash`), and RFC 2617 section 3.5; then the
//! session, `auth-int` and RFC 2069 forms against values worked by hand from the same formulas.

use vc_interfaces::{Challenge, Secret};

use super::{Algorithm, Answer, Hash, authorization};

const NONCE_7616: &str = "7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v";
const OPAQUE_7616: &str = "FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS";
const CNONCE_7616: &str = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";

fn challenge(realm: &str, nonce: &str, algorithm: &str, qop: Option<&str>) -> Challenge {
    let mut challenge = Challenge::new(realm, nonce, algorithm);
    challenge.qop = qop.map(str::to_owned);
    challenge
}

fn answer<'a>(password: &'a Secret, (username, uri, cnonce): (&'a str, &'a str, &'a str)) -> Answer<'a> {
    Answer { username, password, method: "GET", uri, body: b"", cnonce, count: 1 }
}

/// The `response` field of an `authorization` value.
fn response(value: &str) -> &str {
    let start = value.find("response=\"").map_or(0, |at| at + 10);
    &value[start..start + value[start..].find('"').unwrap_or(0)]
}

#[test]
fn rfc_7616_3_9_1_sha_256_and_md5() {
    let password = Secret::new("Circle of Life");
    let answer = answer(&password, ("Mufasa", "/dir/index.html", CNONCE_7616));
    let mut sha = challenge("http-auth@example.org", NONCE_7616, "SHA-256", Some("auth"));
    sha.opaque = Some(OPAQUE_7616.to_owned());
    let value = authorization(&sha, &answer).unwrap();
    assert_eq!(
        value,
        format!(
            "Digest username=\"Mufasa\", realm=\"http-auth@example.org\", uri=\"/dir/index.html\", algorithm=SHA-256, nonce=\"{NONCE_7616}\", nc=00000001, cnonce=\"{CNONCE_7616}\", qop=auth, response=\"753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1\", opaque=\"{OPAQUE_7616}\""
        )
    );
    let md5 = challenge("http-auth@example.org", NONCE_7616, "MD5", Some("auth"));
    assert_eq!(response(&authorization(&md5, &answer).unwrap()), "8ca523f5e9506fed4657c9700eebdbec");
}

#[test]
fn rfc_7616_3_9_2_sha_512_256_with_userhash_per_erratum_4897() {
    let password = Secret::new("Secret, or not?");
    let cnonce = "NTg6RKcb9boFIAS3KrFK9BGeh+iDa/sm6jUMp2wds69v";
    let answer = answer(&password, ("J\u{e4}s\u{f8}n Doe", "/doe.json", cnonce));
    let mut hashed =
        challenge("api@example.org", "5TsQWLVdgBdmrQ0XsxbDODV+57QdFR34I9HAbC/RVvkK", "SHA-512-256", Some("auth"));
    hashed.userhash = true;
    let value = authorization(&hashed, &answer).unwrap();
    assert!(
        value.starts_with(
            "Digest username=\"793263caabb707a56211940d90411ea4a575adeccb7e360aeb624ed06ece9b0b\", realm=\"api@example.org\""
        ),
        "{value}"
    );
    assert_eq!(response(&value), "3798d4131c277846293534c3edc11bd8a5e4cdcbff78b05db9d95eeb1cec68a5");
    assert!(value.ends_with(", userhash=true") && !value.contains("J\u{e4}s"), "{value}");
}

#[test]
fn rfc_2617_3_5_md5() {
    let password = Secret::new("Circle Of Life");
    let answer = answer(&password, ("Mufasa", "/dir/index.html", "0a4f113b"));
    let md5 = challenge("testrealm@host.com", "dcd98b7102dd2f0e8b11d0f600bfb0c093", "MD5", Some("auth"));
    assert_eq!(response(&authorization(&md5, &answer).unwrap()), "6629fae49393a05397450978507c4ef1");
}

#[test]
fn the_rfc_2069_form_sends_no_cnonce_nc_or_qop() {
    let password = Secret::new("Circle Of Life");
    let answer = answer(&password, ("Mufasa", "/dir/index.html", "0a4f113b"));
    let legacy = challenge("testrealm@host.com", "dcd98b7102dd2f0e8b11d0f600bfb0c093", "MD5", None);
    let value = authorization(&legacy, &answer).unwrap();
    assert_eq!(response(&value), "670fd8c2df070c60b045671b8b24ff02");
    assert!(!value.contains("cnonce") && !value.contains("nc=") && !value.contains("qop"), "{value}");
}

#[test]
fn a_session_key_auth_int_and_the_count_change_the_response() {
    let password = Secret::new("lovelace");
    let mut post = answer(&password, ("ada", "/digest/MD5-sess/auth-int?x=1", "c0ffee"));
    post.method = "POST";
    post.body = b"{\"a\":1}";
    let sess = challenge("vc-mock", "n0nce", "MD5-sess", Some("auth-int"));
    assert_eq!(response(&authorization(&sess, &post).unwrap()), "3dd07492c3b62982f4e4ae5f9151aa0e");
    post.count = 2;
    let second = authorization(&sess, &post).unwrap();
    assert!(second.contains("nc=00000002"), "{second}");
    assert_ne!(response(&second), "3dd07492c3b62982f4e4ae5f9151aa0e");
    let sha = challenge("vc-mock", "n0nce", "SHA-256-sess", Some("auth"));
    post.count = 1;
    assert_eq!(
        response(&authorization(&sha, &post).unwrap()),
        "b1229fda6cbde871c885cf1853f967e3a9b00679c2d3f8c667296128d90fabd1"
    );
}

#[test]
fn a_quote_or_backslash_in_a_field_is_escaped_and_the_password_never_shows() {
    let password = Secret::new("p@ss\"word");
    let answer = answer(&password, ("a\"b\\c", "/", "cn"));
    let value = authorization(&challenge("r", "n", "MD5", Some("auth")), &answer).unwrap();
    assert!(value.starts_with("Digest username=\"a\\\"b\\\\c\""), "{value}");
    assert!(!value.contains("p@ss"), "{value}");
}

#[test]
fn algorithms_parse_without_case_and_name_themselves_as_written_in_the_rfc() {
    for name in ["MD5", "MD5-sess", "SHA-256", "SHA-256-sess", "SHA-512-256", "SHA-512-256-sess"] {
        assert_eq!(Algorithm::parse(&name.to_ascii_lowercase()).map(Algorithm::name), Some(name.to_owned()));
    }
    assert_eq!(Algorithm::parse("SHA-256"), Some(Algorithm { hash: Hash::Sha256, session: false }));
    for refused in ["SHA-1", "SHA-512", "-sess", ""] {
        assert_eq!(Algorithm::parse(refused), None, "{refused}");
    }
    assert_eq!(
        authorization(&challenge("r", "n", "SHA-1", Some("auth")), &answer(&Secret::new("p"), ("u", "/", "c"))),
        None
    );
}
