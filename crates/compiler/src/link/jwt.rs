//! The JWT settings the config's auths write (D771–D778): a `jwt` or `oauth2JwtBearer` auth
//! without a key it needs, `claims.iss` included (V1005), a `clientAssertion` beside a
//! `clientSecret` (V2318), and `alg` written in `headers` (V2213). The signing keys written as text are listed for V4015 and
//! masked in every excerpt; the HS* ones shorter than their hash are listed for V3210.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_parser::{Entry, Node};

use super::auth_keys::missing;
use super::project::{self, Project, Source};
use super::protocol_keys::remove_fix;
use super::tls::written_text;

/// The auth type that posts a signed JWT as its grant.
const BEARER: &str = "oauth2JwtBearer";

/// The block that signs a JWT to authenticate an `oauth2*` client.
const ASSERTION: &str = "clientAssertion";

/// The keys each JWT auth type needs, with what to add; `claims.iss` is checked apart. They
/// join `vc_model::AUTH_NEEDS` with the providers, which `vc new auth` asks for.
const NEEDS: [(&str, &[Need]); 2] = [("jwt", &[ALG, KEY]), (BEARER, &[TOKEN_URL, ALG, KEY])];

/// A key an auth type needs, with the help that says what to add.
type Need = (&'static str, &'static str);

const ALG: Need = ("alg", "add `alg:` with the signing algorithm, such as `RS256`");
const KEY: Need = ("key", "add `key:`; a signing key is read as `${secret.PARTNER_SIGNING_KEY}`");
const TOKEN_URL: Need = ("tokenUrl", "add `tokenUrl:` with the token endpoint's URL");

/// Each HS* algorithm with the size of its hash in bytes, the least key it takes (RFC 7518
/// section 3.2).
const HMAC: [(&str, usize); 3] = [("HS256", 32), ("HS384", 48), ("HS512", 64)];

/// A literal HS* key shorter than its hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortSecret<'n> {
    /// The `key` entry.
    pub entry: &'n Entry,
    /// Its algorithm, `HS256`.
    pub alg: &'static str,
    /// The key's length in bytes.
    pub length: usize,
    /// The least the algorithm takes: its hash's size in bytes.
    pub least: usize,
}

/// Every config auth against the JWT rules.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let Some(config) = project.config() else { return Diagnostics::new() };
    let auths = project::list(config.root, "auth");
    let mut diagnostics: Diagnostics = auths.iter().flat_map(needed).collect();
    diagnostics.extend(auths.iter().filter_map(bearer_issuer));
    diagnostics.extend(auths.iter().filter_map(both_client_auths));
    diagnostics.extend(signers(auths).filter_map(|signer| header_alg(config, signer)));
    diagnostics
}

/// Each signing `key` written as text that is not empty: an auth's own, whatever its `type`
/// says, so a mistyped `type` does not unmask it, and each `clientAssertion`'s.
pub fn literal_keys(root: &Node) -> Vec<&Entry> {
    let keys = signers(project::list(root, "auth")).filter_map(|signer| signer.entry("key"));
    keys.filter(|entry| written_text(entry).is_some_and(|text| !text.is_empty())).collect()
}

/// Each auth's `clientSecret` written as text that is not empty: masked like a key, though
/// not reported, since an `oauth2*` client authenticates with it (D779).
pub fn client_secrets(root: &Node) -> Vec<&Entry> {
    let secrets = project::list(root, "auth").iter().filter_map(|auth| auth.entry("clientSecret"));
    secrets.filter(|entry| written_text(entry).is_some_and(|text| !text.is_empty())).collect()
}

/// Each HS* key written as text that is shorter than its algorithm's hash. A JWK is left out:
/// its secret is the decoded `k`, which the run measures.
pub fn short_secrets(root: &Node) -> Vec<ShortSecret<'_>> {
    signers(project::list(root, "auth")).filter_map(short_secret).collect()
}

/// The nodes that sign a JWT: each auth, and each auth's `clientAssertion`.
fn signers(auths: &[Node]) -> impl Iterator<Item = &Node> {
    auths.iter().flat_map(|auth| std::iter::once(auth).chain(auth.get(ASSERTION)))
}

/// V1005 at the `type` of a JWT auth for each key it needs and leaves out.
fn needed(auth: &Node) -> Vec<Diagnostic> {
    let Some(kind) = auth.get("type") else { return Vec::new() };
    let Some((name, needs)) = NEEDS.iter().find(|(name, _)| kind.as_str() == Some(name)) else { return Vec::new() };
    let left = needs.iter().filter(|(key, _)| auth.get(key).is_none());
    left.map(|(key, help)| missing(kind, (name, key), Some(help))).collect()
}

/// V2318 at `clientSecret` when `auth` also has a `clientAssertion`; the secret is masked.
fn both_client_auths(auth: &Node) -> Option<Diagnostic> {
    auth.entry(ASSERTION)?;
    let secret = auth.entry("clientSecret")?;
    let diagnostic = Diagnostic::new(Code::V2318, secret.key_span, "`clientSecret` and `clientAssertion` are both set")
        .label("the client authenticates one way")
        .help("remove `clientSecret`: with `clientAssertion`, the client signs a JWT instead");
    Some(diagnostic)
}

/// V1005 at the `type` of an `oauth2JwtBearer` auth whose `claims` have no `iss`.
fn bearer_issuer(auth: &Node) -> Option<Diagnostic> {
    let kind = auth.get("type").filter(|kind| kind.as_str() == Some(BEARER))?;
    if auth.get("claims").and_then(|claims| claims.get("iss")).is_some() {
        return None;
    }
    let diagnostic = Diagnostic::new(Code::V1005, kind.span, format!("a `{BEARER}` auth needs `claims.iss`"))
        .label("`claims.iss` is missing")
        .help("add `iss:` under `claims:`, the issuer the token endpoint knows, such as a service account's email");
    Some(diagnostic)
}

/// V2213 at an `alg` written in `signer`'s `headers`, with the fix that drops it.
fn header_alg(source: &Source<'_>, signer: &Node) -> Option<Diagnostic> {
    let entry = signer.get("headers")?.entry("alg")?;
    let diagnostic = Diagnostic::new(Code::V2213, entry.key_span, "`alg` does not apply to `headers`")
        .label("the header's `alg` is always the signing `alg`")
        .help("take it out; the algorithm is written as `alg:` beside `key:`");
    Some(remove_fix(diagnostic, source, entry))
}

/// `signer`'s `key` when its `alg` is an HS* one and the key is text shorter than the hash.
fn short_secret(signer: &Node) -> Option<ShortSecret<'_>> {
    let alg = project::text(signer, "alg")?;
    let &(alg, least) = HMAC.iter().find(|(name, _)| *name == alg)?;
    let entry = signer.entry("key")?;
    let text = written_text(entry)?;
    let length = text.replace("$${", "${").len();
    (!text.trim_start().starts_with('{') && length < least).then_some(ShortSecret { entry, alg, length, least })
}

#[cfg(test)]
#[path = "jwt_tests.rs"]
mod tests;
