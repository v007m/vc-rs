//! `vibranium.config.yaml`.

use vc_diagnostics::Code;

use super::agents::agents;
use super::auth::auth;
use super::common;
use super::common::{ACTIONS, TEMPLATES, TEXTS, VARS};
use super::generators::generator;
use super::paths;
use super::types;
use super::types::{Scope, Shape, Ty};
use super::{Renamed, config_moves, renamed, renamed_value};

shape! {
    config = Shape::new("config", "The project config, `vibranium.config.yaml`", &[
        types::key("syntaxVersion", Ty::Int).missing(Code::V1003).doc("File-format version").example("2"),
        types::key("project", Ty::Text).default("folder name").doc("Display name in reports and on the server"),
        types::key("paths", Ty::Obj(paths)).doc("Where definition files are found"),
        types::key("defaults", Ty::Obj(defaults)).doc("Defaults for every request and test"),
        types::key("limits", Ty::Obj(limits)).doc("How much runs at once"),
        types::key("http", Ty::Obj(config_http)).doc("Transport settings"),
        types::key("grpc", Ty::Obj(config_grpc)).doc("Where `grpc` api files find their `.proto` files"),
        types::key("vars", VARS).doc("Project-wide values"),
        types::key("profiles", Ty::List(&Ty::Obj(profile))).default("required, at least one (V3101)")
            .doc("Named sets of var overrides"),
        types::key("auth", Ty::List(&Ty::Obj(auth))).doc("Auth definitions"),
        types::key("secrets", Ty::Obj(secrets)).default("`env` with `.env.schema`").doc("Where `${secret.*}` comes from"),
        types::key("generators", Ty::List(&Ty::Obj(generator))).doc("Named fake-data generators"),
        types::key("datasets", Ty::Obj(datasets)).default("every file in `datasets/`").doc("Your own data lists"),
        types::key("reports", Ty::Obj(reports)).default("CTRF only").doc("Output formats and folder"),
        types::key("history", Ty::Obj(history)).doc("Run history and retention"),
        types::key("alerts", Ty::List(&Ty::Obj(alert))).doc("Notifications"),
        types::key("plugins", Ty::List(&Ty::Obj(plugin))).doc("Third-party plugins"),
        types::key("schedules", Ty::List(&Ty::Obj(schedule))).doc("Runs started on a cron"),
        types::key("ai", Ty::Obj(config_ai)).doc("How `ai` apis' answers are priced, and how much judging a run may do"),
        types::key("redact", Ty::Obj(redact)).default("auth headers and secrets").doc("Extra values to mask"),
        types::key("beforeRun", ACTIONS).doc("Actions run once before any test starts"),
        types::key("afterRun", ACTIONS).doc("Actions run once after the last test"),
    ])
    .renamed(&[
        renamed("defaults", Renamed::Moved(config_moves::limits_from_defaults, config_moves::defaults_by_hand), "D963"),
        renamed("hooks", Renamed::Value(config_moves::limits_from_hooks), "D877"),
    ])
}

shape! {
    config_grpc = Shape::new("configGrpc", "Where `grpc` api files find their `.proto` files", &[
        types::key("protoRoots", TEXTS).default("[proto]").doc("Import paths, relative to the project root").example("[proto, vendor/googleapis]"),
    ])
}

shape! {
    config_http = Shape::new("configHttp", "Transport settings: retries and TLS", &[
        types::key("tls", Ty::Obj(tls)).scope(Scope::RUN_START).doc("Trusted roots and client certificates"),
    ])
    .mixins(&[common::http])
}

shape! {
    tls = Shape::new("tls", "Trusted roots and client certificates", &[
        types::key("ca", Ty::Value)
            .doc("Roots trusted on top of the OS store: PEM text or `{$file: path}`, or a list").example("{$file: certs/internal-ca.pem}"),
        types::key("clients", Ty::List(&Ty::Obj(tls_client))).doc("Client certificates, for mTLS"),
    ])
    .renamed(&[renamed("ca", Renamed::Value(paths::ca_file), "D875")])
}

shape! {
    tls_client = Shape::new("tlsClient", "A client certificate; give `cert` and `key`, or `pkcs12`", &[
        types::key("id", Ty::Id).required().doc("Named by an auth's `clientCert`").example("partnerCert"),
        types::key("name", Ty::Text).doc("Shown in reports"),
        types::key("hosts", TEXTS).doc("Sent to these: `host`, `host:port` or `*.domain`").example("[api.partner.example]"),
        types::key("profiles", ONE_OR_MORE).default("every profile").doc("Only under these profiles: one, or a list"),
        types::key("cert", Ty::Value).doc("The certificate chain, leaf first: PEM text or `{$file: path}`")
            .example("{$file: certs/partner.crt}"),
        types::key("key", Ty::Value).doc("Its private key: PEM text or `{$file: path}`").example("${secret.PARTNER_KEY}"),
        types::key("pkcs12", Ty::Template).doc("A PKCS#12 bundle (`.p12`, `.pfx`): a path").example("certs/partner.p12"),
        types::key("passphrase", Ty::Template).default("empty").doc("`pkcs12`: its passphrase"),
    ])
    .renamed(&[
        renamed("cert", Renamed::Value(paths::cert_file), "D875"),
        renamed("key", Renamed::Value(paths::key_file), "D875"),
    ])
}

shape! {
    paths = Shape::new("paths", "Where definition files are found", &[
        types::key("include", TEXTS).doc("Globs of files to read").example("[services/**]"),
        types::key("exclude", TEXTS).default("node_modules, .vibranium").doc("Globs of files to leave out"),
    ])
}

shape! {
    defaults = Shape::new("defaults", "Defaults for every request and test", &[
        types::key("timeout", Ty::Duration).default("30s").doc("Per request"),
        types::key("retry", common::RETRY).doc("Applied to every test unless overridden"),
        types::key("headers", TEMPLATES).doc("Sent with every request"),
    ])
}

shape! {
    limits = Shape::new("limits", "How much runs at once", &[
        types::key("concurrency", Ty::Int).default("16").min(1).doc("Test instances in flight"),
        types::key("connectionsPerHost", Ty::Int).default("8").min(1)
            .doc("Connections open to one host at a time, in test runs and load runs"),
        types::key("hookThreads", Ty::Int).default("1").min(1).max(64)
            .doc("Hook runtimes, each on its own thread, so that many hooks run at once").example("4"),
    ])
}

shape! {
    profile = Shape::new("profile", "A named set of var overrides", &[
        types::key("id", Ty::Id).required().doc("The profile name, camelCase").example("staging"),
        types::key("name", Ty::Text).doc("Shown in reports"),
        types::key("default", Ty::Bool).default("false").doc("Active when no profile is named"),
        types::key("vars", VARS).doc("Values that replace the config's vars"),
        types::key("agents", Ty::Obj(agents)).doc("What agents may do under this profile; reads only when left out"),
    ])
}

shape! {
    secrets = Shape::new("secrets", "Where secrets come from", &[
        types::key("provider", Ty::Enum(&["env", "varlock"])).default("env").doc("The secrets provider"),
        types::key("schema", Ty::Text).default(".env.schema").doc("The file that declares the secret names"),
    ])
}

shape! {
    datasets = Shape::new("datasets", "Data lists beyond the files in `datasets/`", &[
        types::key("allowRoots", TEXTS).doc("Folders outside the project that `files` may read, from the project root")
            .example("[../shared-data]"),
        types::key("files", Ty::List(&Ty::Obj(dataset))).doc("Data lists kept outside `datasets/`"),
    ])
}

shape! {
    dataset = Shape::new("dataset", "A data list kept outside `datasets/`", &[
        types::key("id", Ty::Id).required().doc("Used as `${dataset.<id>}`").example("worldCities"),
        types::key("file", Ty::Text).required().doc("CSV, JSON or YAML file").example("../shared-data/world-cities.csv"),
    ])
}

shape! {
    reports = Shape::new("reports", "Report formats and folder", &[
        types::key("dir", Ty::Text).doc("Output folder"),
        types::key("formats", TEXTS).default("[ctrf]").doc("Report formats: ctrf, junit, html or a reporter plugin's ID"),
        types::key("html", Ty::Obj(html)).doc("HTML report settings"),
    ])
}

shape! {
    html = Shape::new("html", "HTML report settings", &[
        types::key("layout", Ty::Enum(&["folder", "single"])).default("folder").doc("An index plus data files, or one file"),
    ])
}

shape! {
    history = Shape::new("history", "Run history and retention", &[
        types::key("bodies", Ty::Enum(&["none", "failed", "all"])).default("failed").doc("Which exchanges keep their bodies"),
        types::key("maxBodySize", Ty::Size).default("64kb").doc("A longer body is cut to this size").example("1mb"),
        types::key("keepRuns", Ty::Either(&[Ty::Int, Ty::Enum(&["all"])])).default("50").doc("Runs kept after each run, or `all`"),
    ])
    .renamed(&[
        renamed_value("bodies", ("failures", "failed"), "D881"),
        renamed("keep", Renamed::Key("keepRuns"), "D881"),
    ])
}

shape! {
    alert = Shape::new("alert", "A notification rule", &[
        types::key("id", Ty::Id).doc("Names the alert in messages").example("nightlyFailures"),
        types::key("enabled", Ty::Bool).default("true").doc("`false`: it never sends"),
        types::key("on", Ty::Either(&[ALERT_ON, Ty::List(&ALERT_ON)]))
            .default("[failed]").doc("Events that notify: one, or a list"),
        types::key("profiles", ONE_OR_MORE).doc("Only runs under these profiles: one, or a list"),
        types::key("tags", TEXTS).doc("Only tests with these tags"),
        types::key("notify", Ty::List(&VARS)).doc("Channels: webhook, slack, teams, pagerduty"),
    ])
    .renamed(&[
        renamed("on", Renamed::Value(config_moves::alert_words), "D881"),
        renamed("notify", Renamed::ValueAt(config_moves::notify_urls, config_moves::webhook_span), "D879"),
    ])
}

shape! {
    schedule = Shape::new("schedule", "A run started on a cron, by `vc ui`'s server or an exported CI workflow", &[
        types::key("id", Ty::Id)
            .required()
            .doc("Names the schedule in history and its exported workflow; camelCase, at most 55 characters (V2323)")
            .example("nightlySmoke"),
        types::key("name", Ty::Text).doc("Shown in the Schedules list"),
        types::key("cron", Ty::Text).required().doc("Minute, hour, day of the month, month, day of the week, in UTC (V2317)")
            .example("\"0 2 * * 1-5\""),
        types::key("selectors", ONE_OR_MORE).default("every test").doc("What runs, as `vc run`'s selectors")
            .example("[users, payments.refunds]"),
        types::key("profiles", ONE_OR_MORE).default("the default profile").doc("The profiles it runs under"),
        types::key("notify", Ty::List(&VARS)).doc("Channels told when a run fails or is blocked, as in `alerts`"),
        types::key("runner", Ty::Enum(&["vcServer", "githubActions"])).default("vcServer")
            .doc("`vcServer`: `vc ui`'s server runs it; `githubActions`: an exported workflow does"),
        types::key("enabled", Ty::Bool).default("true").doc("`false`: nothing starts it"),
    ])
    .renamed(&[
        renamed("notify", Renamed::ValueAt(config_moves::notify_urls, config_moves::webhook_span), "D879"),
        renamed("selector", Renamed::Key("selectors"), "D878"),
        renamed("profile", Renamed::Key("profiles"), "D878"),
    ])
}

shape! {
    config_ai = Shape::new("configAi", "How `ai` apis' answers are priced, and how much judging a run may do", &[
        types::key("prices", Ty::MapOf(&Ty::Obj(ai_price)))
            .default("the built-in table")
            .doc("Prices by model, over the built-in table's: a model's own, or a new one")
            .example("{acme-large: {input: 2, output: 8}}"),
        types::key("budget", Ty::Obj(ai_budget))
            .default("{calls: 1000}")
            .doc("How much a run's `judge` and `embedding` scores may ask; past it they are `unknown` (V5148)")
            .example("{calls: 200, cost: 5}"),
    ])
}

shape! {
    ai_budget = Shape::new("aiBudget", "How much a run's model scores may ask", &[
        types::key("calls", Ty::Int).default("1000").min(0).doc("The most judge and embedding calls a run makes").example("200"),
        types::key("cost", Ty::Value).default("no limit").doc("The most they may cost, in USD").example("5"),
        types::key("users", Ty::Obj(user_budget))
            .default("{calls: 2000}")
            .doc("How much the run's simulated users (`loop.user`) may say, apart from the judges' budget")
            .example("{calls: 500, cost: 2}"),
        types::key("paraphrase", Ty::Obj(paraphrase_budget))
            .default("{calls: 1000}")
            .doc("How many rewrites the run's `paraphrase` pipes may ask for, apart from the judges' budget")
            .example("{calls: 200, cost: 1}"),
    ])
}

shape! {
    paraphrase_budget = Shape::new("paraphraseBudget", "How many rewrites a run's `paraphrase` pipes may ask for", &[
        types::key("calls", Ty::Int).default("1000").min(0).doc("The most rewriter calls a run makes").example("200"),
        types::key("cost", Ty::Value).default("no limit").doc("The most they may cost, in USD").example("1"),
    ])
}

shape! {
    user_budget = Shape::new("userBudget", "How much a run's simulated users may say", &[
        types::key("calls", Ty::Int).default("2000").min(0).doc("The most simulated-user calls a run makes").example("500"),
        types::key("cost", Ty::Value).default("no limit").doc("The most they may cost, in USD").example("2"),
    ])
}

shape! {
    ai_price = Shape::new("aiPrice", "A model's prices, each in USD per 1M tokens", &[
        types::key("input", Ty::Value).required().doc("A fresh input token").example("2.5"),
        types::key("output", Ty::Value).required().doc("An output token, reasoning tokens included").example("10"),
        types::key("cachedInput", Ty::Value).default("`input`").doc("An input token read from the cache").example("1.25"),
        types::key("cacheWrite", Ty::Value).default("`input`").doc("An input token written to the cache").example("3.125"),
    ])
}

/// A text, or a list of texts.
const ONE_OR_MORE: Ty = Ty::Either(&[Ty::Text, TEXTS]);

/// The events an alert notifies on.
const ALERT_ON: Ty = Ty::Enum(&["failed", "blocked", "recovered", "flaky", "thresholdBreached"]);

shape! {
    plugin = Shape::new("plugin", "A third-party plugin", &[
        types::key("id", Ty::Id).required().doc("Referenced by `plugin:`").example("acmeAuth"),
        types::key("source", Ty::Text).required().doc("Where it comes from").example("npm:@acme/vibranium-auth@2"),
        types::key("config", Ty::Value).doc("Its settings"),
    ])
}

shape! {
    redact = Shape::new("redact", "Extra values to mask", &[
        types::key("headers", TEXTS).doc("Header names"),
        types::key("fields", TEXTS).doc("Body field names"),
        types::key("rules", Ty::List(&Ty::Obj(redact_rule))).doc("Your own masking rules"),
    ])
}

shape! {
    redact_rule = Shape::new("redactRule", "One masking rule; write `regex`, `cel` or `script`", &[
        types::key("regex", Ty::Text).doc("Masks every match in any text").example("\"\\d{3}-\\d{2}-\\d{4}\""),
        types::key("cel", Ty::Cel).scope(Scope::FIELD)
            .doc("Masks a JSON field when true; `field.name` and `field.value` are the field").example("field.name == 'ssn'"),
        types::key("script", Ty::Ref).doc("`path#export` of a hook that masks texts and fields")
            .example("hooks/redact.ts#maskCards"),
    ])
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
