//! The keys each built-in auth type needs ([`vc_model::AUTH_NEEDS`] and
//! [`vc_model::AUTH_OWN_NEEDS`]): a definition that leaves one out is V1005 when checked, not
//! V5114 on its first call. `mtls` needs `clientCert` (D350). A type whose credentials never go
//! stale refuses `refreshBefore` and `refreshOn` (V2213, D938).

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{auth_needs, auth_own_needs};
use vc_parser::Node;

use super::project;
use super::project::Project;
use crate::shapes::article;

/// The help for each needed key that has its own: the [`vc_model::AUTH_OWN_NEEDS`], an
/// `awsSigV4` auth's scope, a JWT's algorithm and signing key, the token endpoint, and an
/// `oauth2DeviceCode`'s device authorization endpoint.
const PLAIN_HELP: [(&str, &str); 7] = [
    ("alg", "add `alg:` with the signing algorithm, such as `RS256`"),
    ("clientCert", "add `clientCert:` with the ID of an `http.tls.clients` entry"),
    ("deviceAuthorizationUrl", "add `deviceAuthorizationUrl:` with the device authorization endpoint's URL"),
    ("key", "add `key:`; a signing key is read as `${secret.PARTNER_SIGNING_KEY}`"),
    ("region", "add `region:` with the signing region, such as `us-east-1`"),
    ("service", "add `service:` with the signing name, such as `execute-api` or `s3`"),
    ("tokenUrl", "add `tokenUrl:` with the token endpoint's URL"),
];

/// The help for a credential the provider reads.
const CREDENTIAL_HELP: &str = "a credential is written as a template such as `${secret.PARTNER_TOKEN}`";

/// Every config `auth` entry against the keys its `type` needs.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    let Some(config) = project.config() else { return diagnostics };
    for entry in project::list(config.root, "auth") {
        let Some(kind) = entry.get("type") else { continue };
        let Some(name) = kind.as_str() else { continue };
        diagnostics.extend(refresh_keys(entry, name));
        let settings = auth_needs(name).unwrap_or_default().iter().map(|key| (*key, plain_help(key)));
        let own = auth_own_needs(name).iter().map(|key| (*key, plain_help(key)));
        for (key, help) in settings.chain(own).filter(|(key, _)| entry.get(key).is_none()) {
            diagnostics.push(missing(kind, (name, key), help));
        }
    }
    diagnostics
}

/// The help for `key` when it is not a credential.
fn plain_help(key: &str) -> Option<&'static str> {
    PLAIN_HELP.iter().find(|(own, _)| *own == key).map(|(_, help)| *help)
}

/// V1005 at the entry's `type`, naming the key it needs.
fn missing(kind: &Node, (name, key): (&str, &str), help: Option<&str>) -> Diagnostic {
    let message = format!("{} auth needs `{key}`", article(&format!("`{name}`")));
    let help = help.map_or_else(|| format!("add `{key}:`; {CREDENTIAL_HELP}"), str::to_owned);
    Diagnostic::new(Code::V1005, kind.span, message).label(format!("`{key}` is missing")).help(help)
}

/// The types whose credentials are fixed or computed per request, so there is nothing to fetch
/// again: the executor reads `refreshBefore` and `refreshOn` for every other type, `plugin` too.
const NEVER_STALE: [&str; 6] = ["basic", "apiKey", "bearer", "mtls", "awsSigV4", "digest"];

/// V2213 at `refreshBefore` or `refreshOn` of an auth of a type that never refetches.
fn refresh_keys(entry: &Node, name: &str) -> Vec<Diagnostic> {
    if !NEVER_STALE.contains(&name) {
        return Vec::new();
    }
    let strays = ["refreshBefore", "refreshOn"].into_iter().filter_map(|key| entry.entry(key));
    strays
        .map(|stray| {
            let message = format!("`{}` does not apply to {} auth", stray.key, article(&format!("`{name}`")));
            Diagnostic::new(Code::V2213, stray.key_span, message)
                .label(format!("{} auth has no credentials to fetch again", article(&format!("`{name}`"))))
                .help("`refreshBefore` and `refreshOn` apply to `flow`, `jwt`, `plugin` and the `oauth2*` types")
        })
        .collect()
}

#[cfg(test)]
#[path = "auth_keys_tests.rs"]
mod tests;
