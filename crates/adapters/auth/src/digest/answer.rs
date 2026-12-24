//! The Digest answer (RFC 7616 section 3.4, D1532, D1537): HA1, HA2 and `response`, and the
//! `authorization` value that carries them. HA1 and the session key are wiped when dropped and
//! never leave this module.

use md5::Md5;
use sha2::{Digest, Sha256, Sha512_256};
use vc_interfaces::{Challenge, Secret};
use zeroize::Zeroizing;

use crate::sigv4::hex;

/// The hash functions Digest names, by their names in `algorithm` without `-sess`.
const HASHES: [(&str, Hash); 3] = [("MD5", Hash::Md5), ("SHA-256", Hash::Sha256), ("SHA-512-256", Hash::Sha512_256)];

/// The suffix that makes HA1 a session key (RFC 7616 section 3.4.2).
const SESSION: &str = "-sess";

/// A hash function Digest answers with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    /// MD5 (RFC 1321), the RFC 2617 default.
    Md5,
    /// SHA-256.
    Sha256,
    /// SHA-512/256 (FIPS 180-4 section 6.7).
    Sha512_256,
}

impl Hash {
    /// The lowercase hex hash of `parts` joined with `:`, wiped when dropped.
    fn of(self, parts: &[&[u8]]) -> Zeroizing<String> {
        match self {
            Self::Md5 => joined::<Md5>(parts),
            Self::Sha256 => joined::<Sha256>(parts),
            Self::Sha512_256 => joined::<Sha512_256>(parts),
        }
    }
}

/// The hex hash of `parts` joined with `:` under `D`; the hash state is wiped as it is
/// finished, and the digest's bytes when they are dropped.
fn joined<D: Digest>(parts: &[&[u8]]) -> Zeroizing<String> {
    let mut hasher = D::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            hasher.update(b":");
        }
        hasher.update(part);
    }
    let digest = Zeroizing::new(hasher.finalize().to_vec());
    Zeroizing::new(hex(&digest))
}

/// An `algorithm`: a hash, and whether HA1 is a session key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Algorithm {
    /// The hash function.
    pub hash: Hash,
    /// Whether it is a `-sess` variant.
    pub session: bool,
}

impl Algorithm {
    /// The algorithm `name` names, ignoring case; `None` for one vc does not answer, such as
    /// `SHA-1` or a `token68`.
    pub fn parse(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        let (base, session) = lower.strip_suffix(SESSION).map_or((lower.as_str(), false), |base| (base, true));
        let hash = HASHES.iter().find(|(own, _)| own.eq_ignore_ascii_case(base)).map(|(_, hash)| *hash)?;
        Some(Self { hash, session })
    }

    /// The name as RFC 7616 writes it, such as `SHA-256-sess`.
    pub fn name(self) -> String {
        let base = HASHES.iter().find(|(_, hash)| *hash == self.hash).map_or("MD5", |(name, _)| name);
        if self.session { format!("{base}{SESSION}") } else { base.to_owned() }
    }
}

/// What one answer is made from besides the challenge.
pub struct Answer<'a> {
    /// The user, as rendered.
    pub username: &'a str,
    /// The password, as rendered.
    pub password: &'a Secret,
    /// The request's method, such as `GET`.
    pub method: &'a str,
    /// The request-target as sent: the path and query.
    pub uri: &'a str,
    /// The body as sent, hashed for `auth-int`.
    pub body: &'a [u8],
    /// The client nonce: fresh random text.
    pub cnonce: &'a str,
    /// How many requests have answered this nonce, this one included.
    pub count: u32,
}

/// The `authorization` value answering `challenge`; `None` when its algorithm is not one vc
/// answers.
pub fn authorization(challenge: &Challenge, answer: &Answer<'_>) -> Option<String> {
    let algorithm = Algorithm::parse(&challenge.algorithm)?;
    let hash = algorithm.hash;
    let nc = format!("{:08x}", answer.count);
    let response = response(challenge, answer, (algorithm, &nc));
    let username = if challenge.userhash {
        hash.of(&[answer.username.as_bytes(), challenge.realm.as_bytes()]).to_string()
    } else {
        answer.username.to_owned()
    };
    let mut fields = vec![
        format!("username={}", quoted(&username)),
        format!("realm={}", quoted(&challenge.realm)),
        format!("uri={}", quoted(answer.uri)),
        format!("algorithm={}", algorithm.name()),
        format!("nonce={}", quoted(&challenge.nonce)),
    ];
    if let Some(qop) = &challenge.qop {
        fields.extend([format!("nc={nc}"), format!("cnonce={}", quoted(answer.cnonce)), format!("qop={qop}")]);
    }
    fields.push(format!("response={}", quoted(&response)));
    fields.extend(challenge.opaque.as_deref().map(|opaque| format!("opaque={}", quoted(opaque))));
    fields.extend(challenge.userhash.then(|| "userhash=true".to_owned()));
    Some(format!("Digest {}", fields.join(", ")))
}

/// `response`: H(HA1:nonce:nc:cnonce:qop:HA2), or H(HA1:nonce:HA2) with no qop (RFC 2069).
fn response(challenge: &Challenge, answer: &Answer<'_>, (algorithm, nc): (Algorithm, &str)) -> String {
    let hash = algorithm.hash;
    let ha1 = ha1(challenge, answer, algorithm);
    let ha2 = ha2(challenge, answer, hash);
    let nonce = challenge.nonce.as_bytes();
    let legacy = || hash.of(&[ha1.as_bytes(), nonce, ha2.as_bytes()]);
    let response = challenge.qop.as_ref().map_or_else(legacy, |qop| {
        hash.of(&[ha1.as_bytes(), nonce, nc.as_bytes(), answer.cnonce.as_bytes(), qop.as_bytes(), ha2.as_bytes()])
    });
    response.to_string()
}

/// HA1: H(user:realm:password), and for `-sess`, H(that:nonce:cnonce).
fn ha1(challenge: &Challenge, answer: &Answer<'_>, algorithm: Algorithm) -> Zeroizing<String> {
    let parts = [answer.username.as_bytes(), challenge.realm.as_bytes(), answer.password.expose().as_bytes()];
    let base = algorithm.hash.of(&parts);
    if !algorithm.session {
        return base;
    }
    algorithm.hash.of(&[base.as_bytes(), challenge.nonce.as_bytes(), answer.cnonce.as_bytes()])
}

/// HA2: H(method:uri), and for `auth-int`, H(method:uri:H(body)).
fn ha2(challenge: &Challenge, answer: &Answer<'_>, hash: Hash) -> Zeroizing<String> {
    let (method, uri) = (answer.method.as_bytes(), answer.uri.as_bytes());
    if challenge.qop.as_deref() == Some("auth-int") {
        let body = hash.of(&[answer.body]);
        return hash.of(&[method, uri, body.as_bytes()]);
    }
    hash.of(&[method, uri])
}

/// `text` as a quoted-string, `"` and `\` escaped.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for next in text.chars() {
        if matches!(next, '"' | '\\') {
            out.push('\\');
        }
        out.push(next);
    }
    out.push('"');
    out
}

#[cfg(test)]
#[path = "answer_tests.rs"]
mod tests;
