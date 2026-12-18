use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{AgentLoop, Matrix, Summary};
use crate::{
    AllowFailure, ApiId, AuthRef, BodySpec, CacheSpec, CommandStep, Duration, Examples, ExchangeItem, Expect, FileId,
    HookRef, Lifecycle, Loop, Method, Owner, Poll, Retry, SaveSpec, Skip, SourceSpan, Sym, Tag, Template, TestId,
    VarDefs, VarName,
};

/// One test file: what its tests share.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct TestFile {
    /// The file ID, from the path (D139).
    pub id: FileId,
    /// `name`.
    pub name: Option<String>,
    /// `tags`, added to every test.
    pub tags: Vec<Tag>,
    /// `vars` and `profiles.<id>.vars`.
    pub vars: VarDefs,
    /// `skip` for every test in the file.
    pub skip: Option<Skip>,
    /// `allowFailure` for every test in the file (D248).
    pub allow_failure: Option<AllowFailure>,
    /// `beforeAll`, `afterAll`, `beforeEach`, `afterEach`.
    pub lifecycle: Lifecycle,
    /// The tests, in file order.
    pub tests: Vec<TestId>,
}

/// One test.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Test {
    /// `<fileId>#<id>` (D138).
    pub id: TestId,
    /// Its test file.
    pub file: FileId,
    /// `name`.
    pub name: Option<String>,
    /// `tags`.
    pub tags: Vec<Tag>,
    /// `before`.
    pub before: Vec<crate::ActionId>,
    /// `after`.
    pub after: Vec<crate::ActionId>,
    /// `call` or `steps`.
    pub body: TestBody,
    /// `vars`.
    pub vars: VarDefs,
    /// Applied to the call; with steps, a default for every step (D124).
    pub expect: Expect,
    /// `examples`.
    pub examples: Option<Examples>,
    /// `repeat`; 1 when not written.
    pub repeat: u32,
    /// `retry`.
    pub retry: Option<Retry>,
    /// `timeout`.
    pub timeout: Option<Duration>,
    /// `skip`.
    pub skip: Option<Skip>,
    /// `allowFailure` (D248).
    pub allow_failure: Option<AllowFailure>,
    /// Not `reuseOnly`; true when not written.
    pub standalone: bool,
    /// `matrix` (D1314).
    pub matrix: Option<Matrix>,
    /// `summary` (D1300), or the measured-only summary a `matrix` implies (D1317).
    pub summary: Option<Box<Summary>>,
    /// The whole item.
    pub span: SourceSpan,
}

/// What a test runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum TestBody {
    /// `call:` one api.
    Call(crate::ActionId),
    /// `steps:`, in order.
    Steps(Vec<crate::ActionId>),
}

/// One entry in a lifecycle block, a test's steps, or a flow auth.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Action {
    /// `id`; needed in `beforeRun` and `beforeAll` when the action saves values.
    pub id: Option<Sym>,
    /// What it runs.
    pub kind: ActionKind,
    /// Who owns its saves.
    pub owner: Owner,
    /// `vars`.
    pub vars: VarDefs,
    /// `auth`.
    pub auth: Option<AuthRef>,
    /// `headers`, over the api's.
    pub headers: IndexMap<String, Template>,
    /// `query`, over the api's.
    pub query: IndexMap<String, Template>,
    /// `body`, replacing the api's.
    pub body: Option<BodySpec>,
    /// `exchange`, replacing the api's whole (D377).
    pub exchange: Option<Vec<ExchangeItem>>,
    /// Merged over the api's `expect` at compile time.
    pub expect: Expect,
    /// `save`.
    pub save: SaveSpec,
    /// `poll`.
    pub poll: Option<Poll>,
    /// `retry`.
    pub retry: Option<Retry>,
    /// `timeout`: this action's own limit (D192), over the source its kind uses without it.
    pub timeout: Option<Duration>,
    /// `keep`: skip the api's cleanup.
    pub keep: bool,
    /// `provides`: the names a `script:` or `test:` action says it saves (D128).
    pub provides: Vec<VarName>,
    /// The names a resolved `test:` action is seen to save (D282). V5108 counts them as declared;
    /// V5109 does not require them, since a reused test may save them only on some paths.
    pub implied: Vec<VarName>,
    /// `cache`.
    pub cache: Option<CacheSpec>,
    /// `repeat` or `forEach`.
    pub repeat: Option<Loop>,
    /// `loop` with its `tools`: a conversation with a model (D1350).
    pub agent_loop: Option<Box<AgentLoop>>,
    /// Whether a template its request can render holds an asking pipe (`paraphrase`), so the
    /// call renders, asks and renders again (D1448); the compiler sets it.
    #[serde(default)]
    pub asks: bool,
    /// The whole entry.
    pub span: SourceSpan,
}

impl Action {
    /// An action of `kind` written at `span`, run by its instance, with nothing else set.
    #[must_use]
    pub fn new(kind: ActionKind, span: SourceSpan) -> Self {
        Self {
            id: None,
            kind,
            owner: Owner::Instance,
            vars: VarDefs::default(),
            auth: None,
            headers: IndexMap::new(),
            query: IndexMap::new(),
            body: None,
            exchange: None,
            expect: Expect::default(),
            save: SaveSpec::default(),
            poll: None,
            retry: None,
            timeout: None,
            keep: false,
            provides: Vec::new(),
            implied: Vec::new(),
            cache: None,
            repeat: None,
            agent_loop: None,
            asks: false,
            span,
        }
    }
}

/// The kinds of action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum ActionKind {
    /// `call:` an api.
    Call(ApiId),
    /// `test:` reuse another test's calls.
    Test(TestId),
    /// `script:` a hook export.
    Script(HookRef),
    /// `command:` a shell line or an argument list (D1149).
    Command(Box<CommandStep>),
    /// A request written in place, in flow auth steps only.
    Inline(Box<InlineRequest>),
}

/// A request written in place in a flow auth.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct InlineRequest {
    /// `method`.
    pub method: Method,
    /// `url`.
    pub url: Template,
    /// `query`, appended to the URL.
    pub query: IndexMap<String, Template>,
    /// `headers`.
    pub headers: IndexMap<String, Template>,
    /// `body`.
    pub body: BodySpec,
}

#[cfg(test)]
mod tests {
    use super::{ActionKind, TestBody};
    use crate::{ActionId, CommandStep, Template};

    #[test]
    fn bodies_and_kinds_compare_by_value() {
        assert_ne!(TestBody::Call(ActionId::new(0)), TestBody::Steps(vec![ActionId::new(0)]));
        assert_eq!(
            ActionKind::Command(Box::default()),
            ActionKind::Command(Box::new(CommandStep::shell(Template::default())))
        );
    }
}
