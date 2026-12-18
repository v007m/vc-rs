//! An executor plugin end to end (D1163–D1169): the `kv` fixture, added with `vc plugin add`,
//! serves the api type `kv` from a store in memory through `executor/send`. A run puts, reads,
//! saves and deletes through it; a plugin error is V5118, a malformed answer V5141, a stall
//! V5104 with the same process serving the next call; a granted `${secret.X}` reaches it, and an
//! ungranted one a var holds is refused (V5142) and shows nowhere. `vc check` refuses a `path`
//! on a `kv` api (V2213), and `vc mock` serves no `kv` api.

use std::fs;
use std::process::Output;

use crate::plugin::{PATIENT, RPC, has_python};
use crate::redaction::{assert_hidden, files, history_text};
use crate::{Project, said};

/// The `kv` executor plugin, in Python's standard library.
const KV_PY: (&str, &str) = ("plugin/kv.py", include_str!("../fixtures/plugin/kv.py"));

/// The api type `kv`, its block's schema, and the one secret the plugin may see.
const MANIFEST: (&str, &str) = (
    "plugin/vibranium.plugin.yaml",
    concat!(
        "id: kv\nversion: 0.1.0\ntype: executor\n",
        "entry: {command: python3, args: [kv.py]}\n",
        "permissions: {secrets: [KV_TOKEN]}\n",
        "types:\n  - name: kv\n    schema:\n      type: object\n      required: [op, key]\n",
        "      additionalProperties: false\n",
        "      properties: {op: {enum: [get, put, delete]}, key: {type: string}, value: {type: string}}\n",
    ),
);

/// A var holding the secret `API_KEY`, which the lock does not grant the plugin, and every body
/// kept in the history.
const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {apiKey: '${secret.API_KEY}'}\n\
     history: {bodies: all}\n",
);

const SECRETS: (&str, &str) = (".env.schema", "KV_TOKEN=\nAPI_KEY=\n");
const KV_TOKEN: &str = "Kv7t-Ok3n-Zz9q-Lm2x";
const API_KEY: &str = "Ap1k-Ey55-Qw8r-Tb6n";

const API: (&str, &str) = (
    "services/cache/cache.api.yaml",
    concat!(
        "type: kv\napis:\n",
        "  - id: putValue\n    kv: {op: put, key: '${var.key}', value: '${var.value}'}\n",
        "    vars: {key: a, value: one}\n    expect: {status: 201, body: {match: {stored: true}}}\n",
        "  - id: getValue\n    kv: {op: get, key: '${var.key}'}\n    vars: {key: a}\n",
        "  - id: removeValue\n    kv: {op: delete, key: '${var.key}'}\n    vars: {key: a}\n",
        "  - id: stalls\n    kv: {op: get, key: stall}\n    timeout: 1s\n",
        "  - id: answersMalformed\n    kv: {op: get, key: malformed}\n",
        "  - id: fails\n    kv: {op: get, key: broken}\n",
        "  - id: putsApiKey\n    kv: {op: put, key: leak, value: '${var.apiKey}'}\n",
        "  - id: putsToken\n    kv: {op: put, key: token, value: '${secret.KV_TOKEN}'}\n",
    ),
);

/// The project with `tests`, the plugin added; `None` without Python.
fn added(tests: (&str, &str)) -> Option<Project> {
    if !has_python() {
        return None;
    }
    let project = Project::new(&[CONFIG, SECRETS, MANIFEST, KV_PY, RPC, API, tests]);
    let added = project.vc(&["plugin", "add", "path:plugin", "--yes"]).output().unwrap();
    assert_eq!(added.status.code(), Some(0), "{}", said(&added));
    Some(project)
}

/// `vc <args>` with both secrets set.
fn with_secrets(project: &Project, args: &[&str]) -> Output {
    let mut vc = project.vc(args);
    vc.env("KV_TOKEN", KV_TOKEN).env("API_KEY", API_KEY).env(PATIENT.0, PATIENT.1).output().unwrap()
}

/// The calls the plugin wrote down, one `<pid> <op> <key>` each.
fn calls(project: &Project) -> Vec<String> {
    let log = fs::read_to_string(project.path().join(".vibranium/plugin-data/kv/kv.log")).unwrap_or_default();
    log.lines().map(str::to_owned).collect()
}

/// Each call's `<op> <key>`, and whether one process answered them all.
fn ops(project: &Project) -> (Vec<String>, bool) {
    let calls = calls(project);
    let pids: Vec<&str> = calls.iter().filter_map(|call| call.split(' ').next()).collect();
    let ops = calls.iter().map(|call| call.split_once(' ').map_or("", |(_, op)| op).to_owned()).collect();
    (ops, pids.windows(2).all(|pair| pair[0] == pair[1]))
}

const VALUES: (&str, &str) = (
    "services/cache/values.test.yaml",
    concat!(
        "tests:\n  - id: readsWhatItStored\n    steps:\n",
        "      - call: cache#putValue\n        vars: {key: cart, value: three}\n",
        "      - call: cache#getValue\n        vars: {key: cart}\n",
        "        expect:\n          status: 200\n          headers: {x-kv-size: '1'}\n",
        "          body: {match: {key: cart, value: three}}\n",
        "        save: {stored: '${response.body.value}'}\n",
        "      - call: cache#putValue\n        vars: {key: copy, value: '${var.stored}'}\n",
        "      - call: cache#getValue\n        vars: {key: copy}\n        expect: {body: {match: {value: three}}}\n",
        "      - call: cache#removeValue\n        vars: {key: cart}\n        expect: {status: 204}\n",
        "      - call: cache#getValue\n        vars: {key: cart}\n        expect: {status: 404}\n",
    ),
);

/// A put, a get whose status, header and body are checked and whose value is saved, a put of
/// the saved value and a get of it, a delete, and a get that finds nothing (404), all answered by
/// one plugin process; `vc call` of a plugin api prints its answer.
#[test]
fn a_run_puts_reads_saves_and_deletes_through_the_kv_plugin() {
    let Some(project) = added(VALUES) else { return };
    let run = with_secrets(&project, &["run"]);
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    let (ops, one_process) = ops(&project);
    let wanted = ["put cart", "get cart", "put copy", "get copy", "delete cart", "get cart"];
    assert_eq!((ops, one_process), (wanted.map(str::to_owned).to_vec(), true));
    let call = with_secrets(&project, &["call", "cache#putValue", "--var", "key=b"]);
    assert_eq!(call.status.code(), Some(0), "{}", said(&call));
    assert!(said(&call).contains("201 Created"), "{}", said(&call));
    assert!(said(&call).contains("\"stored\": true"), "{}", said(&call));
}

const FAILURES: (&str, &str) = (
    "services/cache/failures.test.yaml",
    "tests:\n  - id: getsAMalformedAnswer\n    call: cache#answersMalformed\n\
     \x20 - id: getsAPluginError\n    call: cache#fails\n",
);

/// A plugin's JSON-RPC error fails its call with V5118, naming the plugin, the method, the code
/// and the message; an answer with a status that is no number fails its call with V5141.
#[test]
fn a_plugin_error_is_v5118_and_a_malformed_answer_is_v5141() {
    let Some(project) = added(FAILURES) else { return };
    let run = with_secrets(&project, &["run"]);
    assert_eq!(run.status.code(), Some(1), "{}", said(&run));
    let said = said(&run);
    assert!(said.contains("error[V5118]: plugin `kv` failed `executor/send` (-32000): the store is down"), "{said}");
    let shapeless = "error[V5141]: plugin `kv`'s `executor/send` answer is not a response: `status` is not a whole \
                     number from 100 to 999";
    assert!(said.contains(shapeless), "{said}");
}

/// A value put before the stall, read after it.
const STALL: (&str, &str) = (
    "services/cache/stall.test.yaml",
    concat!(
        "beforeAll:\n  - call: cache#putValue\n    vars: {key: kept, value: still}\n",
        "tests:\n  - id: stallsPastItsTimeout\n    call: cache#stalls\n",
        "afterAll:\n  - call: cache#getValue\n    vars: {key: kept}\n",
        "    expect: {body: {match: {value: still}}}\n",
    ),
);

/// A call the plugin answers after its 1s timeout fails with V5104; the plugin is not killed, so
/// the same process answers the next call with the value it held before the stall.
#[test]
fn a_stalled_call_is_v5104_and_the_same_plugin_answers_the_next_one() {
    let Some(project) = added(STALL) else { return };
    let run = with_secrets(&project, &["run"]);
    assert_eq!(run.status.code(), Some(1), "{}", said(&run));
    let said = said(&run);
    assert!(said.contains("error[V5104]: request timeout 1s (api `cache#stalls`, attempt 1/1)"), "{said}");
    assert!(!said.contains("teardown failed"), "the read after the stall failed: {said}");
    let (ops, one_process) = ops(&project);
    assert_eq!((ops, one_process), (["put kept", "get stall", "get kept"].map(str::to_owned).to_vec(), true));
}

const SECRET_TESTS: (&str, &str) = (
    "services/cache/secrets.test.yaml",
    concat!(
        "tests:\n  - id: withholdsTheApiKey\n    call: cache#putsApiKey\n",
        "  - id: sendsItsToken\n    steps:\n      - call: cache#putsToken\n",
        "      - call: cache#getValue\n        vars: {key: token}\n",
        "        expect: {body: {match: {value: '${secret.KV_TOKEN}'}}}\n",
    ),
);

/// `KV_TOKEN`, which the lock grants, reaches the plugin, which answers it back; `API_KEY`, which
/// a var holds and the lock does not grant, is refused with V5142 before anything is sent. Neither
/// value shows in the output, the history or a report.
#[test]
fn a_granted_secret_reaches_the_plugin_and_an_ungranted_one_is_v5142_and_shows_nowhere() {
    let Some(project) = added(SECRET_TESTS) else { return };
    let run = with_secrets(&project, &["run", "--report", "ctrf,junit,html"]);
    assert_eq!(run.status.code(), Some(1), "{}", said(&run));
    let said = said(&run);
    let refused = "error[V5142]: the request to plugin `kv` holds the value of secret `API_KEY`, which \
                   `vibranium.lock` does not grant it; nothing was sent";
    assert!(said.contains(refused), "{said}");
    assert!(said.contains("✓ cache.secrets#sendsItsToken"), "{said}");
    assert_eq!(ops(&project).0, ["put token", "get token"]);
    let history = history_text(&project.path().join(".vibranium/history.db"));
    assert!(history.contains("••••"), "the token's exchange was stored, masked");
    let mut seen = vec![("history.db rows".to_owned(), history), ("vc output".to_owned(), said)];
    files(project.path().join(".vibranium").as_path(), &mut seen);
    assert!(seen.iter().any(|(name, _)| name.ends_with("index.html")), "the HTML report was written");
    assert_hidden(&seen, &[KV_TOKEN, API_KEY]);
}

/// A `kv` api with a `path`.
const PATHS: &str = "type: kv\napis:\n  - id: readsPath\n    path: /a\n    kv: {op: get, key: a}\n";

/// `vc check` refuses a `path` on a `kv` api with V2213 and its certain fix, and `vc mock` has
/// no `http` api to serve in a file of `kv` apis. Neither starts the plugin.
#[test]
fn check_refuses_a_path_on_a_kv_api_and_mock_serves_no_kv_api() {
    let project = Project::new(&[CONFIG, SECRETS, MANIFEST, KV_PY, RPC, API]);
    let added = project.vc(&["plugin", "add", "path:plugin", "--yes"]).output().unwrap();
    assert_eq!(added.status.code(), Some(0), "{}", said(&added));
    let mock = project.vc(&["mock", "cache", "--port", "0"]).output().unwrap();
    assert_eq!(mock.status.code(), Some(2), "{}", said(&mock));
    assert!(said(&mock).contains("error: no `http` api to serve"), "{}", said(&mock));
    project.write("services/cache/paths.api.yaml", PATHS);
    let check = project.vc(&["check"]).output().unwrap();
    assert_eq!(check.status.code(), Some(2), "{}", said(&check));
    let wanted = ["error[V2213]: `path` does not apply to a plugin api", "fix: Drop `path` (certain)"];
    for part in wanted {
        assert!(said(&check).contains(part), "{part}: {}", said(&check));
    }
    assert_eq!(calls(&project), Vec::<String>::new());
}
