//! `vibranium.config.yaml`.

use vc_diagnostics::Code;

use super::auth::auth;
use super::common;
use super::paths;
use super::{Renamed, renamed};
use super::common::{ACTIONS, METHODS, TEMPLATES, TEXTS, VARS};
use super::types;
use super::types::{Scope, Shape, Ty};

shape! {
    config = Shape::new("config", "The project config, `vibranium.config.yaml`", &[
        types::key("syntaxVersion", Ty::Int).missing(Code::V1003).doc("File-format version").example("2"),
        types::key("project", Ty::Text).default("folder name").doc("Display name in reports and on the server"),
        types::key("paths", Ty::Obj(paths)).doc("Where definition files are found"),
        types::key("defaults", Ty::Obj(defaults)).doc("Defaults for every request and test"),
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
        types::key("hooks", Ty::Obj(hooks)).doc("How TypeScript and JavaScript hooks run"),
        types::key("alerts", Ty::List(&Ty::Obj(alert))).doc("Notifications"),
        types::key("plugins", Ty::List(&Ty::Obj(plugin))).doc("Third-party plugins"),
        types::key("schedules", Ty::List(&Ty::Obj(schedule))).doc("Runs started on a cron (D520)"),
        types::key("redact", Ty::Obj(redact)).default("auth headers and secrets").doc("Extra values to mask"),
        types::key("beforeRun", ACTIONS).doc("Actions run once before any test starts"),
        types::key("afterRun", ACTIONS).doc("Actions run once after the last test"),
    ])
}

shape! {
    config_grpc = Shape::new("configGrpc", "Where `grpc` api files find their `.proto` files (D782)", &[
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
        types::key("profiles", TEXTS).default("every profile").doc("Only under these profiles"),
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
        types::key("concurrency", Ty::Int).default("16").min(1).doc("Test instances in flight"),
        types::key("perHost", Ty::Int).default("8").min(1).doc("Connections per host"),
        types::key("retry", Ty::Obj(common::retry)).doc("Applied to every test unless overridden"),
        types::key("headers", TEMPLATES).doc("Sent with every request"),
    ])
}

shape! {
    profile = Shape::new("profile", "A named set of var overrides", &[
        types::key("id", Ty::Id).required().doc("Lowercase profile name").example("staging"),
        types::key("name", Ty::Text).doc("Shown in reports"),
        types::key("default", Ty::Bool).default("false").doc("Active when no profile is named"),
        types::key("vars", VARS).doc("Values that replace the config's vars"),
        types::key("agents", Ty::Obj(agents)).doc("What agents may do under this profile; reads only when left out"),
    ])
}

shape! {
    agents = Shape::new("agents", "What an agent may do under a profile", &[
        types::key("run", Ty::Bool).default("false").doc("Run tests, within `call` and `approve`"),
        types::key("call", Ty::List(&Ty::Enum(METHODS))).default("[]").doc("Methods sent without asking").example("[GET, POST]"),
        types::key("approve", Ty::List(&Ty::Enum(METHODS))).default("[]").doc("Methods sent once a person approves"),
        types::key("writeDefinitions", Ty::Either(&[Ty::Bool, Ty::Enum(&["ask"])])).default("false")
            .doc("Change definition files: `true`, `false` or `ask`"),
    ])
}

shape! {
    secrets = Shape::new("secrets", "Where secrets come from", &[
        types::key("provider", Ty::Enum(&["env", "varlock"])).default("env").doc("The secrets provider"),
        types::key("schema", Ty::Text).default(".env.schema").doc("The file that declares the secret names"),
    ])
}

shape! {
    generator = Shape::new("generator", "A named fake-data generator; write one kind key", &[
        types::key("id", Ty::Id).required().doc("Used as `${fake.<id>}`").example("teamName"),
        types::key("fromRegExp", Ty::Text).doc("Text matching a pattern").example("\"[A-Z][a-z]{4,12} Team\""),
        types::key("oneOf", Ty::List(&Ty::Value)).doc("One of the values").example("[PRIVATE, PUBLIC]"),
        types::key("int", Ty::Obj(int_range)).doc("A whole number in a range"),
        types::key("lorem", Ty::Obj(lorem)).doc("Placeholder text"),
    ])
}

shape! {
    int_range = Shape::new("intRange", "A range of whole numbers", &[
        types::key("min", Ty::Int).doc("Smallest value"),
        types::key("max", Ty::Int).doc("Largest value"),
    ])
}

shape! {
    lorem = Shape::new("lorem", "Placeholder text", &[types::key("words", Ty::Int).doc("How many words")])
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
        types::key("bodies", Ty::Enum(&["none", "failures", "all"])).default("failures").doc("Which exchanges keep their bodies"),
        types::key("maxBodySize", Ty::Size).default("64kb").doc("A longer body is cut to this size").example("1mb"),
        types::key("keep", Ty::Either(&[Ty::Int, Ty::Enum(&["all"])])).default("50").doc("Runs kept after each run, or `all`"),
    ])
}

shape! {
    hooks = Shape::new("hooks", "How TypeScript and JavaScript hooks run", &[
        types::key("threads", Ty::Int).default("1").min(1).max(64)
            .doc("Hook runtimes, each on its own thread, so that many hooks run at once (D325)").example("4"),
    ])
}

shape! {
    alert = Shape::new("alert", "A notification rule", &[
        types::key("on", Ty::List(&Ty::Enum(&["failure", "blocked", "recovery", "flaky", "threshold"]))).doc("Events that notify"),
        types::key("profiles", TEXTS).doc("Only runs under these profiles"),
        types::key("tags", TEXTS).doc("Only tests with these tags"),
        types::key("notify", Ty::List(&VARS)).doc("Channels: webhook, slack, teams, pagerduty, email"),
    ])
}

shape! {
    schedule = Shape::new("schedule", "A run started on a cron, by `vc ui`'s server or an exported CI workflow", &[
        types::key("id", Ty::Id).required().doc("Names the schedule in history and the exported workflow")
            .example("nightlySmoke"),
        types::key("name", Ty::Text).doc("Shown in the Schedules list"),
        types::key("cron", Ty::Text).required().doc("Minute, hour, day of the month, month, day of the week, in UTC (V2317)")
            .example("\"0 2 * * 1-5\""),
        types::key("selector", ONE_OR_MORE).default("every test").doc("What runs, as `vc run`'s selectors")
            .example("[users, payments.refunds]"),
        types::key("profile", ONE_OR_MORE).default("the default profile").doc("The profiles it runs under"),
        types::key("notify", Ty::List(&VARS)).doc("Channels told when a run fails or is blocked, as in `alerts`"),
        types::key("runner", Ty::Enum(&["vcServer", "githubActions"])).default("vcServer")
            .doc("`vcServer`: `vc ui`'s server runs it; `githubActions`: an exported workflow does"),
        types::key("enabled", Ty::Bool).default("true").doc("`false`: nothing starts it"),
    ])
}

/// A text, or a list of texts.
const ONE_OR_MORE: Ty = Ty::Either(&[Ty::Text, TEXTS]);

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
    redact_rule = Shape::new("redactRule", "One masking rule; write `regex`, `cel` or `function`", &[
        types::key("regex", Ty::Text).doc("Masks every match in any text").example("\"\\d{3}-\\d{2}-\\d{4}\""),
        types::key("cel", Ty::Cel).scope(Scope::FIELD)
            .doc("Masks a JSON field when true; `field.name` and `field.value` are the field").example("field.name == 'ssn'"),
        types::key("function", Ty::Ref).doc("`path#export` of a hook that masks texts and fields")
            .example("hooks/redact.ts#maskCards"),
    ])
}
