//! What every action of a run shares: the [`ActionCx`].

use std::collections::BTreeMap;
use std::sync::Arc;

use vc_interfaces::AuthProvider;
use vc_model::{Action, ActionId, ApiId, Program};

use super::{ActionExecutors, ClientCerts, Descriptors, NoAuth, RunCache, TokenCache};
use crate::{MaskRules, Redactor, RunInputs, RunValues, Schemas};

/// What every action of a run shares: the immutable program, the executor registry and the
/// run's values.
#[non_exhaustive]
pub struct ActionCx {
    /// The compiled program.
    pub program: Arc<Program>,
    /// The executors, by kind.
    pub executors: Arc<ActionExecutors>,
    /// The var definitions with the active profiles applied, the pipes and the run's inputs.
    pub values: RunValues,
    /// Masks what must not leave the executor, built from the config's `redact` and told every
    /// secret value.
    pub redactor: Arc<Redactor>,
    /// Obtains credentials for each auth type.
    pub(super) auth: Arc<dyn AuthProvider>,
    /// The run's credentials, fetched once per auth and set of vars.
    pub(super) tokens: Arc<TokenCache>,
    /// The cross-run cache, when the run has one.
    pub(super) cache: Option<RunCache>,
    /// The JSON Schemas the program's `body.schema` checks name, compiled once for the run (D201).
    pub(super) schemas: Schemas,
    /// The client certificates the run loaded, by `http.tls.clients` ID (D390).
    pub(super) client_certs: Arc<ClientCerts>,
    /// The descriptors of each `.proto` the program compiled, decoded once for the run (D825).
    pub(super) descriptors: Descriptors,
    pub(super) refused_tools: Arc<BTreeMap<ApiId, String>>,
}

impl ActionCx {
    /// What the actions of a run of `program` share, given `inputs`.
    #[must_use]
    pub fn new(program: Arc<Program>, executors: Arc<ActionExecutors>, inputs: RunInputs) -> Self {
        let redactor = Redactor::for_config(&program.config);
        redactor.hide_values(inputs.secrets.iter().map(|(_, secret)| secret.expose()));
        let values = RunValues::new(&program, inputs);
        let (auth, tokens) = (Arc::new(NoAuth), Arc::new(TokenCache::default()));
        let schemas = Schemas::compile(&program);
        let (redactor, client_certs) = (Arc::new(redactor), Arc::default());
        let descriptors = Descriptors::decode(&program);
        let refused_tools = Arc::default();
        Self {
            program,
            executors,
            values,
            redactor,
            auth,
            tokens,
            cache: None,
            schemas,
            client_certs,
            descriptors,
            refused_tools,
        }
    }

    /// The same context obtaining credentials through `provider` (the auth registry).
    #[must_use]
    pub fn with_auth(self, provider: Arc<dyn AuthProvider>) -> Self {
        Self { auth: provider, ..self }
    }

    /// The provider this context obtains credentials through, for a context made like it.
    #[must_use]
    pub fn auth(&self) -> Arc<dyn AuthProvider> {
        Arc::clone(&self.auth)
    }

    /// The same context keeping `cache:`d results in `cache` between runs, made and expired at
    /// the time its clock gives as each action runs.
    #[must_use]
    pub fn with_cache(self, cache: RunCache) -> Self {
        Self { cache: Some(cache), ..self }
    }

    /// The same context making the config's `redact.rules` through `rules`: how a run adds a
    /// rule kind beyond `regex` and `cel` (a `script:` rule, M4). The secrets stay hidden.
    #[must_use]
    pub fn with_mask_rules(self, rules: &MaskRules) -> Self {
        let redactor = Arc::new(self.redactor.with_rules(rules.for_config(&self.program.config)));
        Self { redactor, ..self }
    }

    /// The same context presenting the client certificates in `certs`, the identities the run
    /// loaded for its profiles; a call whose auth names another fails (V5114).
    #[must_use]
    pub fn with_client_certs(self, certs: ClientCerts) -> Self {
        Self { client_certs: Arc::new(certs), ..self }
    }

    /// The client certificates the run loaded.
    #[must_use]
    pub fn client_certs(&self) -> &ClientCerts {
        &self.client_certs
    }

    /// The run's compiled JSON Schemas, by the key each `body.schema` check names.
    #[must_use]
    pub const fn schemas(&self) -> &Schemas {
        &self.schemas
    }

    /// The run's decoded `.proto` descriptors, by the file each `grpc` api names.
    #[must_use]
    pub const fn descriptors(&self) -> &Descriptors {
        &self.descriptors
    }

    /// The context with `refused`: each api a `call:` tool may not call under the active
    /// profiles, with the rule that refuses it (D1375). The engine judges them; nothing else does.
    #[must_use]
    pub fn with_refused_tools(self, refused: BTreeMap<ApiId, String>) -> Self {
        Self { refused_tools: Arc::new(refused), ..self }
    }

    /// The rule that refuses a `call:` tool calling `api`; `None` when it may.
    #[must_use]
    pub fn refused_tool(&self, api: ApiId) -> Option<&str> {
        self.refused_tools.get(&api).map(String::as_str)
    }

    /// The action behind `id`.
    #[must_use]
    pub fn action(&self, id: ActionId) -> Option<&Action> {
        self.program.actions.get(usize::try_from(id.index()).ok()?)
    }
}
