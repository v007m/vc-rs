//! `oauth2TokenExchange`: the token exchange grant (RFC 8693). The subject and actor tokens
//! are settings: written as vars, or put there by the executor from another auth's
//! credentials (D1542–D1544).

use async_trait::async_trait;
use serde_json::Value;
use vc_interfaces::{AuthError, AuthProvider, AuthRequest, Credentials, Secret};

use crate::token::{TokenEndpoint, required, scopes};

/// The grant type (RFC 8693 section 2.1).
const GRANT: &str = "urn:ietf:params:oauth:grant-type:token-exchange";

/// The short token type names and the URNs they stand for (section 3).
const TOKEN_TYPES: [(&str, &str); 6] = [
    ("accessToken", "urn:ietf:params:oauth:token-type:access_token"),
    ("refreshToken", "urn:ietf:params:oauth:token-type:refresh_token"),
    ("idToken", "urn:ietf:params:oauth:token-type:id_token"),
    ("jwt", "urn:ietf:params:oauth:token-type:jwt"),
    ("saml1", "urn:ietf:params:oauth:token-type:saml1"),
    ("saml2", "urn:ietf:params:oauth:token-type:saml2"),
];

/// One party to the exchange: the settings that hold its token and that token's type, and
/// the form fields they go in.
struct Party {
    token: &'static str,
    kind: &'static str,
    token_field: &'static str,
    kind_field: &'static str,
}

/// The subject, then the actor.
const PARTIES: [Party; 2] = [
    Party {
        token: "subjectToken",
        kind: "subjectTokenType",
        token_field: "subject_token",
        kind_field: "subject_token_type",
    },
    Party { token: "actorToken", kind: "actorTokenType", token_field: "actor_token", kind_field: "actor_token_type" },
];

/// A grant's form fields, owned.
type Form = Vec<(&'static str, String)>;

/// The `oauth2TokenExchange` type: it may name no client at all (D1543).
pub struct TokenExchange(pub(crate) TokenEndpoint);

/// The URN of the token type the setting `key` names: a short name's, or a URI as written.
fn token_type(request: &AuthRequest, (key, name): (&str, &str)) -> Result<String, AuthError> {
    if name.contains(':') {
        return Ok(name.to_owned());
    }
    let names = TOKEN_TYPES.iter().map(|(short, _)| *short).collect::<Vec<_>>().join(", ");
    let unknown = || AuthError::Missing { auth: request.auth.clone(), key: format!("{key}: one of {names} or a URI") };
    TOKEN_TYPES.iter().find(|(short, _)| *short == name).map(|(_, urn)| (*urn).to_owned()).ok_or_else(unknown)
}

/// The grant's fields, owned: each party's token and type, the requested type, each
/// `resource` and the scope. `audience` is added by the endpoint.
fn fields(request: &AuthRequest) -> Result<Form, AuthError> {
    let mut fields = vec![("grant_type", GRANT.to_owned())];
    for party in &PARTIES {
        let Some(token) = request.text(party.token) else { continue };
        let kind = request.text(party.kind).unwrap_or("accessToken");
        fields.extend([
            (party.token_field, token.to_owned()),
            (party.kind_field, token_type(request, (party.kind, kind))?),
        ]);
    }
    if !fields.iter().any(|(name, _)| *name == "subject_token") {
        required(request, "subjectToken")?;
    }
    if let Some(requested) = request.text("requestedTokenType") {
        fields.push(("requested_token_type", token_type(request, ("requestedTokenType", requested))?));
    }
    fields.extend(resources(request).map(|resource| ("resource", resource.to_owned())));
    fields.extend(scopes(request).map(|scope| ("scope", scope)));
    Ok(fields)
}

/// Each `resource`: a list, or one written alone.
fn resources(request: &AuthRequest) -> impl Iterator<Item = &str> {
    let resource = request.settings.get("resource");
    let listed = resource.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    listed.chain(resource.and_then(Value::as_str))
}

#[async_trait]
impl AuthProvider for TokenExchange {
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError> {
        let owned = fields(request)?;
        let grant: Vec<(&str, &str)> = owned.iter().map(|(name, value)| (*name, value.as_str())).collect();
        let token = self.0.token(request, &grant).await?;
        let parties = PARTIES.iter().filter_map(|party| request.text(party.token)).map(Secret::new);
        Ok(token.hiding_refresh().hiding(parties))
    }
}

#[cfg(test)]
#[path = "exchange_tests.rs"]
mod tests;
