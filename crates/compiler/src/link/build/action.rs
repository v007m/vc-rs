//! One action, with the test's `defaults` a `call` step inherits (D851, D270) and its checks
//! merged over the api's (D123).

use vc_model::{
    Action, ActionKind, ApiId, AuthRef, BodySpec, CacheSpec, ExchangeItem, Expect, Origin, Owner, Poll, SaveSpec,
    TestId, VarDefs, VarName,
};
use vc_parser::Node;

use super::{Build, Built, auth, exchange, expect, read};
use crate::link::project;
use crate::link::project::Source;
use crate::shapes;

/// What a step sends, checks and polls for.
type Sent = (Request, Expect, Option<Poll>);

/// The test a step takes its defaults from, and the node of its `defaults`.
pub type Defaults<'n> = Option<(TestId, &'n Node)>;

/// Where an action sits and what it inherits.
pub struct Place<'n> {
    /// Who owns its results.
    pub owner: Owner,
    /// The test whose `defaults` (`auth`, `headers`, `query`, `expect`) are this step's when it is a
    /// `call` (D851); a `test:` step runs the reused test as written (D270).
    pub defaults: Defaults<'n>,
    /// Set when the node is a test with `call`: its vars, checks, retry and repeat belong to the
    /// test.
    pub test: Option<TestId>,
}

/// The request parts an action sends over the api's.
#[derive(Default)]
struct Request {
    auth: Option<AuthRef>,
    headers: indexmap::IndexMap<String, vc_model::Template>,
    query: indexmap::IndexMap<String, vc_model::Template>,
    body: Option<BodySpec>,
    exchange: Option<Vec<ExchangeItem>>,
}

impl<'a> Build<'_, 'a> {
    /// The action at `node`, or `None` when it names nothing to run.
    pub fn action(&mut self, source: &Source<'a>, node: &Node, place: &Place<'_>) -> Built<Option<Action>> {
        let Some(kind) = self.kind(source, node)? else { return Ok(None) };
        let cache = self.cache(source, node, place.owner)?;
        let tools = self.tools(source, node, place.owner)?;
        let origin = place.test.map_or(self.builder.next_action().map(Origin::Action)?, Origin::Test);
        let defaults = place.defaults.filter(|_| matches!(kind, ActionKind::Call(_)));
        let (request, expect, poll) = self.sent(source, (node, &kind), (origin, defaults))?;
        let vars = if place.test.is_some() { VarDefs::default() } else { self.vars(source, node)? };
        let id = project::text(node, "id").filter(|_| place.test.is_none()).map(|id| self.sym(id)).transpose()?;
        let implied = self.implied(source, (node, &kind))?;
        let asks = crate::link::asks::reaches(self.project, (source, node), &self.asking);
        Ok(Some(Action {
            id,
            kind,
            owner: place.owner,
            vars,
            auth: request.auth,
            headers: request.headers,
            query: request.query,
            body: request.body,
            exchange: request.exchange,
            expect,
            save: SaveSpec { values: self.values(source, node.get("save"))? },
            poll,
            retry: read::retry(source, node).filter(|_| place.test.is_none()),
            timeout: read::duration(source, node, "timeout").filter(|_| place.test.is_none()),
            keep: !read::flag(shapes::action(), node, "cleanup"),
            provides: self.provides(node)?,
            implied,
            cache,
            repeat: self.looping(source, node).filter(|_| place.test.is_none()),
            agent_loop: self.agent_loop(source, node, (tools, origin))?,
            asks,
            span: node.span,
        }))
    }

    /// `call`, `test`, `script` or `command`.
    fn kind(&mut self, source: &Source<'a>, node: &Node) -> Built<Option<ActionKind>> {
        if let Some(call) = project::text(node, "call") {
            return Ok(Some(ActionKind::Call(ApiId::new(self.sym(&source.resolve(call))?))));
        }
        if let Some(test) = project::text(node, "test") {
            return Ok(Some(ActionKind::Test(TestId::new(self.sym(&source.resolve(test))?))));
        }
        if let Some(script) = project::text(node, "script") {
            return Ok(Some(ActionKind::Script(read::hook(source, script))));
        }
        if let Some(request) = auth::inline(source, node) {
            return Ok(Some(ActionKind::Inline(Box::new(request))));
        }
        let command = node.get("command").and_then(|command| read::command(source, command));
        Ok(command.map(|step| ActionKind::Command(Box::new(step))))
    }

    /// `cache`: how long the action's saves are reused, and its `verify`, built before the
    /// action itself so the action's checks take the next action ID.
    fn cache(&mut self, source: &Source<'a>, node: &Node, owner: Owner) -> Built<Option<CacheSpec>> {
        let Some(cache) = node.get("cache") else { return Ok(None) };
        let ttl = if cache.as_scalar().is_some() {
            read::duration_of(source, cache)
        } else {
            read::duration(source, cache, "for")
        };
        let Some(ttl) = ttl else { return Ok(None) };
        let place = Place { owner, defaults: None, test: None };
        let check = match cache.get("verify") {
            Some(check) => self.action(source, check, &place)?.map(|check| self.builder.action(check)).transpose()?,
            None => None,
        };
        Ok(Some(CacheSpec { ttl, check }))
    }

    /// What the step sends, checks and polls for. A `test:` step has none of it: it runs the
    /// reused test as written (D270).
    fn sent(
        &mut self,
        source: &Source<'a>,
        (node, kind): (&Node, &ActionKind),
        (origin, defaults): (Origin, Defaults<'_>),
    ) -> Built<Sent> {
        if matches!(kind, ActionKind::Test(_)) {
            return Ok((Request::default(), Expect::default(), None));
        }
        let request = self.request(source, node, defaults.map(|(_, test)| test))?;
        let expect = self.checks(source, (node, kind), (origin, defaults))?;
        Ok((request, expect, node.get("poll").and_then(|poll| poll_of(source, poll, origin))))
    }

    /// The step's own request parts, over the test's `defaults`; headers and query merge by name.
    fn request(&mut self, source: &Source<'a>, node: &Node, defaults: Option<&Node>) -> Built<Request> {
        let auth = match self.auth(source, node)? {
            Some(auth) => Some(auth),
            None => defaults.map(|test| self.auth(source, test)).transpose()?.flatten(),
        };
        let merged = |key: &str| {
            let mut map = defaults.map(|test| read::templates(source, test, key)).unwrap_or_default();
            map.extend(read::templates(source, node, key));
            map
        };
        let body = node.get("body").and_then(|body| read::body(source, body));
        let exchange = node.get("exchange").map(|items| exchange::read(source, items));
        Ok(Request { auth, headers: merged("headers"), query: merged("query"), body, exchange })
    }

    /// The api's checks, then the test's defaults, then the action's own (D123); a `script`,
    /// `command` or inline step has only its own.
    fn checks(
        &mut self,
        source: &Source<'a>,
        (node, kind): (&Node, &ActionKind),
        (origin, defaults): (Origin, Defaults<'_>),
    ) -> Built<Expect> {
        let own = self.expect(source, node.get("expect"), origin)?;
        let ActionKind::Call(api) = kind else { return Ok(own) };
        let test = defaults.map(|(id, defaults)| self.expect(source, defaults.get("expect"), Origin::Test(id)));
        let test = test.transpose()?;
        let (empty, api) = (Expect::default(), self.api_expects.get(api));
        Ok(expect::merge(&[api.unwrap_or(&empty), test.as_ref().unwrap_or(&empty), &own]))
    }

    /// `provides`: the names the action says it saves (D128).
    fn provides(&mut self, node: &Node) -> Built<Vec<VarName>> {
        let names = project::list(node, "saves").iter().filter_map(Node::as_str);
        names.map(|name| Ok(VarName::new(self.sym(name)?))).collect()
    }

    /// What a `test:` action is seen to save: everything the reused test saves (D282).
    fn implied(&mut self, source: &Source<'a>, (node, kind): (&Node, &ActionKind)) -> Built<Vec<VarName>> {
        if !matches!(kind, ActionKind::Test(_)) {
            return Ok(Vec::new());
        }
        let mut names = self.saves.action(source, node);
        names.sort_unstable();
        names.dedup();
        names.iter().map(|name| Ok(VarName::new(self.sym(name)?))).collect()
    }
}

/// `poll`: the checks that end it, the pause and the time limit, all three required (D156).
fn poll_of(source: &Source<'_>, poll: &Node, origin: Origin) -> Option<Poll> {
    let every = read::duration(source, poll, "every")?;
    let timeout = read::duration(source, poll, "timeout")?;
    Some(Poll { until: expect::until(source, poll, origin), every, timeout })
}
