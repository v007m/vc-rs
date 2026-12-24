use std::collections::BTreeMap;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    ActionId, AgentPolicy, AiBudget, Alert, AuthId, AuthRef, ClientCert, Duration, FileId, HistoryConfig, Matcher,
    Method, Price, ProfileId, RedactRule, Retry, Schedule, SecretsConfig, StatusPattern, Sym, Template, TemplateValue,
    TestId, TlsConfig, VarDefs,
};

/// How long before expiry credentials are fetched again when `refreshBefore` is not written.
const REFRESH_BEFORE: std::time::Duration = std::time::Duration::from_secs(60);

/// `vibranium.config.yaml`: settings that are not tables of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Config {
    /// `syntaxVersion`.
    pub syntax_version: u32,
    /// `project`.
    pub project: Option<String>,
    /// `defaults`.
    pub defaults: Defaults,
    /// `http.retry` (D143).
    pub http_retry: HttpRetry,
    /// `http.tls` (D350).
    pub http_tls: TlsConfig,
    /// `vars` and `profiles.<id>.vars` at project level.
    pub vars: VarDefs,
    /// `reports.dir`.
    pub reports_dir: Option<String>,
    /// `reports.formats`.
    pub report_formats: Vec<String>,
    /// `reports.html.layout: single`: the HTML report as one self-contained file.
    pub html_single_file: bool,
    /// `redact.headers`.
    pub redact_headers: Vec<String>,
    /// `redact.fields`.
    pub redact_fields: Vec<String>,
    /// `redact.rules` (D171).
    pub redact_rules: Vec<RedactRule>,
    /// `secrets`, with the names `.env.schema` declares (D163, D165).
    pub secrets: SecretsConfig,
    /// `history` (D170).
    pub history: HistoryConfig,
    /// `hooks` (D325).
    pub hooks: HooksConfig,
    /// `alerts`.
    pub alerts: Vec<Alert>,
    /// `plugins`.
    pub plugins: Vec<PluginRef>,
    pub schedules: Vec<Schedule>,
    /// `ai.prices`: the prices that replace or add to the vendored table's, by model (D1176).
    pub ai_prices: BTreeMap<String, Price>,
    /// `ai.budget`: how much judging a run may do (D1246).
    pub ai_budget: AiBudget,
}

/// `defaults`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Defaults {
    /// `timeout` per request.
    pub timeout: Option<Duration>,
    /// `concurrency`: test instances at once.
    pub concurrency: Option<u32>,
    /// `perHost`: requests at once to one host.
    pub per_host: Option<u32>,
    /// `retry` of every test that writes none (D126).
    pub retry: Option<Retry>,
    /// `headers` on every request.
    pub headers: IndexMap<String, Template>,
}

/// `http.retry`: retrying one request on a transport failure (D143); off by default, and the
/// default of every other key is D143's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct HttpRetry {
    /// Further attempts; 0 turns it off.
    pub attempts: u32,
    /// Statuses that are retried.
    pub on_status: Vec<StatusPattern>,
    /// `connect` and `timeout` in `on`.
    pub on_transport: Vec<String>,
    /// Methods that are retried.
    pub methods: Vec<Method>,
    /// `backoff.base`.
    pub base: Duration,
    /// `backoff.max`.
    pub max: Duration,
    /// `backoff.jitter`.
    pub jitter: bool,
}

impl Default for HttpRetry {
    /// `{ attempts: 0, on: [connect, timeout, 502, 503, 504], methods: [GET, HEAD, OPTIONS, PUT,
    /// DELETE], backoff: { base: 100ms, max: 2s, jitter: true } }` (D143).
    fn default() -> Self {
        Self {
            attempts: 0,
            on_status: [502, 503, 504].map(StatusPattern::Code).to_vec(),
            on_transport: vec!["connect".to_owned(), "timeout".to_owned()],
            methods: vec![Method::Get, Method::Head, Method::Options, Method::Put, Method::Delete],
            base: Duration::new(std::time::Duration::from_millis(100)),
            max: Duration::new(std::time::Duration::from_secs(2)),
            jitter: true,
        }
    }
}

/// `hooks`: how TypeScript and JavaScript hooks run (D325).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct HooksConfig {
    /// `threads`: hook runtimes, each on its own thread, from 1 to [`HooksConfig::MAX_THREADS`].
    pub threads: u32,
}

impl HooksConfig {
    /// The most runtimes `threads` may start: each costs memory and an OS thread, and a config
    /// value must not start an unbounded number of them (D325).
    pub const MAX_THREADS: u32 = 64;
}

impl Default for HooksConfig {
    /// One runtime, as before `threads` existed.
    fn default() -> Self {
        Self { threads: 1 }
    }
}

/// One entry of `profiles`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Profile {
    /// `id`, lowercase.
    pub id: ProfileId,
    /// `name`.
    pub name: Option<String>,
    /// `default: true`.
    pub default: bool,
    /// `vars`.
    pub vars: IndexMap<crate::VarName, TemplateValue>,
    /// `agents`; reads only when the profile has no `agents` block (D195).
    pub agents: AgentPolicy,
}

/// Each built-in auth type with the settings it cannot work without.
///
/// See the syntax reference, "Authentication". The compiler's V1005, the credentials `vc new auth`
/// writes as secrets to declare, and the keys the auth adapters require all come from this one
/// table; [`AUTH_OWN_NEEDS`] adds the keys a type needs that are not settings.
pub const AUTH_NEEDS: [(&str, &[&str]); 16] = [
    ("basic", &["username", "password"]),
    ("bearer", &["token"]),
    ("apiKey", &["name", "value"]),
    ("oauth2ClientCredentials", &["tokenUrl", "clientId"]),
    ("oauth2Password", &["tokenUrl", "clientId", "username", "password"]),
    ("oauth2AuthorizationCode", &["authorizationUrl", "tokenUrl", "clientId"]),
    ("oauth2RefreshToken", &["tokenUrl", "clientId", "refreshToken"]),
    ("flow", &["requests"]),
    ("mtls", &[]),
    ("plugin", &["plugin"]),
    ("awsSigV4", &["region", "service", "accessKeyId", "secretAccessKey"]),
    ("jwt", &["alg", "key"]),
    ("oauth2JwtBearer", &["tokenUrl", "alg", "key"]),
    ("digest", &["username", "password"]),
    ("oauth2DeviceCode", &["deviceAuthorizationUrl", "tokenUrl", "clientId"]),
    ("oauth2TokenExchange", &["tokenUrl"]),
];

/// The keys a built-in auth type needs outside its `settings`, which its provider never reads.
///
/// An `mtls` auth is its `clientCert`, held by [`AuthDef`] itself (D350, D371). V1005 and
/// `vc new auth` read these with [`AUTH_NEEDS`]; they are not credentials.
pub const AUTH_OWN_NEEDS: [(&str, &[&str]); 1] = [("mtls", &["clientCert"])];

/// The keys the auth type `kind` needs; `None` for a type that is not built in.
#[must_use]
pub fn auth_needs(kind: &str) -> Option<&'static [&'static str]> {
    AUTH_NEEDS.iter().find(|(name, _)| *name == kind).map(|(_, needs)| *needs)
}

/// The keys besides its settings that the auth type `kind` needs ([`AUTH_OWN_NEEDS`]); none for
/// most types.
#[must_use]
pub fn auth_own_needs(kind: &str) -> &'static [&'static str] {
    AUTH_OWN_NEEDS.iter().find(|(name, _)| *name == kind).map_or(&[], |(_, needs)| *needs)
}

/// One entry of `auth`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct AuthDef {
    /// `id`.
    pub id: AuthId,
    /// `name`.
    pub name: Option<String>,
    /// `type`, as registered (`basic`, `bearer`, `apiKey`, `oauth2ClientCredentials`, `flow`, …).
    pub kind: String,
    /// The type's own keys, templates compiled: everything but the keys below.
    pub settings: IndexMap<String, TemplateValue>,
    /// `vars`.
    pub vars: VarDefs,
    /// `requests` of a `flow`, in order; each is an action owned by the run.
    pub requests: Vec<ActionId>,
    /// `expiresIn`: when the credentials go stale; `None` keeps them for the run unless the
    /// token response says otherwise.
    pub expires_in: Option<Template>,
    /// `refreshBefore`: fetch again this long before expiry.
    pub refresh_before: Duration,
    /// `refreshOn`: statuses (codes or classes) that fetch the credentials again and retry the
    /// request once.
    pub refresh_on: Vec<StatusPattern>,
    /// `clientCert` (D350): the identity every request under this auth presents.
    pub client_cert: Option<ClientCert>,
    /// The settings an `oauth2TokenExchange` fills from another auth's token, by the setting
    /// (`subjectToken`, `actorToken`), with the auth `subjectAuth` or `actorAuth` names (D1544).
    pub token_from: IndexMap<String, AuthRef>,
}

impl AuthDef {
    /// A definition of `kind` with no settings, vars or requests, and the default refresh rules.
    #[must_use]
    pub fn new(id: AuthId, kind: impl Into<String>) -> Self {
        Self {
            id,
            name: None,
            kind: kind.into(),
            settings: IndexMap::new(),
            vars: VarDefs::default(),
            requests: Vec::new(),
            expires_in: None,
            refresh_before: Duration::new(REFRESH_BEFORE),
            refresh_on: vec![StatusPattern::Code(401)],
            client_cert: None,
            token_from: IndexMap::new(),
        }
    }
}

/// One load file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct LoadScenario {
    /// The file ID, from the path (D139).
    pub id: FileId,
    /// `name`.
    pub name: Option<String>,
    /// `mix`.
    pub mix: Vec<MixEntry>,
    /// `stages`.
    pub stages: Vec<LoadStage>,
    /// `thinkTime`: fixed, or `min` and `max`.
    pub think_time: (Duration, Duration),
    /// `expect: all`.
    pub full_checks: bool,
    /// `thresholds`: metric to matcher.
    pub thresholds: IndexMap<String, Matcher>,
    /// `abortOn`.
    pub abort_on: Vec<String>,
}

/// One entry of a load `mix`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct MixEntry {
    /// `test`.
    pub test: TestId,
    /// `weight`.
    pub weight: u32,
    /// `thresholds` for that test.
    pub thresholds: IndexMap<String, Matcher>,
}

/// One entry of load `stages`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct LoadStage {
    /// `duration`.
    pub duration: Duration,
    /// `users` at the end of the stage.
    pub users: u32,
}

/// One dataset (D173): a file under `datasets/`, or an entry of `datasets.files`, with its rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Dataset {
    /// `id`, or the file's path under `datasets/` with dots for slashes and no extension.
    pub id: crate::DatasetId,
    /// The file, relative to the project root (`../shared/cities.csv` under an allowed root).
    pub file: String,
    /// Every row, in file order; a CSV row is a map of text cells.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub rows: Vec<serde_json::Value>,
}

/// One entry of `generators`, lowered to the built-in `${fake.…}` it calls (D174).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct GeneratorDef {
    /// `id`.
    pub id: Sym,
    /// The built-in generator it calls, such as `string.fromRegExp` for a `fromRegExp`.
    pub fake: String,
    /// The built-in's arguments, from the settings.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub args: Vec<Value>,
}

/// One entry of `plugins`: a plugin the project uses, approved in `vibranium.lock`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct PluginRef {
    /// `id`, as `plugin:` and `reports.formats` name it.
    pub id: Sym,
    /// `source`: `npm:<package>@<range>` or `path:<folder>`.
    pub source: String,
    /// `config`, passed to the plugin's `initialize`.
    pub config: Option<TemplateValue>,
}

#[cfg(test)]
mod tests {
    use super::{Config, HttpRetry};

    #[test]
    fn http_retry_is_off_by_default() {
        let retry = HttpRetry::default();
        assert_eq!(
            (retry.attempts, retry.on_status.len(), retry.on_transport.len(), retry.methods.len()),
            (0, 3, 2, 5)
        );
        assert_eq!((retry.base.get().as_millis(), retry.max.get().as_millis(), retry.jitter), (100, 2000, true));
        assert_eq!(Config::default().syntax_version, 0);
    }
}
