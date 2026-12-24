//! `ANY /digest/{algorithm}/{qop}`: HTTP Digest (RFC 7616) checked server side, so an
//! end-to-end test proves what `digest` sends. Written apart from the adapter, from the RFC, so
//! the two do not share a mistake.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use axum::body::{self, Bytes};
use axum::extract::{Path, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing};
use md5::Md5;
use serde_json::json;
use sha2::{Digest, Sha256, Sha512_256};

use crate::state::Use;
use crate::store::Store;

/// The one user the route knows.
const USER: (&str, &str) = ("ada", "lovelace");
const REALM: &str = "vc-mock";
const OPAQUE: &str = "0paque";
const BODY_LIMIT: usize = 1024 * 1024;
const ALGORITHMS: [&str; 6] = ["MD5", "MD5-sess", "SHA-256", "SHA-256-sess", "SHA-512-256", "SHA-512-256-sess"];
const QOPS: [&str; 3] = ["auth", "auth-int", "none"];

type Fields = BTreeMap<String, String>;

/// The path's algorithm and qop, and the query.
type Addressed = (Path<(String, String)>, Query<Fields>);

/// `ANY /digest/{algorithm}/{qop}` (`qop` is `auth`, `auth-int` or `none` for the RFC 2069
/// form) answers 401 with a challenge until it gets a right answer from `ada`/`lovelace`, then
/// 200 with `{user, nc, qop}`. `?uses=n` makes a nonce stale after n answers, `?next=1` sends a
/// `nextnonce`, and `?offer=SHA-256,MD5` offers those algorithms, in order, in place of the path's.
pub fn routes(store: &Store) -> Router {
    Router::new().route("/digest/{algorithm}/{qop}", routing::any(digest)).with_state(store.clone())
}

/// What a request asks of the route: the path's algorithm and qop and the query.
struct Asked {
    algorithm: String,
    qop: String,
    query: Fields,
}

impl Asked {
    /// The algorithms challenges offer.
    fn offered(&self) -> Vec<&str> {
        self.query.get("offer").map_or_else(|| vec![self.algorithm.as_str()], |offer| offer.split(',').collect())
    }

    /// The qop challenges offer and answers must name; none in the RFC 2069 form.
    fn qop(&self) -> Option<&str> {
        (self.qop != "none").then_some(self.qop.as_str())
    }

    fn number(&self, name: &str) -> Option<u64> {
        self.query.get(name).and_then(|value| value.parse().ok())
    }
}

async fn digest(
    State(store): State<Store>,
    (Path((algorithm, qop)), Query(query)): Addressed,
    request: Request,
) -> Response {
    if !ALGORITHMS.contains(&algorithm.as_str()) || !QOPS.contains(&qop.as_str()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let asked = Asked { algorithm, qop, query };
    let (parts, body) = request.into_parts();
    let Ok(body) = body::to_bytes(body, BODY_LIMIT).await else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(answer) = answer(&parts.headers) else { return challenge(&store, &asked, false) };
    if !holds(&asked, (&parts, &body), &answer) {
        return challenge(&store, &asked, false);
    }
    take(&store, &asked, answer).await
}

/// Takes the right answer's nonce use: 200, or a new challenge when the nonce is stale, unknown
/// or replayed.
async fn take(store: &Store, asked: &Asked, answer: Fields) -> Response {
    let nonce = answer.get("nonce").cloned().unwrap_or_default();
    let count = answer.get("nc").and_then(|nc| u64::from_str_radix(nc, 16).ok());
    let limit = asked.number("uses");
    match store.call(move |state| state.nonces.answer(&nonce, count, limit)).await {
        Ok(Use::Fresh) => {}
        Ok(found) => return challenge(store, asked, found == Use::Stale),
        Err(error) => return error.into_response(),
    }
    let mut response = Json(json!({ "user": USER.0, "nc": count, "qop": asked.qop() })).into_response();
    if asked.number("next") == Some(1) {
        let next = issue(store);
        let info = format!("nextnonce=\"{next}\"");
        response
            .headers_mut()
            .insert("authentication-info", HeaderValue::try_from(info).unwrap_or(HeaderValue::from_static("")));
    }
    response
}

/// 401 with one challenge per offered algorithm, all on one new nonce.
fn challenge(store: &Store, asked: &Asked, stale: bool) -> Response {
    let nonce = issue(store);
    let qop = asked.qop().map(|qop| format!(", qop=\"{qop}\"")).unwrap_or_default();
    let stale = if stale { ", stale=true" } else { "" };
    let mut response = StatusCode::UNAUTHORIZED.into_response();
    for algorithm in asked.offered() {
        let value = format!(
            "Digest realm=\"{REALM}\", nonce=\"{nonce}\", algorithm={algorithm}{qop}, opaque=\"{OPAQUE}\"{stale}"
        );
        if let Ok(value) = HeaderValue::try_from(value) {
            response.headers_mut().append(header::WWW_AUTHENTICATE, value);
        }
    }
    response
}

fn issue(store: &Store) -> String {
    let nonce = format!("mock-nonce-{}", store.ticket());
    let issued = nonce.clone();
    store.tell(move |state| state.nonces.issue(issued));
    nonce
}

/// The params of an `authorization: Digest …` header.
fn answer(headers: &HeaderMap) -> Option<Fields> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Digest ")?;
    let mut fields = Fields::new();
    let mut rest = value.trim();
    while let Some((name, after)) = rest.split_once('=') {
        let (value, after) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => after.split_once(',').unwrap_or((after, "")),
        };
        fields.insert(name.trim().to_ascii_lowercase(), value.to_owned());
        rest = after.trim_start_matches([',', ' ']);
    }
    Some(fields)
}

/// Whether `answer` is right for the request: the user, realm, opaque, target, offered
/// algorithm and qop, and the response.
fn holds(asked: &Asked, request: (&Parts, &Bytes), answer: &Fields) -> bool {
    let field = |name: &str| answer.get(name).map(String::as_str);
    let target = request.0.uri.path_and_query().map_or("/", |target| target.as_str());
    let algorithm = field("algorithm").unwrap_or("MD5");
    let fits = field("username") == Some(USER.0)
        && field("realm") == Some(REALM)
        && field("opaque") == Some(OPAQUE)
        && field("uri") == Some(target)
        && field("qop") == asked.qop()
        && asked.offered().iter().any(|offer| offer.eq_ignore_ascii_case(algorithm));
    fits && expected(request.0.method.as_str(), request.1, answer)
        .is_some_and(|right| field("response") == Some(&right))
}

/// The response a right answer carries, from RFC 7616 section 3.4.
pub fn expected(method: &str, body: &[u8], answer: &Fields) -> Option<String> {
    let field = |name: &str| answer.get(name).map(String::as_str);
    let algorithm = field("algorithm").unwrap_or("MD5");
    let h = |text: String| hash(algorithm, text.as_bytes());
    let (nonce, cnonce, uri) = (field("nonce")?, field("cnonce").unwrap_or_default(), field("uri")?);
    let mut ha1 = h(format!("{}:{REALM}:{}", USER.0, USER.1));
    if algorithm.to_ascii_lowercase().ends_with("-sess") {
        ha1 = h(format!("{ha1}:{nonce}:{cnonce}"));
    }
    let ha2 = match field("qop") {
        Some("auth-int") => h(format!("{method}:{uri}:{}", hash(algorithm, body))),
        _ => h(format!("{method}:{uri}")),
    };
    Some(match field("qop") {
        Some(qop) => h(format!("{ha1}:{nonce}:{}:{cnonce}:{qop}:{ha2}", field("nc")?)),
        None => h(format!("{ha1}:{nonce}:{ha2}")),
    })
}

/// `data` hashed with `algorithm`'s function, as lowercase hex.
fn hash(algorithm: &str, data: &[u8]) -> String {
    let base = algorithm.to_ascii_uppercase();
    let bytes = match base.trim_end_matches("-SESS") {
        "SHA-256" => Sha256::digest(data).to_vec(),
        "SHA-512-256" => Sha512_256::digest(data).to_vec(),
        _ => Md5::digest(data).to_vec(),
    };
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;
