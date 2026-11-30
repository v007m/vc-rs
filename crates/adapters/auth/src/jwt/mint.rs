//! A token from its header and claims (RFC 7515 section 7.1, compact form): each part as
//! base64url JSON, then the signature over `header.claims`.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Map, Value};

use super::key::{Alg, KeyError, SigningKey};

/// A JSON object: a token's header or claims.
pub type Object = Map<String, Value>;

/// What vc stamps on the claims a test leaves out (D775).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    /// Now, in seconds since the Unix epoch: `iat`.
    pub now: u64,
    /// How long the token lasts in seconds: `exp` is `iat` plus this.
    pub lifetime: u64,
    /// A fresh UUID: `jti`.
    pub jti: String,
}

/// The header: `alg`, `typ: JWT`, `kid` from `key_id`, then the `extra` fields, which may
/// replace `typ` but never `alg` (V2213 reports one written).
pub fn header(alg: Alg, key_id: Option<&str>, extra: &Object) -> Object {
    let mut header = Object::new();
    header.insert("typ".to_owned(), Value::from("JWT"));
    if let Some(key_id) = key_id {
        header.insert("kid".to_owned(), Value::from(key_id));
    }
    header.extend(extra.iter().map(|(name, value)| (name.clone(), value.clone())));
    header.insert("alg".to_owned(), Value::from(alg.name()));
    header
}

/// The `written` claims, with `iat`, `exp` and `jti` from `stamp` where they are not written.
/// `exp` counts from a written whole-number `iat`.
pub fn claims(written: &Object, stamp: &Stamp) -> Object {
    let mut claims = written.clone();
    let issued = claims.get("iat").and_then(Value::as_u64).unwrap_or(stamp.now);
    claims.entry("iat").or_insert_with(|| Value::from(issued));
    claims.entry("exp").or_insert_with(|| Value::from(issued.saturating_add(stamp.lifetime)));
    claims.entry("jti").or_insert_with(|| Value::from(stamp.jti.clone()));
    claims
}

/// A version 4 UUID from two random draws (RFC 9562 section 5.4), for `jti`.
pub fn jti(high: u64, low: u64) -> String {
    let high = (high & !0xf000) | 0x4000;
    let low = (low & !(0xc0_u64 << 56)) | (0x80_u64 << 56);
    let (time_low, time_mid, time_high) = (high >> 32, (high >> 16) & 0xffff, high & 0xffff);
    format!("{time_low:08x}-{time_mid:04x}-{time_high:04x}-{:04x}-{:012x}", low >> 48, low & 0xffff_ffff_ffff)
}

/// The compact token: `header.claims.signature`, each base64url without padding.
///
/// # Errors
///
/// [`KeyError::Signing`] when the key cannot sign.
pub fn mint(key: &SigningKey, header: &Object, claims: &Object) -> Result<String, KeyError> {
    let input = format!("{}.{}", part(header), part(claims));
    let signature = key.sign(input.as_bytes())?;
    Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

fn part(object: &Object) -> String {
    URL_SAFE_NO_PAD.encode(Value::Object(object.clone()).to_string())
}
