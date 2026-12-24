//! Builds the immutable [`Program`] from a linked project with no errors: one table per kind,
//! each action merged with what it inherits (D123, D124).

mod action;
mod agent_loop;
mod ai;
mod alerts;
#[cfg(test)]
mod alerts_tests;
mod auth;
#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod config_tests;
mod exchange;
#[cfg(test)]
mod exchange_tests;
mod expect;
mod expect_status;
mod graphql;
mod grpc;
mod http_retry;
mod items;
mod jsonrpc;
mod load;
#[cfg(test)]
mod load_tests;
mod models;
mod plugin;
mod protocol;
mod read;
mod rows;
#[cfg(test)]
mod saves_tests;
#[cfg(test)]
mod schema_tests;
mod schemas;
mod scores;
mod stream;
mod summary;
#[cfg(test)]
mod tests;
mod tls;
#[cfg(test)]
mod tls_tests;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use vc_model::{
    ActionId, ApiId, AuthId, AuthRef, Expect, FileKind, HookModules, HttpRetry, ModelError, Origin, Owner, ProfileId,
    Program, ProgramBuilder, SchemaNames, SourceFileId, SourceFiles, Sym, TemplateValue, VarDefs, VarName,
};
use vc_parser::Node;

use super::data::Data;
use super::project;
use super::project::{Project, Source};
use super::saves::Saves;
use action::Place;
pub use ai::{blocks as ai_blocks, spec as ai_spec, takes_ai};
pub use expect::{path as body_path, root_free};
pub use plugin::block as plugin_block;
pub use protocol::ProtocolRulesRegistry;
pub use read::{duration, flag, setting};
pub use scores::config as score_config;
pub use tls::NO_CLIENT_CERT;

/// What a build step gives; it fails only when a table is full.
type Built<T> = Result<T, ModelError>;

/// The program, or `None` when a table overflowed.
pub fn program(
    (project, data): (&Project<'_>, &Data<'_>),
    (files, hooks): (SourceFiles, HookModules),
    secrets: &SchemaNames,
) -> Option<Arc<Program>> {
    let mut builder = ProgramBuilder::new(project.strings.clone(), files);
    builder.hooks(hooks);
    let (api_expects, http_retry) = (HashMap::new(), HttpRetry::default());
    let (saves, rules) = (Saves::new(project), ProtocolRulesRegistry::with_plugins(&project.plugin_types));
    let asking = super::asks::asking_files(project);
    let mut build = Build { project, data, builder, api_expects, http_retry, secrets, saves, rules: &rules, asking };
    build.all().ok()?;
    Some(build.builder.freeze())
}

struct Build<'p, 'a> {
    project: &'p Project<'a>,
    data: &'p Data<'a>,
    builder: ProgramBuilder,
    /// Every api's own checks, by full ID, read before any call merges them.
    api_expects: HashMap<ApiId, Expect>,
    /// The config's `http.retry`, which an api's keys replace (D143).
    http_retry: HttpRetry,
    /// The secret names `.env.schema` declares (D165), the optional ones apart (D280).
    secrets: &'p SchemaNames,
    /// What reused tests save, worked out once each (D282).
    saves: Saves<'p, 'a>,
    rules: &'p ProtocolRulesRegistry,
    /// The files that write an asking pipe (D1448).
    asking: HashSet<SourceFileId>,
}

impl<'a> Build<'_, 'a> {
    fn all(&mut self) -> Built<()> {
        let project = self.project;
        let of = |kind: FileKind| project.sources.iter().filter(move |source| source.kind == kind);
        for source in of(FileKind::Api) {
            self.api_checks(source)?;
        }
        for source in of(FileKind::Config) {
            self.config(source)?;
            self.auth_defs(source)?;
        }
        for source in of(FileKind::Api) {
            self.api_file(source)?;
        }
        for source in of(FileKind::Test) {
            self.test_file(source)?;
        }
        for source in of(FileKind::Load) {
            self.load_file(source)?;
        }
        self.schemas();
        self.descriptors();
        self.datasets()
    }

    /// Reads every api's own `expect` under its full ID.
    fn api_checks(&mut self, source: &Source<'a>) -> Built<()> {
        for node in project::list(source.root, "apis") {
            let Some(id) = project::text(node, "id") else { continue };
            let id = ApiId::new(self.sym(&source.full(id))?);
            let expect = self.expect(source, node.get("expect"), Origin::Api(id))?;
            self.api_expects.insert(id, expect);
        }
        Ok(())
    }

    fn sym(&mut self, text: &str) -> Built<Sym> {
        self.builder.intern(text)
    }

    /// `vars`, and the file's per-profile overrides under `profiles`.
    fn vars(&mut self, source: &Source<'a>, node: &Node) -> Built<VarDefs> {
        let values = self.values(source, node.get("vars"))?;
        let mut by_profile = IndexMap::new();
        for profile in project::list(node, "profiles") {
            let Some(id) = project::text(profile, "profile") else { continue };
            by_profile.insert(ProfileId::new(self.sym(id)?), self.values(source, profile.get("vars"))?);
        }
        Ok(VarDefs { values, by_profile })
    }

    /// The values of a `vars` or `save` map, by name.
    fn values(&mut self, source: &Source<'a>, node: Option<&Node>) -> Built<IndexMap<VarName, TemplateValue>> {
        let mut values = IndexMap::new();
        for entry in node.map(Node::entries).unwrap_or_default() {
            let Some(value) = read::value(source, &entry.value) else { continue };
            values.insert(VarName::new(self.sym(&entry.key)?), value);
        }
        Ok(values)
    }

    /// `auth`: an ID, `none`, or an ID with vars.
    fn auth(&mut self, source: &Source<'a>, node: &Node) -> Built<Option<AuthRef>> {
        let Some(auth) = node.get("auth") else { return Ok(None) };
        self.auth_ref(source, auth)
    }

    /// An auth named as `auth` names one: an ID, `none`, or `{use, vars}`.
    fn auth_ref(&mut self, source: &Source<'a>, auth: &Node) -> Built<Option<AuthRef>> {
        let Some(id) = auth.as_scalar().map(|id| id.text.as_str()).or_else(|| project::text(auth, "use")) else {
            return Ok(None);
        };
        if id == "none" {
            return Ok(Some(AuthRef::None));
        }
        let vars = VarDefs { values: self.values(source, auth.get("vars"))?, by_profile: IndexMap::new() };
        Ok(Some(AuthRef::Use { id: AuthId::new(self.sym(id)?), vars }))
    }

    /// A lifecycle block's actions, in order.
    fn block(&mut self, source: &Source<'a>, (nodes, owner): (&[Node], Owner)) -> Built<Vec<ActionId>> {
        let place = Place { owner, defaults: None, test: None };
        let mut ids = Vec::with_capacity(nodes.len());
        for node in nodes {
            let Some(action) = self.action(source, node, &place)? else { continue };
            ids.push(self.builder.action(action)?);
        }
        Ok(ids)
    }
}
