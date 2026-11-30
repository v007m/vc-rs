//! A PEM key: PKCS#8 for RSA and EC, PKCS#1 for RSA. SEC1 is refused with how to convert it.

use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, RsaKeyPair};
use zeroize::Zeroizing;

use super::{Alg, Family, KeyError, Pair, rejected};

const PKCS8: &str = "PRIVATE KEY";
const PKCS1: &str = "RSA PRIVATE KEY";
const SEC1: &str = "EC PRIVATE KEY";
const PKCS8_FORM: &str = "a PKCS#8 PEM key";
const PKCS1_FORM: &str = "a PKCS#1 PEM key";

/// The first PEM block in `text` as a key for `alg`.
pub fn read(alg: Alg, text: &str) -> Result<Pair, KeyError> {
    let block = ::pem::parse(text).map_err(|_| invalid("a PEM key", "it is not a PEM block".to_owned()))?;
    let tag = block.tag().to_owned();
    let der = Zeroizing::new(block.into_contents());
    match alg.family {
        Family::Hmac(_) => Err(alg.mismatch("a PEM key")),
        _ if tag == SEC1 => sec1(alg),
        Family::Rsa(encoding) => rsa(alg, &tag, &der).map(|pair| Pair::Rsa(pair, encoding)),
        Family::Ecdsa(signing, _) if tag == PKCS8 => EcdsaKeyPair::from_pkcs8(signing, &der, &SystemRandom::new())
            .map(Pair::Ecdsa)
            .map_err(|error| rejected(alg, PKCS8_FORM, &error)),
        Family::Ecdsa(..) if tag == PKCS1 => Err(alg.mismatch(PKCS1_FORM)),
        Family::Ecdsa(..) => Err(unknown(&tag)),
    }
}

/// A SEC1 key: refused for ES*, which reads it only as PKCS#8, and a mismatch for RS* and PS*.
const fn sec1(alg: Alg) -> Result<Pair, KeyError> {
    match alg.family {
        Family::Ecdsa(..) => Err(KeyError::Sec1),
        Family::Hmac(_) | Family::Rsa(_) => Err(alg.mismatch("a SEC1 EC PEM key")),
    }
}

fn rsa(alg: Alg, tag: &str, der: &[u8]) -> Result<RsaKeyPair, KeyError> {
    if tag == PKCS8 {
        return RsaKeyPair::from_pkcs8(der).map_err(|error| rejected(alg, PKCS8_FORM, &error));
    }
    if tag == PKCS1 {
        return RsaKeyPair::from_der(der).map_err(|error| rejected(alg, PKCS1_FORM, &error));
    }
    Err(unknown(tag))
}

/// A block that holds no private key vc reads, such as a certificate or a public key.
fn unknown(tag: &str) -> KeyError {
    invalid("a PEM key", format!("a `{tag}` block is not a private key; use `{PKCS8}` (PKCS#8)"))
}

const fn invalid(form: &'static str, reason: String) -> KeyError {
    KeyError::Invalid { form, reason }
}
