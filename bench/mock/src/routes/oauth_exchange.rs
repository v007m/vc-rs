//! The token exchange grant on `/oauth/token` (RFC 8693): an access token the mock issued is
//! traded for a new one, with an actor token beside it when it too was issued here. Any client,
//! or none, may ask.

use std::collections::BTreeMap;

use crate::error::MockError;
use crate::store::Store;

type Fields = BTreeMap<String, String>;

/// The grant type.
pub const GRANT: &str = "urn:ietf:params:oauth:grant-type:token-exchange";

/// The only token type the mock takes for either party.
const ACCESS_TOKEN: &str = "urn:ietf:params:oauth:token-type:access_token";

/// Whether `fields` ask for a token exchange, which names no client.
pub fn asked(fields: &Fields) -> bool {
    fields.get("grant_type").is_some_and(|grant| grant == GRANT)
}

/// The exchange: `Ok(false)` (a token, no refresh token) when the subject, and the actor when
/// there is one, are access tokens the mock issued; else the OAuth error code.
pub async fn grant(store: &Store, fields: &Fields) -> Result<Result<bool, &'static str>, MockError> {
    let field = |name: &str| fields.get(name).map(String::as_str);
    let typed = |token: &str, kind: &str| field(token).is_none() || field(kind) == Some(ACCESS_TOKEN);
    if field("subject_token").is_none() || !typed("subject_token", "subject_token_type") {
        return Ok(Err("invalid_request"));
    }
    if !typed("actor_token", "actor_token_type") {
        return Ok(Err("invalid_request"));
    }
    let tokens: Vec<String> =
        ["subject_token", "actor_token"].iter().filter_map(|name| field(name)).map(str::to_owned).collect();
    let valid = store.call(move |state| tokens.iter().all(|token| state.sessions.is_valid(token))).await?;
    Ok(if valid { Ok(false) } else { Err("invalid_grant") })
}
