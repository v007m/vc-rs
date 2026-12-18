//! The config, profiles, api files and test files, with their apis and tests.

use indexmap::IndexMap;
use vc_diagnostics::Diagnostics;
use vc_model::{
    ActionId, Api, ApiGroup, ApiId, Bodies, Config, Defaults, Effect, Examples, FileId, GeneratorDef, HistoryConfig,
    HooksConfig, HttpRetry, Keep, Lifecycle, Origin, Owner, Profile, ProfileId, RequestHooks, RunBlocks, SaveSpec,
    Test, TestBody, TestFile, TestId, VarDefs,
};
use vc_parser::Node;
use vc_template::FakeRegistry;

use super::action::Place;
use super::{Build, Built, ai, auth, exchange, expect_status, grpc, http_retry, read, summary};
use crate::link::project;
use crate::link::project::Source;
use crate::link::{ai_budget, ai_prices, fakes};
use crate::shapes;

impl<'a> Build<'_, 'a> {
    /// The config, its profiles, and `beforeRun` and `afterRun`.
    pub fn config(&mut self, source: &Source<'a>) -> Built<()> {
        let root = source.root;
        let defaults = root.get("defaults");
        let reports = root.get("reports");
        let redact = root.get("redact");
        self.http_retry = http_retry::over(source, root, &HttpRetry::default()).unwrap_or_default();
        let config = Config {
            syntax_version: read::number(root, "syntaxVersion").unwrap_or_default(),
            project: read::owned(root, "project"),
            defaults: Self::defaults(source, defaults, root.get("limits")),
            http_retry: self.http_retry.clone(),
            vars: VarDefs { values: self.values(source, root.get("vars"))?, by_profile: IndexMap::new() },
            reports_dir: reports.and_then(|reports| read::owned(reports, "dir")),
            report_formats: reports.map(|reports| read::texts(reports, "formats")).unwrap_or_default(),
            html_single_file: reports
                .and_then(|reports| reports.get("html"))
                .is_some_and(|html| project::text(html, "layout") == Some("single")),
            redact_headers: redact.map(|redact| read::texts(redact, "headers")).unwrap_or_default(),
            redact_fields: redact.map(|redact| read::texts(redact, "fields")).unwrap_or_default(),
            history: root.get("history").map(|history| Self::history(source, history)).unwrap_or_default(),
            hooks: root.get("limits").map(Self::hooks).unwrap_or_default(),
            ai_prices: ai_prices::read(root),
            ai_budget: ai_budget::read(root),
            ..Config::default()
        };
        let config = self.alerts_and_plugins(source, config)?;
        let config = self.tls(source, config)?;
        self.builder.config(auth::with_secrets(config, source, self.secrets));
        self.profiles(source)?;
        let before_run = self.block(source, (project::list(root, "beforeRun"), Owner::Run))?;
        let after_run = self.block(source, (project::list(root, "afterRun"), Owner::Run))?;
        self.builder.run_blocks(RunBlocks { before_run, after_run });
        self.generators(source)
    }

    /// The config's `profiles`, with their `vars` and `agents` rules.
    fn profiles(&mut self, source: &Source<'a>) -> Built<()> {
        for profile in project::list(source.root, "profiles") {
            let Some(id) = project::text(profile, "id") else { continue };
            let id = ProfileId::new(self.sym(id)?);
            let vars = self.values(source, profile.get("vars"))?;
            self.builder.profile(Profile {
                id,
                name: read::owned(profile, "name"),
                default: read::flag(shapes::profile(), profile, "default"),
                vars,
                agents: read::agents(profile.get("agents")),
            });
        }
        Ok(())
    }

    /// The named `generators`, as the built-in calls they make (D174); the link checks have
    /// already reported any that do not lower.
    fn generators(&mut self, source: &Source<'a>) -> Built<()> {
        let mut rejected = Diagnostics::new();
        for named in fakes::lower(source, &FakeRegistry::builtin(), &mut rejected) {
            let id = self.sym(named.id)?;
            self.builder.generator(GeneratorDef { id, fake: named.call.name, args: named.call.args });
        }
        Ok(())
    }

    fn defaults(source: &Source<'_>, node: Option<&Node>, limits: Option<&Node>) -> Defaults {
        let mut defaults = node.map_or_else(Defaults::default, |node| Defaults {
            timeout: read::duration(source, node, "timeout"),
            retry: read::retry(source, node),
            headers: read::templates(source, node, "headers"),
            ..Defaults::default()
        });
        defaults.concurrency = limits.and_then(|limits| read::number(limits, "concurrency"));
        defaults.per_host = limits.and_then(|limits| read::number(limits, "connectionsPerHost"));
        defaults
    }

    fn hooks(node: &Node) -> HooksConfig {
        HooksConfig { threads: read::number(node, "hookThreads").unwrap_or_else(|| HooksConfig::default().threads) }
    }

    fn history(source: &Source<'_>, node: &Node) -> HistoryConfig {
        let defaults = HistoryConfig::default();
        let keep = match project::text(node, "keepRuns") {
            Some("all") => Keep::All,
            written => written.and_then(|text| text.parse().ok()).map_or(defaults.keep, Keep::Runs),
        };
        HistoryConfig {
            bodies: project::text(node, "bodies").and_then(Bodies::parse).unwrap_or(defaults.bodies),
            max_body_size: read::size(source, node, "maxBodySize").unwrap_or(defaults.max_body_size),
            keep,
        }
    }

    /// An api file and its apis.
    pub fn api_file(&mut self, source: &Source<'a>) -> Built<()> {
        let root = source.root;
        let group = FileId::new(self.sym(source.id.as_deref().unwrap_or_default())?);
        let mut apis = Vec::new();
        for node in project::list(root, "apis") {
            let Some(api) = self.api(source, node, group)? else { continue };
            apis.push(api.id);
            self.builder.api(api);
        }
        let base_url = root.get("baseUrl").and_then(|url| read::template(source, url));
        let auth = self.auth(source, root)?.unwrap_or_default();
        let headers = read::templates(source, root, "headers");
        let (name, vars, hooks) = (read::owned(root, "name"), self.vars(source, root)?, hooks(source, root));
        let source = read::api_source(source, root);
        self.builder.api_group(ApiGroup { id: group, name, base_url, auth, headers, vars, hooks, source, apis });
        Ok(())
    }

    fn api(&mut self, source: &Source<'a>, node: &Node, group: FileId) -> Built<Option<Api>> {
        let rules = self.rules.get(self.project.protocol(source.root, node))?;
        let (Some(id), Some(path)) = (project::text(node, "id"), rules.path(source, node)) else { return Ok(None) };
        let id = ApiId::new(self.sym(&source.full(id))?);
        let cleanup = self.cleanup(source, node)?;
        let expect = self.api_expects.get(&id).cloned().unwrap_or_default();
        let stream = rules.stream(source, node);
        let success = rules.protocol().success_status();
        let (save_on, save_on_written) = expect_status::save_on(source, node.get("saveOn"), success);
        Ok(Some(Api {
            id,
            name: read::owned(node, "name"),
            group,
            protocol: rules.protocol(),
            method: rules.method(node),
            path,
            vars: self.vars(source, node)?,
            query: read::templates(source, node, "query"),
            headers: read::templates(source, node, "headers"),
            body: rules.body((source, self.data), node),
            auth: self.auth(source, node)?.unwrap_or_default(),
            timeout: read::duration(source, node, "timeout"),
            http_retry: http_retry::over(source, node, &self.http_retry),
            stream,
            grpc: grpc::call((source, self.data), node),
            exchange: node.get("exchange").map(|items| exchange::read(source, items)).unwrap_or_default(),
            expect,
            save: SaveSpec { values: self.values(source, node.get("save"))? },
            save_on,
            save_on_written,
            effect: project::text(node, "effect").and_then(Effect::from_key),
            cleanup,
            hooks: hooks(source, node),
            deprecated: read::flag(shapes::api(), node, "deprecated"),
            operation_id: read::owned(node, "operationId"),
            ai: ai::spec(self.project, source, node),
            tools: IndexMap::new(),
            span: node.span,
        }))
    }

    /// The action the api's `cleanup` runs after an instance that used it.
    fn cleanup(&mut self, source: &Source<'a>, node: &Node) -> Built<Option<ActionId>> {
        let Some(cleanup) = node.get("cleanup") else { return Ok(None) };
        Ok(self.block(source, (std::slice::from_ref(cleanup), Owner::Instance))?.first().copied())
    }

    /// A test file, its lifecycle blocks and its tests.
    pub fn test_file(&mut self, source: &Source<'a>) -> Built<()> {
        let root = source.root;
        let file = FileId::new(self.sym(source.id.as_deref().unwrap_or_default())?);
        let lifecycle = Lifecycle {
            before_all: self.block(source, (project::list(root, "beforeAll"), Owner::File(file)))?,
            after_all: self.block(source, (project::list(root, "afterAll"), Owner::File(file)))?,
            before_each: self.block(source, (project::list(root, "beforeEach"), Owner::Instance))?,
            after_each: self.block(source, (project::list(root, "afterEach"), Owner::Instance))?,
        };
        let mut tests = Vec::new();
        for node in project::list(root, "tests") {
            let Some(test) = self.test(source, node, file)? else { continue };
            tests.push(test.id);
            self.builder.test(test);
        }
        let (name, tags, vars, skip) =
            (read::owned(root, "name"), read::tags(root), self.vars(source, root)?, read::skip(root));
        let allow_failure = read::allow_failure(root);
        self.builder.test_file(TestFile { id: file, name, tags, vars, skip, allow_failure, lifecycle, tests });
        Ok(())
    }

    fn test(&mut self, source: &Source<'a>, node: &Node, file: FileId) -> Built<Option<Test>> {
        let Some(id) = project::text(node, "id") else { return Ok(None) };
        let id = TestId::new(self.sym(&source.full(id))?);
        let before = self.block(source, (project::list(node, "before"), Owner::Instance))?;
        let Some(body) = self.body(source, node, id)? else { return Ok(None) };
        let after = self.block(source, (project::list(node, "after"), Owner::Instance))?;
        Ok(Some(Test {
            id,
            file,
            name: read::owned(node, "name"),
            tags: read::tags(node),
            before,
            after,
            body,
            vars: self.vars(source, node)?,
            expect: self.expect(source, Self::checks_of(node), Origin::Test(id))?,
            examples: self
                .rows(source, node.get("examples"))
                .map(Examples::Data)
                .or_else(|| read::examples(source, node.get("examples"))),
            repeat: read::number(node, "repeat").unwrap_or(1),
            retry: read::retry(source, node),
            timeout: read::duration(source, node, "timeout"),
            skip: read::skip(node),
            allow_failure: read::allow_failure(node),
            standalone: !read::flag(shapes::test(), node, "reuseOnly"),
            matrix: summary::matrix(node),
            summary: self.summary(source, node)?,
            span: node.span,
        }))
    }

    /// The test's call, or its steps with the test's `defaults` for each `call` step (D851, D270).
    fn body(&mut self, source: &Source<'a>, node: &Node, id: TestId) -> Built<Option<TestBody>> {
        if node.get("call").is_some() {
            let place = Place { owner: Owner::Instance, defaults: None, test: Some(id) };
            let Some(action) = self.action(source, node, &place)? else { return Ok(None) };
            return Ok(Some(TestBody::Call(self.builder.action(action)?)));
        }
        let place = Place { owner: Owner::Instance, defaults: node.get("defaults").map(|node| (id, node)), test: None };
        let mut ids = Vec::new();
        for step in project::list(node, "steps") {
            let Some(action) = self.action(source, step, &place)? else { continue };
            ids.push(self.builder.action(action)?);
        }
        Ok(Some(TestBody::Steps(ids)))
    }

    /// The test's own `expect`, or the `defaults` one of a test with steps.
    fn checks_of(node: &Node) -> Option<&Node> {
        if node.get("steps").is_some() { node.get("defaults")?.get("expect") } else { node.get("expect") }
    }
}

fn hooks(source: &Source<'_>, node: &Node) -> RequestHooks {
    RequestHooks {
        before_request: read::hooks(source, node, "beforeRequest"),
        after_response: read::hooks(source, node, "afterResponse"),
    }
}
