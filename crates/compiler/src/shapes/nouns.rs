//! How diagnostics speak of each shape (D917, D941): a noun phrase and, where a mistake is
//! common, a help. Every shape a root reaches has an entry; a test fails for one without.

/// What a message calls the shape titled `title`, and what it adds for a mistake in it.
struct Noun {
    title: &'static str,
    phrase: &'static str,
    /// Help for any unknown key of the shape.
    any_key: Option<&'static str>,
    /// Help for one unknown key, by name.
    keys: &'static [(&'static str, &'static str)],
}

const fn plain(title: &'static str, phrase: &'static str) -> Noun {
    Noun { title, phrase, any_key: None, keys: &[] }
}

/// Why `timeout` and `retry` are not keys of a test's `defaults` (D919).
const DEFAULTS_HELP: &str = "a test's `defaults` holds what every `call` step starts from (`auth`, `headers`, \
    `query`, `expect`); `timeout` and `retry` go on the test or the config's `defaults`";

const CLEANUP_HELP: &str = "a test's own call always cleans up; write the call as a step to keep what it made";

/// Why `retry` is not a key of an api (R5.10).
const API_RETRY_HELP: &str = "a test's `retry` goes on the test; the transport retry is `http.retry`";

/// Why a key is not one of a `tools` entry's: a map result is written under `result:`.
const TOOL_HELP: &str = "a tool's answer is one of `result`, `results`, `call` and `error`; a map result goes under \
    `result:`, as in `lookupOrder: {result: {status: shipped}}`";

const NOUNS: &[Noun] = &[
    plain("config", "the config"),
    plain("api", "an api file"),
    plain("test", "a test file"),
    plain("load", "a load file"),
    plain("agents", "`agents`"),
    plain("callAccess", "`agents.call`"),
    Noun { title: "testEntry", phrase: "a test", any_key: None, keys: &[("cleanup", CLEANUP_HELP)] },
    Noun {
        title: "testDefaults",
        phrase: "a test's `defaults`",
        any_key: None,
        keys: &[("timeout", DEFAULTS_HELP), ("retry", DEFAULTS_HELP)],
    },
    plain("auth", "an auth"),
    plain("clientAssertion", "`clientAssertion`"),
    plain("flowRequest", "a flow request"),
    plain("apply", "`apply`"),
    plain("configGrpc", "the config's `grpc`"),
    plain("configHttp", "the config's `http`"),
    plain("tls", "`tls`"),
    plain("tlsClient", "a client certificate"),
    plain("paths", "`paths`"),
    plain("defaults", "the config's `defaults`"),
    plain("limits", "`limits`"),
    plain("profile", "a profile"),
    plain("secrets", "`secrets`"),
    plain("datasets", "`datasets`"),
    plain("dataset", "a dataset"),
    plain("reports", "`reports`"),
    plain("html", "`reports.html`"),
    plain("history", "`history`"),
    plain("alert", "an alert"),
    plain("schedule", "a schedule"),
    plain("configAi", "`ai`"),
    plain("aiPrice", "a model's price in `ai.prices`"),
    plain("aiBudget", "`ai.budget`"),
    plain("userBudget", "`ai.budget.users`"),
    plain("paraphraseBudget", "`ai.budget.paraphrase`"),
    plain("plugin", "a plugin"),
    plain("redact", "`redact`"),
    plain("redactRule", "a redact rule"),
    plain("mixEntry", "a mix entry"),
    plain("stage", "a load stage"),
    plain("thinkTime", "`thinkTime`"),
    plain("thresholds", "`thresholds`"),
    plain("source", "`source`"),
    plain("graphql", "`graphql`"),
    plain("graphqlRequest", "a `graphql` request"),
    plain("documentFile", "a GraphQL document file"),
    plain("grpcRequest", "a `grpc` call"),
    plain("jsonrpcRequest", "a `jsonrpc` call"),
    plain("jsonrpc", "`jsonrpc`"),
    plain("sse", "`sse`"),
    plain("grpc", "`grpc`"),
    plain("aiBlock", "`ai`"),
    plain("aiPaths", "`ai.paths`"),
    plain("aiToolCalls", "`ai.paths.toolCalls`"),
    plain("aiUsage", "`ai.paths.usage`"),
    Noun { title: "apiEntry", phrase: "an api", any_key: None, keys: &[("retry", API_RETRY_HELP)] },
    plain("generator", "a generator"),
    plain("expect", "`expect`"),
    plain("exchangeItem", "an exchange step"),
    Noun {
        title: "bodyExpect",
        phrase: "`expect.body`",
        any_key: Some("paths go under `match:`, as in `match: {email: a@example.com}`"),
        keys: &[],
    },
    plain("timing", "`expect.timing`"),
    plain("rate", "`expect.rate`"),
    plain("scoreEntry", "an `expect.scores` entry"),
    plain("countRange", "a count range"),
    plain("script", "a script"),
    plain("authUse", "an auth override"),
    plain("skip", "`skip`"),
    plain("allowFailure", "`allowFailure`"),
    plain("retry", "`retry`"),
    plain("poll", "`poll`"),
    plain("cache", "`cache`"),
    plain("command", "`command`"),
    plain("background", "`background`"),
    plain("ready", "`ready`"),
    plain("cleanup", "`cleanup`"),
    plain("profileVars", "a file's profile override"),
    plain("request", "a request"),
    plain("action", "a step or action"),
    plain("http", "`http`"),
    plain("httpRetry", "`http.retry`"),
    plain("backoff", "`backoff`"),
    plain("summary", "a test's `summary`"),
    plain("summaryEntry", "a `summary` entry"),
    plain("summaryDistribution", "`distribution`"),
    plain("summaryBaseline", "`summary.baseline`"),
    plain("agentLoop", "`loop`"),
    plain("simUser", "`loop.user`"),
    Noun { title: "tool", phrase: "a `tools` entry", any_key: Some(TOOL_HELP), keys: &[] },
];

fn find(title: &str) -> Option<&'static Noun> {
    NOUNS.iter().find(|noun| noun.title == title)
}

/// The noun phrase for the shape titled `title`, such as "a flow request" or "`expect.body`".
#[must_use]
pub fn noun(title: &str) -> Option<&'static str> {
    find(title).map(|noun| noun.phrase)
}

/// The help for the unknown key `key` in the shape titled `title`, when the shape has one.
#[must_use]
pub fn unknown_key_help(title: &str, key: &str) -> Option<&'static str> {
    let noun = find(title)?;
    noun.keys.iter().find(|(known, _)| *known == key).map(|(_, help)| *help).or(noun.any_key)
}
