use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use super::vectors::{Case, case, cases, file, verifies};
use super::{Alg, KeyError, Object, SigningKey, Stamp, claims, header, jti, mint};

const RSA: &str = "rfc7515-a2-rs256";
const P256: &str = "rfc7515-a3-es256";
const P521: &str = "rfc7520-4.3-es512";
const OCT: &str = "rfc7515-a1-hs256";

fn read(alg: &str, text: &str) -> Result<SigningKey, KeyError> {
    SigningKey::read(Alg::named(alg)?, text)
}

fn jwk(name: &str) -> String {
    case(&format!("{name}.json")).jwk
}

fn checked(check: &str) -> Vec<Case> {
    let cases: Vec<Case> = cases().into_iter().filter(|case| case.check == check).collect();
    assert!(!cases.is_empty(), "no `{check}` cases");
    cases
}

fn object(value: Value) -> Object {
    let Value::Object(object) = value else { panic!("not an object: {value}") };
    object
}

#[test]
fn the_suite_holds_every_rfc_example() {
    let names: Vec<String> = cases().into_iter().map(|case| case.name).collect();
    assert_eq!(names.len(), 8, "{names:?}");
}

#[test]
fn hmac_and_rsa_examples_sign_byte_for_byte() {
    for case in checked("exact") {
        let key = read(&case.alg, &case.jwk).unwrap();
        assert_eq!(key.sign(case.input.as_bytes()).unwrap(), case.signature, "{}", case.name);
    }
}

#[test]
fn ecdsa_and_pss_examples_verify_and_so_do_our_signatures() {
    for case in checked("verify") {
        assert!(verifies(&case.alg, &case.jwk, case.input.as_bytes(), &case.signature), "{}: the RFC's", case.name);
        let ours = read(&case.alg, &case.jwk).unwrap().sign(case.input.as_bytes()).unwrap();
        assert!(verifies(&case.alg, &case.jwk, case.input.as_bytes(), &ours), "{}: ours", case.name);
    }
}

#[test]
fn es512_examples_are_refused_by_name() {
    for case in checked("unsupported") {
        let refused = Alg::named(&case.alg).unwrap_err();
        assert!(matches!(refused, KeyError::Refused { alg: "ES512", .. }), "{}: {refused:?}", case.name);
    }
}

#[test]
fn pkcs8_and_pkcs1_pems_sign_as_the_jwk_does() {
    let rfc = case(&format!("{RSA}.json"));
    for form in ["pkcs8", "pkcs1"] {
        let key = read("RS256", &file(&format!("{RSA}.{form}.pem"))).unwrap();
        assert_eq!(key.sign(rfc.input.as_bytes()).unwrap(), rfc.signature, "{form}");
    }
    let key = read("ES256", &format!("\n  {}\n", file(&format!("{P256}.pkcs8.pem")))).unwrap();
    let ours = key.sign(b"payload").unwrap();
    assert!(verifies("ES256", &jwk(P256), b"payload", &ours));
}

#[test]
fn a_sec1_key_is_refused_with_how_to_convert_it() {
    let sec1 = file(&format!("{P256}.sec1.pem"));
    let refused = read("ES256", &sec1).err().unwrap();
    assert_eq!(refused, KeyError::Sec1);
    assert!(refused.to_string().contains("openssl pkcs8 -topk8 -nocrypt"), "{refused}");
    assert_eq!(read("RS256", &sec1).err(), Some(KeyError::Mismatch { form: "a SEC1 EC PEM key", alg: "RS256" }));
}

#[test]
fn a_key_of_another_family_or_curve_is_a_mismatch_naming_its_form() {
    let pem = |name: &str, form: &str| file(&format!("{name}.{form}.pem"));
    let cases = [
        ("RS256", jwk(P256), "an EC JWK"),
        ("ES256", jwk(RSA), "an RSA JWK"),
        ("HS256", jwk(RSA), "an RSA JWK"),
        ("RS256", jwk(OCT), "an oct JWK"),
        ("ES256", jwk(P521), "an EC JWK on another curve"),
        ("ES384", jwk(P256), "an EC JWK on another curve"),
        ("HS256", pem(RSA, "pkcs8"), "a PEM key"),
        ("ES256", pem(RSA, "pkcs8"), "a PKCS#8 PEM key"),
        ("RS256", pem(P256, "pkcs8"), "a PKCS#8 PEM key"),
        ("ES384", pem(P256, "pkcs8"), "a PKCS#8 PEM key"),
        ("ES256", pem(RSA, "pkcs1"), "a PKCS#1 PEM key"),
    ];
    for (alg, text, form) in cases {
        let alg = Alg::named(alg).unwrap().name();
        assert_eq!(read(alg, &text).err(), Some(KeyError::Mismatch { form, alg }), "{alg} with {form}");
    }
}

#[test]
fn a_malformed_key_names_its_form_and_why() {
    let rsa = jwk(RSA);
    let mut no_qi: Value = serde_json::from_str(&rsa).unwrap();
    no_qi.as_object_mut().unwrap().remove("qi");
    let cases = [
        ("RS256", "not a key".to_owned(), "the key text", "PEM or a JWK"),
        (
            "RS256",
            "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n".to_owned(),
            "a PEM key",
            "`CERTIFICATE`",
        ),
        ("RS256", "-----BEGIN PRIVATE KEY-----\n!!\n".to_owned(), "a PEM key", "not a PEM block"),
        (
            "RS256",
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n".to_owned(),
            "a PKCS#8 PEM key",
            "Invalid",
        ),
        ("RS256", "{not json".to_owned(), "a JWK", "JSON object"),
        ("RS256", r#"{"kty":"OKP","crv":"Ed25519"}"#.to_owned(), "a JWK", "`kty`"),
        ("RS256", no_qi.to_string(), "an RSA JWK", "no `qi`"),
        ("HS256", r#"{"kty":"oct","k":"%%%"}"#.to_owned(), "an oct JWK", "`k` is not base64url"),
    ];
    for (alg, text, form, why) in cases {
        let Err(KeyError::Invalid { form: got, reason }) = read(alg, &text) else { panic!("{form}: read") };
        assert_eq!(got, form, "{why}");
        assert!(reason.contains(why), "{form}: {reason}");
    }
}

#[test]
fn an_error_never_shows_the_key() {
    let mut wrong: Value = serde_json::from_str(&jwk(RSA)).unwrap();
    let p = wrong["p"].as_str().unwrap().to_owned();
    wrong["p"] = Value::from(format!("{}{}", &p[..p.len() - 4], "AAAB"));
    let error = read("RS256", &wrong.to_string()).err().unwrap();
    assert!(matches!(error, KeyError::Invalid { form: "an RSA JWK", .. }), "{error:?}");
    let shown = format!("{error} {error:?}");
    for member in ["n", "d", "p", "q", "dp", "dq", "qi"] {
        let value = wrong[member].as_str().unwrap();
        assert!(!shown.contains(&value[..16]), "{member} shown: {shown}");
    }
}

#[test]
fn an_hs_secret_is_its_text_as_written_and_a_jwk_k_may_be_padded() {
    let jefe = read("HS256", "Jefe").unwrap().sign(b"what do ya want for nothing?").unwrap();
    let rfc4231 = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";
    let hex: Vec<String> = jefe.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(hex.concat(), rfc4231);
    let newline = read("HS256", "Jefe\n").unwrap().sign(b"what do ya want for nothing?").unwrap();
    assert_ne!(newline, jefe, "a trailing newline is part of the secret");
    let rfc = case(&format!("{OCT}.json"));
    let mut padded: Value = serde_json::from_str(&rfc.jwk).unwrap();
    padded["k"] = Value::from(format!("{}=", padded["k"].as_str().unwrap()));
    let key = read("HS256", &padded.to_string()).unwrap();
    assert_eq!(key.sign(rfc.input.as_bytes()).unwrap(), rfc.signature);
}

#[test]
fn algorithms_are_named_exactly_and_three_are_refused_by_name() {
    let names = ["HS256", "HS384", "HS512", "RS256", "RS384", "RS512", "PS256", "PS384", "PS512", "ES256", "ES384"];
    for name in names {
        assert_eq!(Alg::named(name).unwrap().name(), name);
    }
    for name in ["none", "EdDSA", "ES512"] {
        assert!(matches!(Alg::named(name), Err(KeyError::Refused { alg, .. }) if alg == name), "{name}");
    }
    for name in ["rs256", "HS1", "", "RSA-OAEP"] {
        assert_eq!(Alg::named(name).err(), Some(KeyError::UnknownAlg), "{name:?}");
    }
    let none = Alg::named("none").unwrap_err().to_string();
    assert_eq!(none, "`alg: none` is not supported: a token is always signed");
}

#[test]
fn the_header_has_alg_typ_and_kid_and_extra_fields_never_replace_alg() {
    let alg = Alg::named("RS256").unwrap();
    assert_eq!(Value::Object(header(alg, None, &Object::new())), json!({ "alg": "RS256", "typ": "JWT" }));
    let extra = object(json!({ "alg": "none", "typ": "at+jwt", "x5t": "thumb" }));
    let got = header(alg, Some("partner-2026"), &extra);
    assert_eq!(Value::Object(got), json!({ "alg": "RS256", "typ": "at+jwt", "kid": "partner-2026", "x5t": "thumb" }));
}

#[test]
fn claims_get_iat_exp_and_jti_unless_written_and_keep_their_types() {
    let stamp = Stamp { now: 1_700_000_000, lifetime: 300, jti: "id-1".to_owned() };
    let written = object(json!({ "iss": "tests", "aud": ["a", "b"], "n": 3, "ok": true, "ctx": { "tier": 1 } }));
    let got = Value::Object(claims(&written, &stamp));
    let expected = json!({
        "iss": "tests", "aud": ["a", "b"], "n": 3, "ok": true, "ctx": { "tier": 1 },
        "iat": 1_700_000_000_u64, "exp": 1_700_000_300_u64, "jti": "id-1",
    });
    assert_eq!(got, expected);
    let issued = Value::Object(claims(&object(json!({ "iat": 1000 })), &stamp));
    assert_eq!((&issued["iat"], &issued["exp"]), (&json!(1000), &json!(1300)));
    let kept = object(json!({ "iat": "soon", "exp": 5, "jti": "mine" }));
    let got = Value::Object(claims(&kept, &stamp));
    assert_eq!(got, json!({ "iat": "soon", "exp": 5, "jti": "mine" }));
}

#[test]
fn jti_is_a_version_4_uuid_from_two_draws() {
    assert_eq!(jti(0, 0), "00000000-0000-4000-8000-000000000000");
    assert_eq!(jti(u64::MAX, u64::MAX), "ffffffff-ffff-4fff-bfff-ffffffffffff");
    assert_eq!(jti(0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210), "01234567-89ab-4def-bedc-ba9876543210");
}

#[test]
fn a_minted_token_is_three_base64url_parts_signed_over_the_first_two() {
    let key = read("HS256", &jwk(OCT)).unwrap();
    let head = header(key.alg(), Some("k1"), &Object::new());
    let body = object(json!({ "sub": "tests", "aud": ["a"] }));
    let token = mint(&key, &head, &body).unwrap();
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3, "{token}");
    let decode = |part: &str| serde_json::from_slice::<Value>(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap();
    assert_eq!((decode(parts[0]), decode(parts[1])), (Value::Object(head), Value::Object(body)));
    let input = format!("{}.{}", parts[0], parts[1]);
    assert_eq!(URL_SAFE_NO_PAD.decode(parts[2]).unwrap(), key.sign(input.as_bytes()).unwrap());
}

#[test]
fn rsa_tokens_repeat_and_ecdsa_tokens_verify() {
    let body = object(json!({ "sub": "tests" }));
    let rsa = read("RS256", &jwk(RSA)).unwrap();
    let head = header(rsa.alg(), None, &Object::new());
    assert_eq!(mint(&rsa, &head, &body).unwrap(), mint(&rsa, &head, &body).unwrap());
    let ec = read("ES256", &jwk(P256)).unwrap();
    let token = mint(&ec, &header(ec.alg(), None, &Object::new()), &body).unwrap();
    let (input, signature) = token.rsplit_once('.').unwrap();
    let signature = URL_SAFE_NO_PAD.decode(signature).unwrap();
    assert_eq!(signature.len(), 64, "ES256 signs as r ‖ s");
    assert!(verifies("ES256", &jwk(P256), input.as_bytes(), &signature));
}

#[test]
fn an_hs_secret_that_starts_with_a_brace_is_text_unless_it_is_a_jwk() {
    let braced = read("HS256", "{not-json-but-a-secret-of-32-bytes}").unwrap();
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, b"{not-json-but-a-secret-of-32-bytes}");
    assert_eq!(braced.sign(b"x").unwrap(), ring::hmac::sign(&key, b"x").as_ref());
    let object = read("HS256", r#"{"secret": "an object with no kty"}"#);
    assert!(object.is_ok(), "{:?}", object.err());
    assert!(read("RS256", r#"{"secret": "no kty"}"#).is_err());
}

#[test]
fn an_empty_or_blank_hs_secret_is_refused() {
    for blank in ["", "   ", "\n\t"] {
        let error = read("HS256", blank).err();
        assert_eq!(
            error,
            Some(KeyError::Invalid { form: "the secret", reason: "it is empty".to_owned() }),
            "{blank:?}"
        );
    }
}
