//! Reading `WWW-Authenticate` (RFC 7235 section 4.1): every challenge in every header, each a
//! scheme with its auth-params, and choosing the Digest one to answer (RFC 7616 section 3.3,
//! D1531, D1535). A `token68` challenge, such as `Negotiate abc==`, is kept with no params.

use http::HeaderMap;
use http::header::WWW_AUTHENTICATE;
use vc_interfaces::Challenge;

use super::answer::Algorithm;

/// One challenge as written: its scheme and its params, names lowercased.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offered {
    /// The scheme, as written.
    pub scheme: String,
    /// The params in order, each name lowercased and each value unquoted.
    pub params: Vec<(String, String)>,
}

impl Offered {
    /// The param `name` (lowercase), if given.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|(own, _)| own == name).map(|(_, value)| value.as_str())
    }

    /// Whether it is a Digest challenge.
    fn is_digest(&self) -> bool {
        self.scheme.eq_ignore_ascii_case("digest")
    }
}

/// What a definition pins: the algorithm and the quality of protection it answers with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pins<'p> {
    /// `algorithm`, as written.
    pub algorithm: Option<&'p str>,
    /// `qop`: `auth` or `auth-int`.
    pub qop: Option<&'p str>,
}

/// Every challenge in `headers`' `WWW-Authenticate` values, in the order sent.
pub fn offered(headers: &HeaderMap) -> Vec<Offered> {
    let values = headers.get_all(WWW_AUTHENTICATE).into_iter().filter_map(|value| value.to_str().ok());
    values.flat_map(parse).collect()
}

/// The challenges in one header value.
pub fn parse(value: &str) -> Vec<Offered> {
    let mut found: Vec<Offered> = Vec::new();
    for item in split(value) {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        let Some(pair) = param(item) else {
            found.push(scheme(item));
            continue;
        };
        if let Some(last) = found.last_mut() {
            last.params.push(pair);
        }
    }
    found
}

/// The params of a header that holds params alone, such as `Authentication-Info` (RFC 7616
/// section 3.5).
pub fn info_params(value: &str) -> Vec<(String, String)> {
    split(value).into_iter().filter_map(|item| param(item.trim())).collect()
}

/// A challenge's first item: the scheme, then its first auth-param if one follows.
fn scheme(item: &str) -> Offered {
    let (name, rest) = item.split_once([' ', '\t']).unwrap_or((item, ""));
    let params = param(rest.trim()).into_iter().collect();
    Offered { scheme: name.to_owned(), params }
}

/// `name=value`, the value a token or a quoted-string; `None` for anything else, such as a
/// scheme or a `token68` ending in `=`.
fn param(item: &str) -> Option<(String, String)> {
    let (name, value) = item.split_once('=')?;
    let (name, value) = (name.trim(), value.trim());
    if name.is_empty() || !name.bytes().all(is_tchar) {
        return None;
    }
    let value = match value.strip_prefix('"') {
        Some(quoted) => unquote(quoted)?,
        None if !value.is_empty() && value.bytes().all(is_tchar) => value.to_owned(),
        None => return None,
    };
    Some((name.to_ascii_lowercase(), value))
}

/// The text of a quoted-string after its opening quote: escapes undone, up to the closing quote.
fn unquote(quoted: &str) -> Option<String> {
    let mut text = String::with_capacity(quoted.len());
    let mut chars = quoted.chars();
    while let Some(next) = chars.next() {
        match next {
            '\\' => text.push(chars.next()?),
            '"' => return chars.as_str().trim().is_empty().then_some(text),
            other => text.push(other),
        }
    }
    None
}

/// `value` split at each comma outside a quoted-string.
fn split(value: &str) -> Vec<&str> {
    let (mut parts, mut start, mut quoted, mut escaped) = (Vec::new(), 0, false, false);
    for (at, byte) in value.bytes().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b',' if !quoted => {
                parts.push(&value[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts
}

/// RFC 9110 `tchar`.
const fn is_tchar(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~'
        )
}

/// The Digest challenge to answer among `offered`: `None` when none is Digest, and the reason
/// when none fits `pins` and this client. The first in the server's order wins; a challenge
/// with no `qop` (RFC 2069) only when no Digest challenge offers one (D1535).
pub fn choose(offered: &[Offered], pins: Pins<'_>) -> Option<Result<Challenge, String>> {
    let digest: Vec<&Offered> = offered.iter().filter(|offer| offer.is_digest()).collect();
    if digest.is_empty() {
        return None;
    }
    let legacy_allowed = digest.iter().all(|offer| offer.param("qop").is_none());
    let chosen = digest.iter().find_map(|offer| answerable(offer, pins, legacy_allowed));
    Some(chosen.ok_or_else(|| refusal(&digest, pins)))
}

/// `offer` as the challenge answered, when it is well formed and fits `pins`.
fn answerable(offer: &Offered, pins: Pins<'_>, legacy_allowed: bool) -> Option<Challenge> {
    let (realm, nonce) = (offer.param("realm")?, offer.param("nonce")?);
    let algorithm = Algorithm::parse(offer.param("algorithm").unwrap_or("MD5"))?;
    if pins.algorithm.is_some_and(|pinned| Algorithm::parse(pinned) != Some(algorithm)) {
        return None;
    }
    let qop = match offer.param("qop") {
        Some(offered) => Some(quality(offered, pins.qop)?),
        None if legacy_allowed && pins.qop.is_none() && !algorithm.session => None,
        None => return None,
    };
    let mut challenge = Challenge::new(realm, nonce, algorithm.name());
    challenge.opaque = offer.param("opaque").map(str::to_owned);
    challenge.qop = qop.map(str::to_owned);
    challenge.stale = offer.param("stale").is_some_and(|stale| stale.eq_ignore_ascii_case("true"));
    challenge.userhash = offer.param("userhash").is_some_and(|hashed| hashed.eq_ignore_ascii_case("true"));
    Some(challenge)
}

/// The quality of protection answered from the `qop` list `offered`: the pinned one, else
/// `auth`, else `auth-int`.
fn quality<'q>(offered: &str, pinned: Option<&'q str>) -> Option<&'q str> {
    let has = |wanted: &str| offered.split(',').any(|qop| qop.trim().eq_ignore_ascii_case(wanted));
    pinned.map_or_else(|| ["auth", "auth-int"].into_iter().find(|qop| has(qop)), |pinned| has(pinned).then_some(pinned))
}

/// What the server offers, for the error: each challenge's algorithm and qop, never a nonce.
fn refusal(digest: &[&Offered], pins: Pins<'_>) -> String {
    let each = digest.iter().map(|offer| {
        let algorithm = offer.param("algorithm").unwrap_or("MD5");
        offer
            .param("qop")
            .map_or_else(|| format!("{algorithm} with no qop"), |qop| format!("{algorithm} with qop {qop}"))
    });
    let offers = each.collect::<Vec<_>>().join("; ");
    let pinned =
        [pins.algorithm.map(|value| format!("`algorithm: {value}`")), pins.qop.map(|value| format!("`qop: {value}`"))];
    let pinned: Vec<String> = pinned.into_iter().flatten().collect();
    if pinned.is_empty() {
        return format!("the server offers Digest {offers}, none of which vc answers");
    }
    format!("the server offers Digest {offers}, none of which fits {}", pinned.join(" and "))
}

#[cfg(test)]
#[path = "challenge_tests.rs"]
mod tests;
