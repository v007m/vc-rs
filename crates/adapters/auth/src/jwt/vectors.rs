//! The JWS examples of RFC 7515 appendix A and RFC 7520 section 4, in `tests/jwt/`: each
//! case's private JWK (without `use` and `alg`) and its compact token, copied from the RFC's
//! text. The `.pem` files are the same RFC keys as PKCS#8, PKCS#1 and SEC1. The examples are
//! code components of those RFCs, used under the IETF Trust's Revised BSD License.
//!
//! A case's `check` says how it is tested: `exact` signatures (HMAC and RSA PKCS#1 v1.5 are
//! deterministic) must come out byte for byte; `verify` ones (ECDSA and PSS use a random value)
//! are checked with the public key, ours and the RFC's alike; `unsupported` ones use an
//! algorithm vc refuses (D772).

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::signature::{self, RsaPublicKeyComponents, UnparsedPublicKey, VerificationAlgorithm};
use serde_json::Value;

/// One RFC example.
pub struct Case {
    /// The file's name, for failure messages.
    pub name: String,
    /// `RS256` and so on.
    pub alg: String,
    /// `exact`, `verify` or `unsupported`.
    pub check: String,
    /// The private JWK as JSON text.
    pub jwk: String,
    /// `header.claims`, the signing input.
    pub input: String,
    /// The signature, decoded.
    pub signature: Vec<u8>,
}

fn suite() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/jwt")
}

/// The text of the file `name` in the suite.
pub fn file(name: &str) -> String {
    fs::read_to_string(suite().join(name)).unwrap()
}

/// Every case, by name.
pub fn cases() -> Vec<Case> {
    let mut names: Vec<String> = fs::read_dir(suite())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| Path::new(name).extension().is_some_and(|extension| extension == "json"))
        .collect();
    names.sort();
    names.iter().map(|name| case(name)).collect()
}

/// The case in the file `name`.
pub fn case(name: &str) -> Case {
    let case: Value = serde_json::from_str(&file(name)).unwrap();
    let text = |key: &str| case[key].as_str().unwrap().to_owned();
    let jws = text("jws");
    let (input, signature) = jws.rsplit_once('.').unwrap();
    Case {
        name: name.to_owned(),
        alg: text("alg"),
        check: text("check"),
        jwk: case["jwk"].to_string(),
        input: input.to_owned(),
        signature: URL_SAFE_NO_PAD.decode(signature).unwrap(),
    }
}

/// Whether `signature` over `input` verifies with the public half of the private `jwk`.
pub fn verifies(alg: &str, jwk: &str, input: &[u8], signature: &[u8]) -> bool {
    let jwk: Value = serde_json::from_str(jwk).unwrap();
    let member = |name: &str| URL_SAFE_NO_PAD.decode(jwk[name].as_str().unwrap()).unwrap();
    if jwk["kty"] == "RSA" {
        let public = RsaPublicKeyComponents { n: member("n"), e: member("e") };
        return public.verify(rsa(alg), input, signature).is_ok();
    }
    let point = [vec![0x04], member("x"), member("y")].concat();
    UnparsedPublicKey::new(ecdsa(alg), point).verify(input, signature).is_ok()
}

fn rsa(alg: &str) -> &'static signature::RsaParameters {
    let table: [(&str, &'static signature::RsaParameters); 6] = [
        ("RS256", &signature::RSA_PKCS1_2048_8192_SHA256),
        ("RS384", &signature::RSA_PKCS1_2048_8192_SHA384),
        ("RS512", &signature::RSA_PKCS1_2048_8192_SHA512),
        ("PS256", &signature::RSA_PSS_2048_8192_SHA256),
        ("PS384", &signature::RSA_PSS_2048_8192_SHA384),
        ("PS512", &signature::RSA_PSS_2048_8192_SHA512),
    ];
    table.iter().find(|(name, _)| *name == alg).unwrap().1
}

fn ecdsa(alg: &str) -> &'static dyn VerificationAlgorithm {
    let table: [(&str, &'static dyn VerificationAlgorithm); 2] =
        [("ES256", &signature::ECDSA_P256_SHA256_FIXED), ("ES384", &signature::ECDSA_P384_SHA384_FIXED)];
    table.iter().find(|(name, _)| *name == alg).unwrap().1
}
