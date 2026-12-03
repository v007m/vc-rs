//! Walks every test and block in run order with the levels each spot sees, so [`Checker`] can
//! check vars per profile (V2101, V2304), step ids against what ran before (V2105) and the vars
//! an `examples:` template reads before the run (V2105).

use std::collections::HashMap;
use std::rc::Rc;

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FileKind, Reference, SourceSpan};
use vc_parser::Node;

use super::columns;
use super::data::Data;
use super::layer::{Layer, Scope};
use super::project;
use super::project::{FILE_BLOCKS, Item, Project, RUN_BLOCKS, Source, TEST_BLOCKS};
use super::saves;
use super::saves::Saves;
use super::shadow;
use super::uses::{Checker, Spot, spot_refs};

/// Checks what every spot reads.
pub fn check<'p, 'a>(project: &'p Project<'a>, data: &'p Data<'a>) -> Diagnostics {
    let config = project.config();
    let profiles = config.map(|config| project::list(config.root, "profiles")).unwrap_or_default();
    let profiles = profiles.iter().filter_map(|profile| project::text(profile, "id")).map(str::to_owned).collect();
    let (checker, saves) = (Checker::new(project, profiles), Saves::new(project));
    let mut flow = Flow { checker, saves, data, apis: HashMap::new() };
    let run = config.map_or_else(Scope::default, |config| flow.config(config));
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Test) {
        flow.test_file(source, &run);
    }
    flow.uncalled(&run);
    flow.checker.finish()
}

/// The parts of an action checked on their own: its blocks, and its `cache`, whose `check`
/// runs after the action and sees what it saved (under its `id` too).
const ACTION_PARTS: [&str; 4] = ["before", "steps", "after", "cache"];

/// The parts of a `flow` auth entry that run after its steps and see their saves.
const AFTER_STEPS: [&str; 2] = ["apply", "expiresIn"];

/// The names an action adds to what follows it: in a shared block only its `id`; elsewhere its
/// saves, and its `id` too when it saved something, for `${var.<id>.<name>}` (D869).
fn published(saved: Saved, id: Option<&str>, names: Vec<String>) -> Vec<String> {
    let id = id.map(str::to_owned);
    match saved {
        Saved::Shared => id.into_iter().collect(),
        Saved::Plain if names.is_empty() => names,
        Saved::Plain => names.into_iter().chain(id).collect(),
    }
}

/// Whether a block's saves are shared under the action's `id` or kept as plain names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Saved {
    Shared,
    Plain,
}

struct Flow<'p, 'a> {
    checker: Checker<'p, 'a>,
    saves: Saves<'p, 'a>,
    /// The rows of datasets and `$file`s the compile was given, for the example columns.
    data: &'p Data<'a>,
    /// What each api called so far gives every call site, by the api's span.
    apis: HashMap<SourceSpan, Rc<Called<'a>>>,
}

/// What an api gives each of its call sites: the vars it and its file set, and the references
/// in its entry (without `cleanup`) and in its file's values.
struct Called<'a> {
    layer: Rc<Layer>,
    refs: Vec<&'a Reference>,
}

impl<'p, 'a> Flow<'p, 'a> {
    /// The config's own values, then `beforeRun`, then `http.tls`, which is read when the run
    /// starts and sees what `beforeRun` saved, then `afterRun`; gives what every test sees.
    fn config(&mut self, source: &'p Source<'a>) -> Scope<'a> {
        let root = source.root;
        let base = Scope::default().with(Layer::vars(source, root));
        let mut keys = vec!["auth"];
        keys.extend(RUN_BLOCKS);
        let tls = project::tls(root);
        let mut holes = project::holes(root, &keys);
        holes.extend(tls.map(|tls| tls.span));
        self.spot(source, (root, &holes), &base);
        self.auth(source, &base);
        let mut before = base.clone();
        let shared = self.block(source, project::list(root, "beforeRun"), (&mut before, Saved::Shared));
        let run = base.with(shared);
        if let Some(tls) = tls {
            self.spot(source, (tls, &[]), &run);
            self.checker.run_start(source, tls, &run);
        }
        self.block(source, project::list(root, "afterRun"), (&mut run.clone(), Saved::Plain));
        run
    }

    /// Each `auth` entry with its own vars; its `requests` run in order and `apply` and
    /// `expiresIn` see their saves.
    fn auth(&mut self, source: &'p Source<'a>, base: &Scope<'a>) {
        for entry in project::list(source.root, "auth") {
            let mut scope = base.with(Layer::vars(source, entry));
            let mut keys = vec!["requests"];
            keys.extend(AFTER_STEPS);
            self.spot(source, (entry, &project::holes(entry, &keys)), &scope);
            self.block(source, project::list(entry, "requests"), (&mut scope, Saved::Plain));
            for part in AFTER_STEPS.iter().filter_map(|key| entry.get(key)) {
                self.spot(source, (part, &[]), &scope);
            }
        }
    }

    /// A test file: its values, its lifecycle blocks and its tests.
    fn test_file(&mut self, source: &'p Source<'a>, run: &Scope<'a>) {
        let root = source.root;
        let shared_before = self.checker.shared.len();
        let mut file = run.with(Layer::vars(source, root));
        let mut keys = vec!["tests"];
        keys.extend(FILE_BLOCKS);
        self.spot(source, (root, &project::holes(root, &keys)), &file);
        let shared = self.block(source, project::list(root, "beforeAll"), (&mut file.clone(), Saved::Shared));
        file.push(shared);
        let each = self.block(source, project::list(root, "beforeEach"), (&mut file.clone(), Saved::Plain));
        let per_test = file.with(each);
        for test in project::list(root, "tests") {
            self.test(source, test, &per_test);
        }
        self.block(source, project::list(root, "afterEach"), (&mut per_test.clone(), Saved::Plain));
        self.block(source, project::list(root, "afterAll"), (&mut file, Saved::Plain));
        self.checker.shared.truncate(shared_before);
    }

    /// One test: its `examples`, `before`, its call or steps, then `after`.
    fn test(&mut self, source: &'p Source<'a>, test: &'a Node, scope: &Scope<'a>) {
        let columns = columns::known(source, test, self.data);
        let mut run = columns.map_or_else(|| scope.clone(), |columns| scope.with(Layer::columns(columns)));
        run.push(Layer::vars(source, test));
        self.checker.examples(source, test, &run);
        self.block(source, project::list(test, "before"), (&mut run, Saved::Plain));
        if test.get("call").is_some() {
            let saved = self.action(source, test, &run);
            run.push(Layer::names(saved));
        } else {
            self.block(source, project::list(test, "steps"), (&mut run, Saved::Plain));
            self.spot(source, (test, &project::holes(test, &TEST_BLOCKS)), &run);
        }
        self.block(source, project::list(test, "after"), (&mut run, Saved::Plain));
    }

    /// Runs `actions` in order in `scope`, which gains each one's saves and id; gives the
    /// level the block adds for what runs after it.
    fn block(&mut self, source: &'p Source<'a>, actions: &'a [Node], (scope, saved): (&mut Scope<'a>, Saved)) -> Layer {
        let mut added = Layer::default();
        for action in actions {
            let names = self.action(source, action, scope);
            let id = project::text(action, "id");
            if let (Saved::Shared, Some(id)) = (saved, id) {
                self.checker.shared.push((id.to_owned(), names.clone()));
            }
            self.clash(action, scope);
            let names = published(saved, id, names);
            let layer = Layer::names(names);
            added.absorb(&layer);
            scope.push(layer);
            scope.ran_now(id);
        }
        added
    }

    /// V2215 when the action's `id` is also the name of a var in `scope`, for any profile.
    fn clash(&mut self, action: &Node, scope: &Scope<'a>) {
        let Some(node) = action.get("id") else { return };
        let Some(id) = node.as_str() else { return };
        if !self.checker.profiles.iter().any(|profile| scope.sets(id, profile)) {
            return;
        }
        let message = format!("the action `id` `{id}` is also a var name in scope");
        let found = Diagnostic::new(Code::V2215, node.span, message).label("also a var");
        let found = found.help(format!("`${{var.{id}}}` would mean two things; rename the action or the var"));
        self.checker.diagnostics.push(found);
    }

    /// One action, or a test with `call`: its own values, then the api it calls; gives its saves.
    fn action(&mut self, source: &'p Source<'a>, node: &'a Node, scope: &Scope<'a>) -> Vec<String> {
        let own = scope.with(Layer::vars(source, node));
        let api = saves::called(self.checker.project, (source, node));
        let inner = api.map_or_else(|| own.clone(), |api| own.with_shared(self.called(api).layer.clone()));
        self.spot(source, (node, &project::holes(node, &ACTION_PARTS)), &inner);
        if let Some(api) = api {
            self.checker.diagnostics.extend(shadow::check(node, api.node, scope));
            self.api(api, &inner, call_site(node));
        }
        let saved = self.saves.action(source, node);
        if let Some(check) = node.get("cache").and_then(|cache| cache.get("verify")) {
            let mut cached = saved.clone();
            cached.extend(project::text(node, "id").map(str::to_owned));
            self.action(source, check, &own.with(Layer::names(cached)));
        }
        saved
    }

    /// The api's templates, from one call site; then its `cleanup`, which also sees its saves.
    fn api(&mut self, api: Item<'a>, scope: &Scope<'a>, site: SourceSpan) {
        let project = self.checker.project;
        let source = project.source(api);
        let mut inner = scope.clone();
        inner.steps.clear();
        self.api_templates(api, &inner, site);
        let Some(cleanup) = api.node.get("cleanup") else { return };
        let after = inner.with(Layer::names(saves::keys(api.node.get("save")))).with(Layer::vars(source, cleanup));
        self.checker.check(&Spot { source, span: cleanup.span, holes: &[], site: Some(site) }, &after);
        if let Some(target) = saves::called(project, (source, cleanup)) {
            let layer = self.called(target).layer.clone();
            self.api_templates(target, &after.with_shared(layer), call_site(cleanup));
        }
    }

    /// An api entry, without its cleanup, and the values of its file.
    fn api_templates(&mut self, api: Item<'a>, scope: &Scope<'a>, site: SourceSpan) {
        let called = self.called(api);
        let source = self.checker.project.source(api);
        let spot = Spot { source, span: api.node.span, holes: &[], site: Some(site) };
        self.checker.check_refs(&spot, &called.refs, scope);
    }

    /// The apis no test called, each on its own with the config's and its file's vars and no
    /// steps in scope (D957).
    fn uncalled(&mut self, run: &Scope<'a>) {
        let project = self.checker.project;
        let mut apis: Vec<Item<'a>> = project.apis.values().copied().collect();
        apis.retain(|api| !self.apis.contains_key(&api.node.span) && !project.source(*api).broken);
        apis.sort_by_key(|api| (api.source, api.node.span.start.offset));
        for api in apis {
            let called = self.called(api);
            let scope = run.with_shared(called.layer.clone());
            self.checker.uncalled(&called.refs, &scope);
        }
    }

    /// What `api` gives its call sites, worked out on its first call.
    fn called(&mut self, api: Item<'a>) -> Rc<Called<'a>> {
        let project = self.checker.project;
        let found = self.apis.entry(api.node.span).or_insert_with(|| {
            let source = project.source(api);
            let mut layer = Layer::vars(source, source.root);
            layer.absorb(&Layer::vars(source, api.node));
            let entry = project::holes(api.node, &["cleanup"]);
            let mut refs = spot_refs(&Spot { source, span: api.node.span, holes: &entry, site: None });
            let file = project::holes(source.root, &["apis"]);
            refs.extend(spot_refs(&Spot { source, span: source.root.span, holes: &file, site: None }));
            Rc::new(Called { layer: Rc::new(layer), refs })
        });
        Rc::clone(found)
    }

    fn spot(&mut self, source: &Source<'a>, (node, holes): (&Node, &[SourceSpan]), scope: &Scope<'a>) {
        self.checker.check(&Spot { source, span: node.span, holes, site: None }, scope);
    }
}

/// Where a call is shown: its `call:` value.
fn call_site(node: &Node) -> SourceSpan {
    node.get("call").map_or(node.span, |call| call.span)
}
