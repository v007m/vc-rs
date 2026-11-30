//! The signing keys a `jwt` or `oauth2JwtBearer` auth, or a `clientAssertion`, writes as text
//! (D778): V4015 for each, since the key sits in git with the config, and V3210 for an HS* one
//! shorter than its hash (RFC 7518 section 3.2). Neither message quotes the key, and compiling
//! masks its value in every excerpt.

use vc_diagnostics::{Code, Diagnostic};
use vc_parser::Entry;

use super::tls_literals::written_secret;
use super::{Lint, LintCx};
use crate::link::{self, ShortSecret};

/// Reports each signing key written as text in the config's auths.
pub struct JwtKeys;

impl Lint for JwtKeys {
    fn code(&self) -> Code {
        Code::V4015
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let Some(config) = cx.project.config() else { return Vec::new() };
        link::jwt_keys(config.root).into_iter().map(|entry| self.literal(entry)).collect()
    }
}

impl JwtKeys {
    fn literal(&self, entry: &Entry) -> Diagnostic {
        written_secret(self.code(), entry, "a signing key")
    }
}

/// Reports each HS* key written as text that is shorter than its hash.
pub struct ShortHmacKeys;

impl Lint for ShortHmacKeys {
    fn code(&self) -> Code {
        Code::V3210
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let Some(config) = cx.project.config() else { return Vec::new() };
        link::hmac_short_secrets(config.root).into_iter().map(|short| self.short(short)).collect()
    }
}

impl ShortHmacKeys {
    fn short(&self, ShortSecret { entry, alg, length, least }: ShortSecret<'_>) -> Diagnostic {
        let bytes = if length == 1 { "byte" } else { "bytes" };
        Diagnostic::new(
            self.code(),
            entry.key_span,
            format!("the `{alg}` key is {length} {bytes}, shorter than its hash"),
        )
        .label(format!("an `{alg}` key needs at least {least} bytes"))
        .help(format!(
            "use a random secret of {least} bytes or more, such as `openssl rand -base64 {least}`, read from `.env`"
        ))
    }
}
