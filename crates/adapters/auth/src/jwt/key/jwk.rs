//! A private JWK (RFC 7517, RFC 7518 section 6): `kty` `RSA` with every CRT member, `EC` with
//! `crv`, `x`, `y` and `d`, or `oct` with `k`.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::hmac;
use ring::rand::SystemRandom;
use ring::rsa::{KeyPairComponents, PublicKeyComponents};
use ring::signature::{EcdsaKeyPair, EcdsaSigningAlgorithm, RsaKeyPair};
use serde_json::{Map, Value};
use zeroize::{Zeroize as _, Zeroizing};

use super::{Alg, Family, KeyError, Pair, rejected};

const RSA_FORM: &str = "an RSA JWK";
const EC_FORM: &str = "an EC JWK";
const OCT_FORM: &str = "an oct JWK";

/// Each `kty` with the form it names.
const KINDS: [(&str, &str); 3] = [("RSA", RSA_FORM), ("EC", EC_FORM), ("oct", OCT_FORM)];

/// The members an RSA JWK needs, in the order ring takes them.
const RSA_MEMBERS: [&str; 8] = ["n", "e", "d", "p", "q", "dp", "dq", "qi"];

type Bytes = Zeroizing<Vec<u8>>;

/// A parsed JWK whose text members, the private ones among them, are scrubbed when it drops.
struct Jwk(Map<String, Value>);

impl Jwk {
    fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }
}

impl Drop for Jwk {
    fn drop(&mut self) {
        self.0
            .values_mut()
            .filter_map(|value| if let Value::String(text) = value { Some(text) } else { None })
            .for_each(String::zeroize);
    }
}

/// `text` as a JSON object, scrubbed when it drops.
fn parsed(text: &str) -> Option<Jwk> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(jwk)) => Some(Jwk(jwk)),
        _ => None,
    }
}

/// Whether `text` is a JSON object with a `kty`: a JWK, not a secret that starts with `{`.
pub fn is_jwk(text: &str) -> bool {
    text.starts_with('{') && parsed(text).is_some_and(|jwk| jwk.get("kty").is_some())
}

/// The JSON object `text` as a key for `alg`.
pub fn read(alg: Alg, text: &str) -> Result<Pair, KeyError> {
    let Some(jwk) = parsed(text) else {
        return Err(invalid("a JWK", "it is not a JSON object".to_owned()));
    };
    let kty = jwk.get("kty").and_then(Value::as_str).unwrap_or_default();
    let Some(&(_, form)) = KINDS.iter().find(|(kind, _)| *kind == kty) else {
        return Err(invalid("a JWK", "its `kty` is not `RSA`, `EC` or `oct`".to_owned()));
    };
    match alg.family {
        Family::Hmac(hmac) if form == OCT_FORM => Ok(Pair::Hmac(hmac::Key::new(*hmac, &member(&jwk, "k", form)?))),
        Family::Rsa(encoding) if form == RSA_FORM => rsa(alg, &jwk).map(|pair| Pair::Rsa(pair, encoding)),
        Family::Ecdsa(signing, crv) if form == EC_FORM => ec(alg, &jwk, (signing, crv)).map(Pair::Ecdsa),
        _ => Err(alg.mismatch(form)),
    }
}

fn rsa(alg: Alg, jwk: &Jwk) -> Result<RsaKeyPair, KeyError> {
    let parts = RSA_MEMBERS.iter().map(|name| member(jwk, name, RSA_FORM)).collect::<Result<Vec<_>, _>>()?;
    let [modulus, exponent, private, prime_p, prime_q, exponent_p, exponent_q, coefficient] = parts.as_slice() else {
        return Err(invalid(RSA_FORM, "it needs n, e, d, p, q, dp, dq and qi".to_owned()));
    };
    let components = KeyPairComponents {
        public_key: PublicKeyComponents { n: modulus.as_slice(), e: exponent.as_slice() },
        d: private.as_slice(),
        p: prime_p.as_slice(),
        q: prime_q.as_slice(),
        dP: exponent_p.as_slice(),
        dQ: exponent_q.as_slice(),
        qInv: coefficient.as_slice(),
    };
    RsaKeyPair::from_components(&components).map_err(|error| rejected(alg, RSA_FORM, &error))
}

/// An EC JWK on `curve`'s named curve; one on another curve is a mismatch.
fn ec(alg: Alg, jwk: &Jwk, curve: (&'static EcdsaSigningAlgorithm, &str)) -> Result<EcdsaKeyPair, KeyError> {
    let (signing, crv) = curve;
    if jwk.get("crv").and_then(Value::as_str) != Some(crv) {
        return Err(alg.mismatch("an EC JWK on another curve"));
    }
    let private = member(jwk, "d", EC_FORM)?;
    let mut point = Zeroizing::new(vec![0x04]);
    point.extend_from_slice(&member(jwk, "x", EC_FORM)?);
    point.extend_from_slice(&member(jwk, "y", EC_FORM)?);
    EcdsaKeyPair::from_private_key_and_public_key(signing, &private, &point, &SystemRandom::new())
        .map_err(|error| rejected(alg, EC_FORM, &error))
}

/// The base64url member `name`, decoded; trailing `=` is allowed.
fn member(jwk: &Jwk, name: &str, form: &'static str) -> Result<Bytes, KeyError> {
    let text = jwk.get(name).and_then(Value::as_str).ok_or_else(|| invalid(form, format!("it has no `{name}`")))?;
    let decoded = URL_SAFE_NO_PAD.decode(text.trim_end_matches('='));
    decoded.map(Zeroizing::new).map_err(|_| invalid(form, format!("its `{name}` is not base64url")))
}

const fn invalid(form: &'static str, reason: String) -> KeyError {
    KeyError::Invalid { form, reason }
}
