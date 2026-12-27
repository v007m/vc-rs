//! The Scratch Pad's secrets (D1688, D1704): `ListScratchpadSecrets`, `SetSecret` and
//! `RemoveSecrets`, thin adapters over the engine. Values go in and never come back.

use std::sync::Arc;

use vc_contracts::engine::v1 as wire;
use vc_engine::ScratchSecret;

use crate::ConnectError;
use crate::engine_api::{EngineApi, Rpcs};

/// Adds the Scratch Pad's secret RPCs.
pub fn register(rpcs: Rpcs) -> Rpcs {
    rpcs.unary("ListScratchpadSecrets", list_secrets)
        .unary("SetSecret", set_secret)
        .unary("RemoveSecrets", remove_secrets)
}

async fn list_secrets(
    api: Arc<EngineApi>,
    _: wire::ListScratchpadSecretsRequest,
) -> Result<wire::ListScratchpadSecretsResponse, ConnectError> {
    let (secrets, lifetime) =
        api.blocking(|engine| Ok((engine.scratchpad_secrets()?, engine.scratchpad_secrets_lifetime()))).await?;
    let lifetime = lifetime.unwrap_or_default().to_owned();
    Ok(wire::ListScratchpadSecretsResponse { secrets: secrets.into_iter().map(wired).collect(), lifetime })
}

async fn set_secret(
    api: Arc<EngineApi>,
    request: wire::SetSecretRequest,
) -> Result<wire::SetSecretResponse, ConnectError> {
    let wire::SetSecretRequest { name, value } = request;
    api.blocking(move |engine| engine.set_scratchpad_secret(&name, value)).await?;
    Ok(wire::SetSecretResponse {})
}

async fn remove_secrets(
    api: Arc<EngineApi>,
    request: wire::RemoveSecretsRequest,
) -> Result<wire::RemoveSecretsResponse, ConnectError> {
    let removed = api
        .blocking(move |engine| {
            let names = if request.all { every(engine)? } else { request.names };
            engine.remove_scratchpad_secrets(&names)
        })
        .await?;
    Ok(wire::RemoveSecretsResponse { removed: removed.removed, kept: removed.kept })
}

fn every(engine: &vc_engine::Engine) -> Result<Vec<String>, vc_engine::EngineError> {
    Ok(engine.scratchpad_secrets()?.into_iter().map(|secret| secret.name).collect())
}

fn wired(secret: ScratchSecret) -> wire::ScratchpadSecret {
    wire::ScratchpadSecret { name: secret.name, stored: secret.stored }
}

#[cfg(test)]
#[path = "secret_rpcs_tests.rs"]
mod tests;
