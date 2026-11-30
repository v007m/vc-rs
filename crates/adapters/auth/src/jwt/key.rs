//! The signing algorithms (D772) and the keys that sign with them (D774): a PKCS#8 or PKCS#1
//! PEM, a JWK, or for HS* the secret as written. An error names the key's form, never its bytes.

mod jwk;
mod pem;

use ring::hmac;
use ring::rand::SystemRandom;
use ring::signature::{self, EcdsaKeyPair, EcdsaSigningAlgorithm, RsaEncoding, RsaKeyPair};

/// What a signing algorithm needs from its key.
#[derive(Clone, Copy, Debug)]
enum Family {
    /// HS*: a shared secret.
    Hmac(&'static hmac::Algorithm),
    /// RS* and PS*: an RSA key pair, with the signature's padding.
    Rsa(&'static dyn RsaEncoding),
    /// ES*: an EC key pair on the curve named as a JWK's `crv` names it.
    Ecdsa(&'static EcdsaSigningAlgorithm, &'static str),
}

/// A signing algorithm, as a token's `alg` names it.
#[derive(Clone, Copy, Debug)]
pub struct Alg {
    name: &'static str,
    family: Family,
}

/// Every algorithm vc signs with (RFC 7518 section 3.1).
const ALGS: [Alg; 11] = [
    Alg { name: "HS256", family: Family::Hmac(&hmac::HMAC_SHA256) },
    Alg { name: "HS384", family: Family::Hmac(&hmac::HMAC_SHA384) },
    Alg { name: "HS512", family: Family::Hmac(&hmac::HMAC_SHA512) },
    Alg { name: "RS256", family: Family::Rsa(&signature::RSA_PKCS1_SHA256) },
    Alg { name: "RS384", family: Family::Rsa(&signature::RSA_PKCS1_SHA384) },
    Alg { name: "RS512", family: Family::Rsa(&signature::RSA_PKCS1_SHA512) },
    Alg { name: "PS256", family: Family::Rsa(&signature::RSA_PSS_SHA256) },
    Alg { name: "PS384", family: Family::Rsa(&signature::RSA_PSS_SHA384) },
    Alg { name: "PS512", family: Family::Rsa(&signature::RSA_PSS_SHA512) },
    Alg { name: "ES256", family: Family::Ecdsa(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, "P-256") },
    Alg { name: "ES384", family: Family::Ecdsa(&signature::ECDSA_P384_SHA384_FIXED_SIGNING, "P-384") },
];

/// How a PEM key starts.
const PEM_START: &str = "-----BEGIN";

/// The algorithms refused by name, with why (D772).
const REFUSED: [(&str, &str); 3] = [
    ("none", "a token is always signed"),
    ("EdDSA", "it is not offered yet; use ES256 or RS256"),
    ("ES512", "P-521 keys cannot sign here; use ES384"),
];

/// Why a key cannot sign: its form is named, never its bytes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    /// `alg` names no algorithm.
    #[error("`alg` is not a signing algorithm: use HS256/384/512, RS256/384/512, PS256/384/512, ES256 or ES384")]
    UnknownAlg,
    /// `alg` names an algorithm refused by name.
    #[error("`alg: {alg}` is not supported: {why}")]
    Refused {
        /// The algorithm.
        alg: &'static str,
        /// Why.
        why: &'static str,
    },
    /// A SEC1 `EC PRIVATE KEY`, which is read only as PKCS#8.
    #[error("a SEC1 `EC PRIVATE KEY` is not read: convert it with `openssl pkcs8 -topk8 -nocrypt -in key.pem`")]
    Sec1,
    /// A key of another family or curve.
    #[error("{form} cannot sign {alg}")]
    Mismatch {
        /// The key's form.
        form: &'static str,
        /// The algorithm.
        alg: &'static str,
    },
    /// A key that is not well formed.
    #[error("{form} was not read: {reason}")]
    Invalid {
        /// The key's form.
        form: &'static str,
        /// Why, without the key's bytes.
        reason: String,
    },
    /// A signature that failed to compute.
    #[error("the {alg} signature failed")]
    Signing {
        /// The algorithm.
        alg: &'static str,
    },
}

/// A key read for one algorithm.
enum Pair {
    Hmac(hmac::Key),
    Rsa(RsaKeyPair, &'static dyn RsaEncoding),
    Ecdsa(EcdsaKeyPair),
}

/// A key ready to sign with its algorithm.
pub struct SigningKey {
    alg: Alg,
    pair: Pair,
}

impl Alg {
    /// The algorithm `name` names, as written (`RS256`, not `rs256`).
    ///
    /// # Errors
    ///
    /// [`KeyError::Refused`] for `none`, `EdDSA` and `ES512`, [`KeyError::UnknownAlg`] otherwise.
    pub fn named(name: &str) -> Result<Self, KeyError> {
        if let Some(alg) = ALGS.iter().find(|alg| alg.name == name) {
            return Ok(*alg);
        }
        let refused = REFUSED.iter().find(|(refused, _)| *refused == name);
        Err(refused.map_or(KeyError::UnknownAlg, |&(alg, why)| KeyError::Refused { alg, why }))
    }

    /// Its name, for the token's `alg` header.
    pub const fn name(self) -> &'static str {
        self.name
    }

    const fn mismatch(self, form: &'static str) -> KeyError {
        KeyError::Mismatch { form, alg: self.name }
    }
}

impl SigningKey {
    /// `text` as a key for `alg`: a PEM, a JWK (a JSON object with a `kty`), or for HS* the
    /// secret's bytes as written, whitespace and all (D794), so an HS* secret may start with `{`.
    ///
    /// # Errors
    ///
    /// A [`KeyError`] naming the form when the key is not well formed, is empty or does not
    /// fit `alg`.
    pub fn read(alg: Alg, text: &str) -> Result<Self, KeyError> {
        let written = text.trim();
        let pair = match alg.family {
            _ if written.starts_with(PEM_START) => pem::read(alg, written)?,
            Family::Hmac(hmac) if !jwk::is_jwk(written) => secret(*hmac, text)?,
            _ if written.starts_with('{') => jwk::read(alg, written)?,
            Family::Hmac(_) | Family::Rsa(_) | Family::Ecdsa(..) => {
                let reason = format!("{} signs with a PEM or a JWK", alg.name);
                return Err(KeyError::Invalid { form: "the key text", reason });
            }
        };
        Ok(Self { alg, pair })
    }

    /// Its algorithm.
    pub const fn alg(&self) -> Alg {
        self.alg
    }

    /// The signature over `input`: an HMAC, or an RSA or ECDSA signature (`r ‖ s` for ES*).
    ///
    /// # Errors
    ///
    /// [`KeyError::Signing`] when ring cannot sign.
    pub fn sign(&self, input: &[u8]) -> Result<Vec<u8>, KeyError> {
        let random = SystemRandom::new();
        let signature = match &self.pair {
            Pair::Hmac(key) => Ok(hmac::sign(key, input).as_ref().to_vec()),
            Pair::Rsa(pair, encoding) => {
                let mut signature = vec![0; pair.public().modulus_len()];
                pair.sign(*encoding, &random, input, &mut signature).map(|()| signature)
            }
            Pair::Ecdsa(pair) => pair.sign(&random, input).map(|signature| signature.as_ref().to_vec()),
        };
        signature.map_err(|_| KeyError::Signing { alg: self.alg.name })
    }
}

/// `text`'s UTF-8 bytes as an HS* secret; an empty one signs nothing a server should trust.
fn secret(hmac: hmac::Algorithm, text: &str) -> Result<Pair, KeyError> {
    if text.trim().is_empty() {
        return Err(KeyError::Invalid { form: "the secret", reason: "it is empty".to_owned() });
    }
    Ok(Pair::Hmac(hmac::Key::new(hmac, text.as_bytes())))
}

/// `rejected` from ring as a [`KeyError`]: a key of the wrong algorithm is a mismatch. ring's
/// `WrongAlgorithm` text is pinned by the PKCS#8 cases of the mismatch test, so a ring update
/// that renames it fails there rather than here.
fn rejected(alg: Alg, form: &'static str, rejected: &ring::error::KeyRejected) -> KeyError {
    let reason = rejected.to_string();
    if reason == "WrongAlgorithm" {
        return alg.mismatch(form);
    }
    KeyError::Invalid { form, reason }
}
