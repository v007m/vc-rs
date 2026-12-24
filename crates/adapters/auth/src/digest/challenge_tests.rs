//! `WWW-Authenticate` parsing and choosing the challenge to answer.

use http::header::WWW_AUTHENTICATE;
use http::{HeaderMap, HeaderValue};

use super::{Offered, Pins, choose, info_params, offered, parse};

fn headers(values: &[&str]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for value in values {
        headers.append(WWW_AUTHENTICATE, HeaderValue::from_str(value).unwrap());
    }
    headers
}

fn pairs(offer: &Offered) -> Vec<(&str, &str)> {
    offer.params.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect()
}

#[test]
fn several_challenges_in_one_value_and_across_headers_keep_their_order() {
    let found = offered(&headers(&[
        "Basic realm=\"a, b\", Digest REALM=\"api\", nonce=\"n=1\", qop=\"auth, auth-int\", algorithm=SHA-256",
        "Negotiate abc==, Bearer",
    ]));
    let schemes: Vec<&str> = found.iter().map(|offer| offer.scheme.as_str()).collect();
    assert_eq!(schemes, ["Basic", "Digest", "Negotiate", "Bearer"]);
    assert_eq!(pairs(&found[0]), [("realm", "a, b")]);
    assert_eq!(
        pairs(&found[1]),
        [("realm", "api"), ("nonce", "n=1"), ("qop", "auth, auth-int"), ("algorithm", "SHA-256")]
    );
    assert!(found[2].params.is_empty() && found[3].params.is_empty(), "a token68 and a bare scheme hold no params");
}

#[test]
fn escapes_are_undone_and_a_broken_quote_is_no_param() {
    assert_eq!(
        pairs(&parse(r#"Digest realm="say \"hi\" \\ there", nonce=n"#)[0]),
        [("realm", r#"say "hi" \ there"#), ("nonce", "n")]
    );
    let broken = parse("Digest realm=\"open, nonce=n");
    assert_eq!(broken.len(), 1);
    assert!(broken[0].param("nonce").is_none());
    assert!(parse("").is_empty() && parse(" , ").is_empty());
}

#[test]
fn the_first_supported_challenge_wins_with_auth_preferred() {
    let found = offered(&headers(&[
        "Digest realm=\"r\", nonce=\"n1\", algorithm=SHA-1, qop=\"auth\"",
        "Digest realm=\"r\", nonce=\"n2\", algorithm=SHA-256, qop=\"auth-int,auth\", opaque=\"o\", userhash=true",
        "Digest realm=\"r\", nonce=\"n3\", qop=\"auth\"",
    ]));
    let chosen = choose(&found, Pins::default()).unwrap().unwrap();
    assert_eq!(
        (chosen.nonce.as_str(), chosen.algorithm.as_str(), chosen.qop.as_deref()),
        ("n2", "SHA-256", Some("auth"))
    );
    assert_eq!(chosen.opaque.as_deref(), Some("o"));
    assert!(chosen.userhash && !chosen.stale);
    let md5 = choose(&found, Pins { algorithm: Some("md5"), qop: None }).unwrap().unwrap();
    assert_eq!((md5.nonce.as_str(), md5.algorithm.as_str()), ("n3", "MD5"), "no `algorithm` means MD5");
    let int = choose(&found, Pins { algorithm: None, qop: Some("auth-int") }).unwrap().unwrap();
    assert_eq!((int.nonce.as_str(), int.qop.as_deref()), ("n2", Some("auth-int")));
}

#[test]
fn the_rfc_2069_form_is_answered_only_when_no_challenge_offers_a_qop() {
    let legacy = "Digest realm=\"r\", nonce=\"old\", stale=TRUE";
    let alone = choose(&offered(&headers(&[legacy])), Pins::default()).unwrap().unwrap();
    assert_eq!((alone.nonce.as_str(), alone.qop.as_deref(), alone.stale), ("old", None, true));
    let beside = offered(&headers(&[legacy, "Digest realm=\"r\", nonce=\"new\", algorithm=SHA-1, qop=auth"]));
    let refused = choose(&beside, Pins::default()).unwrap().unwrap_err();
    assert_eq!(refused, "the server offers Digest MD5 with no qop; SHA-1 with qop auth, none of which vc answers");
    let pinned = choose(&offered(&headers(&[legacy])), Pins { algorithm: None, qop: Some("auth") });
    assert!(pinned.unwrap().is_err(), "a qop pin never drops to the RFC 2069 form");
    let session = "Digest realm=\"r\", nonce=\"s\", algorithm=MD5-sess";
    assert!(choose(&offered(&headers(&[session])), Pins::default()).unwrap().is_err(), "a session key needs a cnonce");
}

#[test]
fn no_digest_challenge_is_none_and_one_that_fits_no_pin_says_what_is_offered() {
    assert!(choose(&offered(&headers(&["Basic realm=\"r\""])), Pins::default()).is_none());
    assert!(choose(&[], Pins::default()).is_none());
    let found = offered(&headers(&["Digest realm=\"r\", nonce=\"secret-nonce\", algorithm=MD5, qop=\"auth\""]));
    let refused = choose(&found, Pins { algorithm: Some("SHA-256"), qop: Some("auth-int") }).unwrap().unwrap_err();
    assert_eq!(
        refused,
        "the server offers Digest MD5 with qop auth, none of which fits `algorithm: SHA-256` and `qop: auth-int`"
    );
    assert!(!refused.contains("secret-nonce"));
    let malformed = offered(&headers(&["Digest nonce=\"n\", qop=auth"]));
    assert!(choose(&malformed, Pins::default()).unwrap().is_err(), "a challenge with no realm is not answered");
}

#[test]
fn authentication_info_is_params_alone() {
    let info = info_params("nextnonce=\"n, 2\", qop=auth, rspauth=\"abc\", nc=00000001");
    assert_eq!(info[0], ("nextnonce".to_owned(), "n, 2".to_owned()));
    assert_eq!(info.len(), 4);
}
