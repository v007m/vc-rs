//! Auth for a call (LLD "Auth and secrets", D106, D141, D168): which definition applies, its
//! vars and settings rendered for this call, and the stages that put its credentials on the
//! request and fetch them again when a response says they went stale.

mod cert;
mod challenge;
mod flow;
mod probe;
mod sign;
mod stage;
mod token_cache;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Map, Value};
use vc_interfaces::{AuthError, AuthProvider, AuthRequest, CertChoice, Credentials};
use vc_model::{Action, ActionId, Api, AuthDef, AuthId, AuthRef, Failure, Program, StatusPattern, VarDefs};

use super::request;
use crate::{ActionCx, Around, PipelineParts, Render, RequestStage, RetryPolicy, Saved};

use cert::def_cert;
pub use cert::{ClientCerts, cert_choice};
use challenge::ChallengeRetry;
use flow::FlowRunner;
pub use probe::{ProbedAuth, probe_auth, probe_origin};
use sign::SignStage;
use stage::{AuthStage, RefreshOn};
pub use token_cache::{AuthKey, Lease, TokenCache};

/// The setting a `flow` keeps its `apply` in; it renders after the steps, not before.
const APPLY: &str = "apply";

/// The setting a provider without steps reads its token's lifetime from, in seconds (`jwt`).
const EXPIRES_IN: &str = "expiresIn";

/// The setting whose own `expiresIn` is a lifetime too: the client's signed JWT (D777).
const ASSERTION: &str = "clientAssertion";

/// The provider a run has until the engine gives it one: it knows no auth type.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct NoAuth;

#[async_trait]
impl AuthProvider for NoAuth {
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError> {
        Err(AuthError::Unknown { kind: request.kind.clone() })
    }
}

/// The auth of one call, ready to become pipeline stages.
pub struct Prepared {
    key: AuthKey,
    request: AuthRequest,
    refresh_before: Duration,
    refresh_on: Vec<StatusPattern>,
    /// The auths whose tokens go in settings, by setting (`subjectToken`, `actorToken`).
    sources: Vec<(String, Self)>,
}

/// The auth `call` uses in a run sharing `cx`, if any, with its vars and settings rendered.
///
/// # Errors
///
/// A V5111 [`Failure`] when the definition's vars or settings do not render.
pub fn prepare(
    cx: &Arc<ActionCx>,
    render: &mut Render<'_>,
    call: (&Api, &Action),
) -> Result<Option<Prepared>, Failure> {
    let program = render.program();
    let Some(used) = chosen(program, call) else { return Ok(None) };
    let client_cert = cert_choice(program, cx.client_certs(), call)?;
    prepared(cx, render, (used, client_cert)).map(Some)
}

/// The definition `def` used with `vars`, its settings rendered, and each auth it takes a token
/// from prepared the same way, under its own key. Its own key hashes theirs too (D1544).
fn prepared(
    cx: &Arc<ActionCx>,
    render: &mut Render<'_>,
    ((def, vars), client_cert): ((&AuthDef, &VarDefs), CertChoice),
) -> Result<Prepared, Failure> {
    let program = render.program();
    let given = Arc::new(given(render, def, vars)?);
    let settings = settings(render, def, &given)?;
    let mut sources = Vec::new();
    for (setting, source) in &def.token_from {
        let Some(used) = used(program, source) else { continue };
        let cert = def_cert(program, cx.client_certs(), used.0)?;
        sources.push((setting.clone(), prepared(cx, render, (used, cert))?));
    }
    let name = program.str(def.id.sym()).unwrap_or_default();
    let key = cx.tokens.key(name, &Value::Object(Saved::clone(&given)), &Value::Object(settings.clone()));
    let key = sources.iter().fold(key, |key, (_, source)| cx.tokens.joined(key, source.key));
    let mut auth = AuthRequest::new(name, def.kind.clone(), settings).with_client_cert(client_cert);
    if !def.requests.is_empty() {
        auth = auth.with_flow(Arc::new(FlowRunner::new(Arc::clone(cx), def, given)));
    }
    let (refresh_before, refresh_on) = (def.refresh_before.get(), def.refresh_on.clone());
    Ok(Prepared { key, request: auth, refresh_before, refresh_on, sources })
}

/// `parts` with `prepared` put in: the auth stage, the sign stage when the type signs
/// requests (D434), and a retry that fetches the credentials again once when a response has a
/// `refreshOn` status, sharing one [`Lease`]; for a signing type, wrapped in the challenge
/// handshake (D1533).
#[must_use]
pub fn added(parts: PipelineParts, cx: &ActionCx, prepared: Option<Prepared>) -> PipelineParts {
    let Some(prepared) = prepared else { return parts };
    let signs = cx.auth.signs(&prepared.request);
    let (tokens, lease) = (Arc::clone(&cx.tokens), Arc::new(Lease::new(prepared.key)));
    let retry: Arc<dyn RetryPolicy> =
        Arc::new(RefreshOn::new(parts.retry, (Arc::clone(&tokens), Arc::clone(&lease)), prepared.refresh_on.clone()));
    let retry: Arc<dyn RetryPolicy> =
        if signs { Arc::new(ChallengeRetry::new(retry, (Arc::clone(&tokens), Arc::clone(&lease)))) } else { retry };
    let stage = AuthStage::new(prepared, (tokens, lease), (Arc::clone(&cx.auth), Arc::clone(&cx.redactor)));
    let stage = Arc::new(stage);
    let sign: Arc<dyn RequestStage> =
        if signs { Arc::new(SignStage::new(Arc::clone(&stage), parts.clock.clone())) } else { parts.sign };
    PipelineParts { retry, auth: stage, sign, ..parts }
}

/// The steps of the `flow` the call uses, so the start-up check and the agent policy's gate
/// reach them.
#[must_use]
pub fn steps(program: &Program, call: (&Api, &Action)) -> Vec<ActionId> {
    chosen(program, call).map(|(def, _)| def.requests.clone()).unwrap_or_default()
}

/// The auth a call uses: its action's own, else its api's, else its group's; `None` without one.
#[must_use]
pub fn chosen_auth(program: &Program, call: (&Api, &Action)) -> Option<AuthId> {
    chosen(program, call).map(|(def, _)| def.id)
}

/// The definition the call uses and the vars its use site passes: the first of the action's,
/// the api's and the api file's `auth` that does not inherit.
fn chosen<'p>(program: &'p Program, (api, action): (&'p Api, &'p Action)) -> Option<(&'p AuthDef, &'p VarDefs)> {
    let group = program.api_groups.get(&api.group).map(|group| &group.auth);
    let mut refs = [action.auth.as_ref(), Some(&api.auth), group].into_iter().flatten();
    used(program, refs.find(|auth| !matches!(auth, AuthRef::Inherit))?)
}

/// The definition `auth` uses and the vars it passes; `None` for `none` or `inherit`.
fn used<'p>(program: &'p Program, auth: &'p AuthRef) -> Option<(&'p AuthDef, &'p VarDefs)> {
    let AuthRef::Use { id, vars } = auth else { return None };
    Some((program.auth.get(id)?, vars))
}

/// The use site's vars, rendered where the call renders with each other found first and the
/// definition's vars found last, and the definition's other vars, which find the use site's
/// and each other first.
fn given(render: &mut Render<'_>, def: &AuthDef, vars: &VarDefs) -> Result<Saved, Failure> {
    let (values, program) = (render.values(), render.program());
    let (site, defaults) = (Arc::new(values.layer(program, vars)), Arc::new(values.layer(program, &def.vars)));
    let named = sorted(site.keys());
    let at_site = Around { vars: Arc::clone(&site), fallback: Arc::clone(&defaults), ..Around::default() };
    let (passed, mut drawn) = render.scoped(at_site, |render| read(render, &named));
    let passed = passed?;
    drawn.extend(Saved::clone(&passed));
    let own = sorted(defaults.keys().filter(|name| !site.contains_key(*name)));
    let at_definition = Around { vars: Arc::clone(&defaults), given: Arc::new(drawn), ..Around::default() };
    let (given, _) = render.scoped(at_definition, |render| read(render, &own));
    let mut given = given?;
    given.extend(passed);
    Ok(given)
}

fn sorted<'d>(names: impl Iterator<Item = &'d String>) -> Vec<&'d String> {
    let mut names: Vec<_> = names.collect();
    names.sort_unstable();
    names
}

/// The value of each `var.<name>` of `names`.
fn read(render: &Render<'_>, names: &[&String]) -> Result<Saved, Failure> {
    names.iter().map(|name| Ok(((*name).clone(), render.var_value(name).map_err(request::failed)?))).collect()
}

/// The definition's settings, rendered with its vars found first.
fn settings(render: &mut Render<'_>, def: &AuthDef, given: &Arc<Saved>) -> Result<Map<String, Value>, Failure> {
    let kept = def.settings.iter().filter(|(key, _)| key.as_str() != APPLY);
    let around = Around { given: Arc::clone(given), ..Around::default() };
    let (settings, _) = render.scoped(around, |render| {
        let mut settings: Map<String, Value> = kept
            .map(|(key, value)| Ok((key.clone(), render.value(value).map_err(request::failed)?)))
            .collect::<Result<_, Failure>>()?;
        if let Some(template) = def.expires_in.as_ref().filter(|_| def.requests.is_empty()) {
            let lifetime = render.template(template).map_err(request::failed)?;
            settings.insert(EXPIRES_IN.to_owned(), flow::seconds(lifetime));
        }
        assertion_seconds(&mut settings);
        Ok(settings)
    });
    settings
}

/// A `clientAssertion`'s `expiresIn` in whole seconds, as a step-less auth's own is.
fn assertion_seconds(settings: &mut Map<String, Value>) {
    let Some(Value::Object(block)) = settings.get_mut(ASSERTION) else { return };
    if let Some(lifetime) = block.remove(EXPIRES_IN) {
        block.insert(EXPIRES_IN.to_owned(), flow::seconds(lifetime));
    }
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
