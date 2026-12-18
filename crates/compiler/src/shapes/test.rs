//! `*.test.yaml`.

use vc_diagnostics::Code;

use super::common;
use super::common::{ACTIONS, ALLOW_FAILURE, AUTH, PROFILES, SKIP, TEMPLATES, TEXTS, VARS};
use super::summary;
use super::test_defaults;
use super::test_words;
use super::types;
use super::types::{Scope, Shape, Ty};
use super::{Renamed, renamed};

shape! {
    test_file = Shape::new("test", "A test file, `services/<service>/<area>.test.yaml`", &[
        types::key("name", Ty::Text).doc("Shown in reports"),
        types::key("tags", TEXTS).doc("Added to every test in the file").example("[smoke]"),
        types::key("vars", VARS).doc("File-level vars"),
        types::key("profiles", PROFILES).doc("Per-profile overrides of the file's vars"),
        types::key("beforeAll", ACTIONS).doc("Run once before the file's tests"),
        types::key("afterAll", ACTIONS).doc("Run once after the file's tests"),
        types::key("beforeEach", ACTIONS).doc("Run before every test instance"),
        types::key("afterEach", ACTIONS).doc("Run after every test instance"),
        types::key("tests", Ty::List(&Ty::Obj(test))).doc("The tests"),
        types::key("skip", SKIP).doc("Skip every test in the file"),
        types::key("allowFailure", ALLOW_FAILURE).doc("Allow every test in the file to fail"),
    ])
    .renamed(&[common::FILE_ID])
}

shape! {
    test = Shape::new("testEntry", "One test: a call or steps, with checks", &[
        types::key("id", Ty::Id).required().doc("Third-person verb, such as `rejectsDeclinedCard`").example("getsCreatedUser"),
        types::key("name", Ty::Text).default("id").doc("Shown in reports"),
        types::key("tags", TEXTS).doc("Added to the file's tags"),
        types::key("before", ACTIONS).doc("Run before this test, inside `beforeEach`"),
        types::key("after", ACTIONS).doc("Run after this test, inside `afterEach`"),
        types::key("call", Ty::Ref).doc("The api to call").example("users#get"),
        types::key("steps", ACTIONS).doc("Several actions in order"),
        types::key("defaults", Ty::Obj(defaults)).doc("What every `call` step starts from; only with `steps`"),
        types::key("examples", Ty::Value).scope(Scope::ROWS).doc("One test instance per row: a list of maps, `$file` or a template"),
        types::key("repeat", Ty::Int).default("1").min(1).doc("Run the whole test this many times"),
        types::key("skip", SKIP).doc("Skip with a reason, optionally until a date"),
        types::key("allowFailure", ALLOW_FAILURE).doc("Runs; a failure is reported but does not fail the run"),
        types::key("reuseOnly", Ty::Bool).default("false").doc("`true`: runs only when reused with `test:`"),
        types::key("matrix", summary::MATRIX).doc("One instance per cell: each var's literal values, crossed with the rows")
            .example("{model: [gpt-6, claude-sonnet-5-5]}"),
        types::key("summary", Ty::Obj(summary::summary)).doc("Run-level reducers over the test's scores, gated where a matcher is written")
            .example("{scores: {grounded: {passRate: {$gte: 90%}}}}"),
    ])
    .mixins(&[common::request])
    .one_of(&["call", "steps"], Code::V2201)
    .scopes(&[("examples", Scope::EXAMPLES), ("repeat", Scope::LOOP)])
    .renamed(&[
        renamed("standalone", Renamed::Value(test_words::standalone), "D867"),
        renamed("auth", Renamed::PathBeside("steps", &["defaults", "auth"], test_defaults::auth), "D851"),
        renamed("headers", Renamed::PathBeside("steps", &["defaults", "headers"], test_defaults::headers), "D851"),
        renamed("query", Renamed::PathBeside("steps", &["defaults", "query"], test_defaults::query), "D851"),
        renamed("expect", Renamed::PathBeside("steps", &["defaults", "expect"], test_defaults::expect), "D851"),
    ])
}

shape! {
    defaults = Shape::new("testDefaults", "What every `call` step of a test starts from", &[
        types::key("auth", AUTH).doc("Auth ID, `none`, or `use` + `vars`; a step's own `auth` replaces it"),
        types::key("headers", TEMPLATES).doc("Merged over the api's headers; a step's own merge over these"),
        types::key("query", TEMPLATES).doc("Merged over the api's query; a step's own merge over these"),
        types::key("expect", Ty::Obj(common::expect)).scope(Scope::CALL).doc("Merged with the api's checks; a step's own merge over these"),
    ])
}
