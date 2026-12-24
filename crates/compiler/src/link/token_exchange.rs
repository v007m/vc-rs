//! The token exchange settings the config's auths write (D1542, D1546): an
//! `oauth2TokenExchange` auth with neither `subjectToken` nor `subjectAuth` (V1005), a token
//! beside the auth that gives it (V2214), `actorTokenType` with no actor (V2211), and a token type
//! that is neither a short name nor a URI (V2302). A value with a `${…}` in it is left to the run.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_parser::Node;

use super::project::{self, Project};
use super::tls::written_text;
use crate::shapes::article;

/// The auth type that exchanges a token.
const EXCHANGE: &str = "oauth2TokenExchange";

/// The short names of the token types (RFC 8693 section 3).
const TOKEN_TYPES: [&str; 6] = ["accessToken", "refreshToken", "idToken", "jwt", "saml1", "saml2"];

/// The keys that name a token type.
const TYPE_KEYS: [&str; 3] = ["subjectTokenType", "actorTokenType", "requestedTokenType"];

/// Each party's token, written as a value or taken from another auth.
const PARTIES: [(&str, &str); 2] = [("subjectToken", "subjectAuth"), ("actorToken", "actorAuth")];

/// Every config auth against the token exchange rules.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let Some(config) = project.config() else { return Diagnostics::new() };
    let mut diagnostics = Diagnostics::new();
    for auth in project::list(config.root, "auth") {
        diagnostics.extend(no_subject(auth));
        diagnostics.extend(PARTIES.iter().filter_map(|party| both(auth, *party)));
        diagnostics.extend(lone_actor_type(auth));
        diagnostics.extend(TYPE_KEYS.iter().filter_map(|key| unknown_type(auth, key)));
    }
    diagnostics
}

/// V1005 at the `type` of an `oauth2TokenExchange` auth with no subject token.
fn no_subject(auth: &Node) -> Option<Diagnostic> {
    let kind = auth.get("type").filter(|kind| kind.as_str() == Some(EXCHANGE))?;
    if auth.get("subjectToken").is_some() || auth.get("subjectAuth").is_some() {
        return None;
    }
    let message = format!("{} auth needs `subjectToken` or `subjectAuth`", article(&format!("`{EXCHANGE}`")));
    let diagnostic = Diagnostic::new(Code::V1005, kind.span, message).label("there is no token to exchange").help(
        "add `subjectToken: ${var.userToken}`, or `subjectAuth:` with the ID of the auth whose token is exchanged",
    );
    Some(diagnostic)
}

/// V2214 at the auth key when the token of the same party is written too.
fn both(auth: &Node, (token, source): (&str, &str)) -> Option<Diagnostic> {
    auth.get(token)?;
    let entry = auth.entry(source)?;
    let message = format!("`{token}` and `{source}` exclude each other");
    let diagnostic = Diagnostic::new(Code::V2214, entry.key_span, message)
        .label("the token comes one way")
        .help(format!("keep `{token}` for a token from a var, or `{source}` for the token another auth gets"));
    Some(diagnostic)
}

/// V2211 at `actorTokenType` when there is no actor.
fn lone_actor_type(auth: &Node) -> Option<Diagnostic> {
    let entry = auth.entry("actorTokenType")?;
    if auth.get("actorToken").is_some() || auth.get("actorAuth").is_some() {
        return None;
    }
    let diagnostic = Diagnostic::new(Code::V2211, entry.key_span, "`actorTokenType` needs `actorToken` or `actorAuth`")
        .label("there is no actor token to type")
        .help("add `actorToken:` or `actorAuth:`, or remove `actorTokenType`");
    Some(diagnostic)
}

/// V2302 at a token type written as text that is no short name and holds no `:`.
fn unknown_type(auth: &Node, key: &str) -> Option<Diagnostic> {
    let entry = auth.entry(key)?;
    let text = written_text(entry)?;
    if TOKEN_TYPES.contains(&text) || text.contains(':') {
        return None;
    }
    let names = TOKEN_TYPES.map(|name| format!("`{name}`")).join(", ");
    let diagnostic = Diagnostic::new(Code::V2302, entry.value.span, format!("`{text}` is not a token type"))
        .label("not a known token type")
        .help(format!("write one of {names}, or a URI such as `urn:ietf:params:oauth:token-type:access_token`"));
    Some(diagnostic)
}

#[cfg(test)]
#[path = "token_exchange_tests.rs"]
mod tests;
