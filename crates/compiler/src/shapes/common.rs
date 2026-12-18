//! Shapes shared by several file kinds: checks, actions, retries, hooks.

use vc_diagnostics::Code;
use vc_model::Protocol;

use super::agent_loop;
use super::command;
use super::expect_words;
use super::scores;
use super::test_words;
use super::types;
use super::types::{Scope, Shape, Ty, Unit};
use super::{Rename, Renamed, renamed};

/// The words `http.retry.on` takes besides a status code: the transport failures and the status classes (D862).
const RETRY_ON: &[&str] = &["connect", "timeout", "1xx", "2xx", "3xx", "4xx", "5xx"];
/// The HTTP methods.
pub const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
/// The built-in api types (D342), in [`Protocol::ALL`] order. A plugin's type is any other
/// lowercase word (D1165); `plugin` itself is never written.
pub const PROTOCOLS: &[&str] = &[
    Protocol::Http.key(),
    Protocol::Graphql.key(),
    Protocol::Sse.key(),
    Protocol::Websocket.key(),
    Protocol::Grpc.key(),
    Protocol::Jsonrpc.key(),
];

/// `vars`: any values, templates allowed.
pub const VARS: Ty = Ty::MapOf(&Ty::Value);
/// `headers` and `query`: templates by name.
pub const TEMPLATES: Ty = Ty::MapOf(&Ty::Template);
/// A list of plain text.
pub const TEXTS: Ty = Ty::List(&Ty::Text);
/// `auth`: an ID, `none`, or an ID with vars.
pub const AUTH: Ty = Ty::Either(&[Ty::Ref, Ty::Obj(auth_use)]);
/// `skip`: a reason, or a reason and a date.
pub const SKIP: Ty = Ty::Either(&[Ty::Text, Ty::Obj(skip)]);
/// `allowFailure`: a reason, or a reason and a date (D248, D865); `false` turns an inherited one off.
pub const ALLOW_FAILURE: Ty = Ty::Either(&[Ty::False, Ty::Text, Ty::Obj(allow_failure)]);
/// The `id` a file no longer writes: its ID comes from its path (D886, D912).
pub const FILE_ID: Rename =
    renamed("id", Renamed::Removed("the file ID comes from its path, so the key had no effect"), "D886");
/// `retry`: a count, or `max` and `delay` (D862).
pub const RETRY: Ty = Ty::Either(&[Ty::Int, Ty::Obj(retry)]);
/// `http.retry`: a count of further attempts, or `max` and the rest (D926).
pub const HTTP_RETRY: Ty = Ty::Either(&[Ty::Int, Ty::Obj(http_retry)]);
/// `cache`: how long, or `for` and `verify` (D886).
pub const CACHE: Ty = Ty::Either(&[Ty::Duration, Ty::Obj(cache)]);
/// A list of actions.
pub const ACTIONS: Ty = Ty::List(&Ty::Obj(action));
/// `beforeRequest` and `afterResponse`: a list of scripts.
pub const HOOKS: Ty = Ty::List(&Ty::Obj(script_ref));
/// Per-profile overrides of a file's vars.
pub const PROFILES: Ty = Ty::List(&Ty::Obj(profile_vars));
/// `exchange`: what a stream call sends and waits for, in order (D377).
pub const EXCHANGE: Ty = Ty::List(&Ty::Obj(exchange_item));

shape! {
    /// `expect`: the checks (D123).
    expect = Shape::new("expect", "Checks on a response; each value is a literal (equals) or a matcher", &[
        types::key("status", Ty::Status).doc("Code, list of codes, class (`2xx`) or matcher; on `grpc` a code name or 0–16").example("[200, 201]"),
        types::key("statusMessage", Ty::Matcher(Unit::Plain)).doc("A `grpc` response's `grpc-message`")
            .example("{$contains: not found}"),
        types::key("headers", Ty::MapOf(&Ty::Matcher(Unit::Plain)))
            .doc("Matcher per header; names are case-insensitive").example("{content-type: {$contains: json}}"),
        types::key("trailers", Ty::MapOf(&Ty::Matcher(Unit::Plain)))
            .doc("Matcher per `grpc` trailer; names are case-insensitive").example("{x-request-id: {$exists: true}}"),
        types::key("body", Ty::Obj(body_expect)).doc("Checks on the body: schema, match, equals, size"),
        types::key("timing", Ty::Obj(timing)).doc("Matchers on the request phases").example("{total: {$lt: 500ms}}"),
        types::key("cel", Ty::MapOf(&Ty::Cel)).doc("CEL expressions that must be true, by label")
            .example("{has items: size(response.body.items) > 0}"),
        types::key("scores", Ty::MapOf(&Ty::Obj(scores::score_entry)))
            .doc("Scores for a model's answer, by label; an entry with a `threshold` gates its call")
            .example("{citesPolicy: {scorer: match, mode: contains, value: refund, threshold: 1}}"),
        types::key("custom", Ty::List(&Ty::Obj(script_ref))).doc("Scripts that check the response"),
        types::key("errors", Ty::Matcher(Unit::Errors))
            .doc("A `graphql` response's errors: `[]` for none, the errors expected, or a matcher; unset, a `graphql` call fails on any")
            .example("[{code: FORBIDDEN, path: user.secretNote}]"),
        types::key("error", Ty::MapOf(&Ty::Matcher(Unit::Plain)))
            .doc("A `jsonrpc` answer's `error`: a matcher at a path in it, as `body.match`; unset, a `jsonrpc` call fails on any")
            .example("{code: -32001, message: {$contains: user}}"),
        types::key("ai", Ty::MapOf(&Ty::Matcher(Unit::Plain)))
            .doc("An `ai` api's answer, `response.ai`: a matcher at a path in it (`text`, `toolCalls`, `finishReason`, `usage.outputTokens`), as `body.match`")
            .example("{text: {$contains: Paris}, finishReason: stop}"),
        types::key("rate", Ty::Obj(rate)).doc("An `ai` api's output rate, `response.rate`")
            .example("{outputTokens: {$gte: 20}}"),
        types::key("messages", Ty::Matcher(Unit::Messages))
            .doc("A stream call's messages, in order: `$every`, `$some`, `$none` or `$length`")
            .example("{none: {data: {match: {type: error}}}}"),
        types::key("exitCode", Ty::Matcher(Unit::Plain))
            .doc("A `command:` step's exit code, or null when a signal ended it; set, a nonzero exit no longer fails on its own")
            .example("0"),
        types::key("stdout", Ty::Matcher(Unit::Plain)).doc("A `command:` step's standard output, as raw text")
            .example("{$contains: migrated}"),
        types::key("stderr", Ty::Matcher(Unit::Plain)).doc("A `command:` step's standard error, as raw text")
            .example("''"),
        types::key("replace", Ty::Bool).default("false").doc("Drop every inherited check and keep only these"),
    ])
    .renamed(&[
        renamed("size", Renamed::Path(&["body", "size"]), "D860"),
        renamed("errors", Renamed::Value(expect_words::errors), "D855"),
    ])
}

shape! {
    /// One item of an `exchange` (D377, D378).
    exchange_item = Shape::new("exchangeItem", "One step of a stream call: a message to send or one to wait for", &[
        types::key("send", Ty::Value).doc("A message to send, rendered before the stream opens; a map or list is sent as JSON; only on `websocket` and `grpc`")
            .example("{type: join}"),
        types::key("receive", Ty::Either(&[Ty::List(&Ty::Matcher(Unit::Message)), Ty::Matcher(Unit::Message)]))
            .doc("Wait for the next message this check matches, skipping others; a list waits for each, in any order")
            .example("{event: paid, data: {match: {total: {$gt: 0}}}}"),
    ])
    .one_of(&["send", "receive"], Code::V2201)
}

shape! {
    body_expect = Shape::new("bodyExpect", "Checks on the response body", &[
        types::key("schema", Ty::Schema).doc("JSON Schema the body must match, usually `$file`")
            .example("{$file: schemas/user.json}"),
        types::key("match", Ty::MapOf(&Ty::Matcher(Unit::Plain))).doc("Matcher at a path in the body")
            .example("{items[*].price: {$every: {$gt: 0}}}"),
        types::key("equals", Ty::Value).doc("The whole body, compared deeply"),
        types::key("size", Ty::Matcher(Unit::Size)).doc("Matcher on the body size").example("{$lt: 100kb}"),
    ])
}

shape! {
    timing = Shape::new("timing", "Matchers on the request phases", &[
        types::key("dns", Ty::Matcher(Unit::Duration)).doc("Name lookup"),
        types::key("connect", Ty::Matcher(Unit::Duration)).doc("TCP connect"),
        types::key("tls", Ty::Matcher(Unit::Duration)).doc("TLS handshake"),
        types::key("firstByte", Ty::Matcher(Unit::Duration)).doc("Until the first response byte"),
        types::key("download", Ty::Matcher(Unit::Duration)).doc("Reading the body"),
        types::key("total", Ty::Matcher(Unit::Duration)).doc("The whole request").example("{$lt: 500ms}"),
        types::key("firstToken", Ty::Matcher(Unit::Duration))
            .doc("An `ai` stream: until the first reasoning or answer token").example("{$lt: 800ms}"),
        types::key("firstAnswerToken", Ty::Matcher(Unit::Duration))
            .doc("An `ai` stream: until the first answer token, after any reasoning"),
        types::key("perToken", Ty::Matcher(Unit::Duration))
            .doc("An `ai` stream: the mean gap between output tokens after the first").example("{$lt: 50ms}"),
    ])
}

shape! {
    /// `expect.rate`: an `ai` api's output rate (D1175).
    rate = Shape::new("rate", "Matchers on an `ai` api's output rate", &[
        types::key("outputTokens", Ty::Matcher(Unit::Plain))
            .doc("Output tokens a second after the first token; over the whole request for a body that is not streamed")
            .example("{$gte: 20}"),
    ])
}

shape! {
    script_ref = Shape::new("script", "An export of a code file, run in vc's runtime", &[
        types::key("script", Ty::Ref).required().doc("`path#export`").example("hooks/checks.ts#isSorted"),
    ])
}

shape! {
    auth_use = Shape::new("authUse", "An auth with vars for it", &[
        types::key("use", Ty::Ref).required().doc("The auth's ID").example("shopOauth"),
        types::key("vars", VARS).doc("Vars passed to the auth"),
    ])
    .renamed(&[renamed("id", Renamed::Key("use"), "D864")])
}

shape! {
    skip = Shape::new("skip", "Why and until when to skip", &[
        types::key("reason", Ty::Text).required().doc("Shown in reports").example("flaky upstream, see issue 123"),
        types::key("until", Ty::Date).doc("Last day of the skip; after it the test runs again and `vc check` warns (V3104)").example("2026-12-01"),
    ])
}

shape! {
    allow_failure = Shape::new("allowFailure", "Why and until when a failure is allowed", &[
        types::key("reason", Ty::Text).required().doc("Shown in reports").example("known bug, see issue 123"),
        types::key("until", Ty::Date).doc("Last day a failure is allowed; then it fails the run and `vc check` warns (V4008)").example("2026-12-01"),
    ])
}

shape! {
    retry = Shape::new("retry", "Re-run the whole test instance after a failure", &[
        types::key("max", Ty::Int).required().min(0).doc("Further attempts after the first").example("2"),
        types::key("delay", Ty::Duration).default("0s").doc("Pause between attempts").example("1s"),
    ])
    .renamed(&[renamed("attempts", Renamed::Key("max"), "D862")])
}

shape! {
    poll = Shape::new("poll", "Re-send until `until` holds, then check `expect`", &[
        types::key("until", Ty::Obj(expect)).required().scope(Scope::CALL).doc("Checks that end the polling"),
        types::key("every", Ty::Duration).required().doc("Pause between calls").example("2s"),
        types::key("timeout", Ty::Duration).required().doc("Give up after this long").example("1m"),
    ])
}

shape! {
    cache = Shape::new("cache", "Keep the action's saves across runs", &[
        types::key("for", Ty::Duration).required().doc("How long the result is reused").example("12h"),
        types::key("verify", Ty::Obj(action)).doc("Quick call that confirms the cached data still exists"),
    ])
    .renamed(&[renamed("check", Renamed::Key("verify"), "D886")])
}

shape! {
    cleanup = Shape::new("cleanup", "How to undo a successful call", &[
        types::key("call", Ty::Ref).required().doc("The api that undoes it").example("users#delete"),
        types::key("vars", VARS).doc("Vars for that call, templated over the response"),
    ])
}

shape! {
    profile_vars = Shape::new("profileVars", "A profile's overrides of this file's vars", &[
        types::key("profile", Ty::Ref).required().doc("A profile defined in the config").example("staging"),
        types::key("vars", VARS).doc("Values that replace the file's vars under that profile"),
    ])
    .renamed(&[renamed("id", Renamed::Key("profile"), "D864")])
}

shape! {
    /// Keys a test and a `call` or `test` action share.
    request = Shape::new("request", "Values and checks for a call", &[
        types::key("vars", VARS).doc("Values for this call"),
        types::key("auth", AUTH).doc("Auth ID, `none`, or `use` + `vars`"),
        types::key("headers", TEMPLATES).doc("Merged over the api's headers"),
        types::key("query", TEMPLATES).doc("Merged over the api's query"),
        types::key("body", Ty::Value).doc("Replaces the api's body"),
        types::key("exchange", EXCHANGE).doc("Replaces the api's exchange whole; only on a stream type"),
        types::key("expect", Ty::Obj(expect)).scope(Scope::CALL).doc("Merged with the api's checks"),
        types::key("save", VARS).scope(Scope::CALL).doc("Values named for later steps, templated over `response`"),
        types::key("poll", Ty::Obj(poll)).doc("`until`, `every`, `timeout`"),
        types::key("loop", agent_loop::LOOP).doc("Talk with the api's model until it answers: `max`, `until` and a simulated `user`; only on a `call` to an api with an `ai` block")
            .example("{max: 8}"),
        types::key("tools", agent_loop::TOOLS).scope(Scope::TOOL).doc("How vc answers the tools the model calls, by name; replace the api's by name; needs `loop`")
            .example("{lookupOrder: {result: {status: shipped}}}"),
        types::key("retry", RETRY).doc("Further attempts as a number, or `max` and `delay`").example("2"),
        types::key("timeout", Ty::Duration)
            .doc("Time limit: one request attempt on a call, the whole test or `test:` action otherwise").example("30s"),
    ])
}

shape! {
    /// One entry of a lifecycle block or of `steps`.
    action = Shape::new("action", "One entry of a lifecycle block or of a test's steps", &[
        types::key("id", Ty::Id).doc("Names its saved values in shared blocks").example("catalog"),
        types::key("call", Ty::Ref).doc("The api to call").example("users#create"),
        types::key("test", Ty::Ref).doc("A test whose calls to run").example("shared.flows#checksOut"),
        types::key("script", Ty::Ref).doc("`path#export` to run").example("hooks/seed.ts#seedDb"),
        types::key("command", command::COMMAND)
            .doc("A shell line, or `run` or `args` with `dir` and `env`").example("docker compose up -d --wait"),
        types::key("cleanup", Ty::Bool).default("true").doc("`false`: skip the api's cleanup"),
        types::key("cache", CACHE).doc("Reuse the saves across runs: a duration, or `for` and `verify`").example("12h"),
        types::key("repeat", Ty::Int).min(1).doc("Run the action this many times").example("10"),
        types::key("forEach", Ty::Value).doc("Run once per element of a list").example("${dataset.capitals}"),
        types::key("parallel", Ty::Int).default("1").min(1).doc("Iterations at a time, with `repeat` or `forEach`").example("5"),
        types::key("saves", TEXTS).doc("Names a `script` or `test` action saves"),
    ])
    .mixins(&[request])
    .one_of(&["call", "test", "script", "command"], Code::V2201)
    .scopes(&[("forEach", Scope::FOR_EACH), ("repeat", Scope::LOOP), ("command", Scope::COMMAND)])
    .renamed(&[
        renamed("keep", Renamed::Value(test_words::keep), "D866"),
        renamed("provides", Renamed::Key("saves"), "D868"),
    ])
}

shape! {
    http = Shape::new("http", "Transport settings", &[
        types::key("retry", HTTP_RETRY).default("max: 0").doc("Retry one request on a transport failure"),
    ])
}

shape! {
    http_retry = Shape::new("httpRetry", "Transport retry of one request", &[
        types::key("max", Ty::Int).default("0").min(0).doc("Further attempts after the first; 0 is off").example("2"),
        types::key("on", Ty::List(&Ty::Either(&[Ty::Int, Ty::Enum(RETRY_ON)])))
            .default("[connect, timeout, 502, 503, 504]")
            .doc("Failures, and statuses as a code or a class, that are retried").example("[connect, 5xx]"),
        types::key("methods", Ty::List(&Ty::Enum(METHODS))).default("[GET, HEAD, OPTIONS, PUT, DELETE]")
            .doc("Methods that are retried"),
        types::key("backoff", Ty::Obj(backoff)).doc("Pause between attempts"),
    ])
    .renamed(&[renamed("attempts", Renamed::Key("max"), "D926")])
}

shape! {
    backoff = Shape::new("backoff", "Exponential backoff", &[
        types::key("delay", Ty::Duration).default("100ms").doc("First pause"),
        types::key("max", Ty::Duration).default("2s").doc("Longest pause"),
        types::key("jitter", Ty::Bool).default("true").doc("Randomise each pause"),
    ])
    .renamed(&[renamed("base", Renamed::Key("delay"), "D862")])
}
