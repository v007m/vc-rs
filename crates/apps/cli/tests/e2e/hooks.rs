//! Hooks (D172): a `beforeRequest` hook signs the request, a `function:` step saves a value, a
//! custom check judges the response, and a hook past its time or memory budget is stopped and
//! reported with its TypeScript line. With `limits.hookThreads: 2` (D325), a hook never waits behind
//! another that is still running.

use vc_mock_server::MockServer;

use crate::{CONFIG, Project, SCRIPTED, events, of_kind};

/// `signed#echo`, signed by `hooks/sign.ts#sign`.
const SIGNED: (&str, &str) = (
    "services/signed/signed.api.yaml",
    concat!(
        "baseUrl: ${var.baseUrl}\nbeforeRequest:\n  - function: ../../hooks/sign.ts#sign\n",
        "apis:\n  - id: echo\n    method: POST\n    path: /echo\n",
    ),
);

const SIGN: (&str, &str) = (
    "hooks/sign.ts",
    concat!(
        "import type { BeforeRequestHook } from \"@v007m/vibranium-sdk\";\n",
        "import { hmacSha256Hex } from \"vibranium:std\";\n",
        "import { header } from \"./names\";\n\n",
        "export const sign: BeforeRequestHook = ({ request }) => ({\n",
        "  ...request,\n",
        "  headers: { ...request.headers, [header]: hmacSha256Hex(\"key\", request.path) },\n",
        "});\n",
    ),
);

const NAMES: (&str, &str) = ("hooks/names.ts", "export const header: string = \"x-signature\";\n");

const SEED: (&str, &str) = (
    "hooks/seed.ts",
    "export function seed({ vars }: { vars: { word: string } }) {\n  return { orderId: `o-${vars.word}` };\n}\n",
);

const CHECKS: (&str, &str) = (
    "hooks/checks.ts",
    concat!(
        "type Echo = { body: { body: { orderId: string } } };\n",
        "export const echoed = ({ response }: { response: Echo }) =>\n",
        "  response.body.body.orderId === \"o-x\" || { pass: false, message: \"not echoed\" };\n",
    ),
);

#[tokio::test(flavor = "multi_thread")]
async fn hooks_sign_the_request_save_values_and_judge_the_response() {
    let server = MockServer::start().await.unwrap();
    let test = concat!(
        "tests:\n  - id: sendsSignedOrder\n    steps:\n",
        "      - function: ../../hooks/seed.ts#seed\n        saves: [orderId]\n",
        "      - call: signed#echo\n        body: {orderId: '${var.orderId}'}\n",
        "        expect:\n          custom:\n            - function: ../../hooks/checks.ts#echoed\n",
        "          cel:\n            signed: \"size(response.body.headers['x-signature']) == 64\"\n",
    );
    let files = [CONFIG, SIGNED, SIGN, NAMES, SEED, CHECKS, ("services/signed/flow.test.yaml", test)];
    let output = Project::new(&files).run(&server.base_url(), &[]).assert().get_output().clone();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
    assert_eq!(server.stats().await.unwrap().count("POST /echo"), 1);
}

/// The spin has the default 200 ms; the hog is a `function:` step whose own `timeout` (D192) is
/// long enough that only its memory budget can stop it, however loaded the machine is.
#[tokio::test(flavor = "multi_thread")]
async fn a_hook_past_its_time_or_memory_budget_is_stopped_with_its_line() {
    let server = MockServer::start().await.unwrap();
    let spin = "export function spin(): boolean {\n  let n: number = 0;\n  while (true) {\n    n++;\n  }\n}\n";
    let hog = "export function hog(): boolean {\n  const kept: number[][] = [];\n  for (;;) {\n    kept.push(new Array(1 << 16).fill(7));\n  }\n}\n";
    let test = concat!(
        "tests:\n  - id: spins\n    call: signed#echo\n",
        "    expect:\n      custom:\n        - function: ../../hooks/spin.ts#spin\n",
        "  - id: hogs\n    steps:\n      - function: ../../hooks/hog.ts#hog\n        timeout: 10s\n",
    );
    let files = [
        CONFIG,
        SIGNED,
        SIGN,
        NAMES,
        ("hooks/spin.ts", spin),
        ("hooks/hog.ts", hog),
        ("services/signed/budget.test.yaml", test),
    ];
    let output = Project::new(&files).run(&server.base_url(), &[]).assert().get_output().clone();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5116"), "{said}");
    let line = |limit: &str| {
        let stopped = format!("{limit} budget and was stopped (line ");
        said.split(stopped.as_str()).nth(1).and_then(|rest| rest.split(')').next()).map(str::to_owned)
    };
    assert_eq!(line("time").as_deref(), Some("3"), "a loop of plain arithmetic names its own line: {said}");
    assert!(matches!(line("memory").as_deref(), Some("3" | "4")), "the loop's TypeScript line: {said}");
}

const SIGN_KEY: &str = "Wm5c-Ry8d-Kp2t";

#[tokio::test(flavor = "multi_thread")]
async fn hooks_read_the_run_s_secrets_and_never_show_them() {
    let server = MockServer::start().await.unwrap();
    let sign = concat!(
        "import { hmacSha256Hex } from \"vibranium:std\";\n",
        "export const sign = ({ request }) =>\n",
        "  ({ ...request, headers: { ...request.headers, \"x-signature\": hmacSha256Hex(secret(\"SIGN_KEY\"), request.path) } });\n",
        "export const seed = () => ({ keyed: secret(\"SIGN_KEY\").length === 14 ? \"yes\" : \"no\" });\n",
    );
    let test = concat!(
        "tests:\n  - id: signsWithTheKey\n    steps:\n",
        "      - function: ../../hooks/sign.ts#seed\n        saves: [keyed]\n",
        "      - call: signed#echo\n        body: {keyed: '${var.keyed}'}\n",
        "        expect:\n          body: {match: {body.keyed: 'yes'}}\n",
        "          cel:\n            signed: \"size(response.body.headers['x-signature']) == 64\"\n",
    );
    let files = [
        CONFIG,
        SIGNED,
        ("hooks/sign.ts", sign),
        (".env.schema", "# the signing key\nSIGN_KEY=\n"),
        ("services/signed/keyed.test.yaml", test),
    ];
    let project = Project::new(&files);
    let mut vc = project.run(&server.base_url(), &[]);
    let output = vc.env("SIGN_KEY", SIGN_KEY).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(0), "the hooks read the key: {said}");
    assert!(!said.contains(SIGN_KEY), "{said}");
}

/// A value a reused test saves is declared by the `test:` step (D282); one a `function:` step
/// saves without `saves` is still V5108 when it is read (the file's `vars` let `vc check` pass).
#[tokio::test(flavor = "multi_thread")]
async fn only_an_undeclared_function_save_is_v5108_when_read() {
    let server = MockServer::start().await.unwrap();
    let test = concat!(
        "vars: {orderId: none}\ntests:\n  - id: makesOrder\n    reuseOnly: true\n    steps:\n",
        "      - call: signed#echo\n        body: {orderId: o-1}\n",
        "        save: {madeId: '${response.body.body.orderId}'}\n",
        "  - id: reusesTheOrder\n    steps:\n      - test: makesOrder\n",
        "      - call: signed#echo\n        body: {orderId: '${var.madeId}'}\n",
        "        expect:\n          body: {match: {body.orderId: o-1}}\n",
        "  - id: readsAnUndeclaredSeed\n    steps:\n",
        "      - function: ../../hooks/seed.ts#seed\n",
        "      - call: signed#echo\n        body: {orderId: '${var.orderId}'}\n",
    );
    let files = [CONFIG, SIGNED, SIGN, NAMES, SEED, ("services/signed/declared.test.yaml", test)];
    let output = Project::new(&files).run(&server.base_url(), &[]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert_eq!(said.matches("V5108").count(), 1, "only the function's undeclared `orderId`: {said}");
    assert!(said.contains("add `saves: [orderId]`"), "{said}");
    assert!(!said.contains("madeId` was saved"), "the reused test's save is declared: {said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_that_calls_console_log_fails_its_call_because_hooks_have_no_console_yet() {
    let server = MockServer::start().await.unwrap();
    let api = concat!(
        "baseUrl: ${var.baseUrl}\n",
        "apis:\n  - id: logged\n    method: GET\n    path: /echo\n",
        "    afterResponse:\n      - function: ../../hooks/log.ts#logStatus\n",
    );
    let log = "export function logStatus({ response }: { response: { status: number } }) {\n  console.log(response.status);\n}\n";
    let test = "tests:\n  - id: logsTheStatus\n    call: logged#logged\n";
    let files = [
        CONFIG,
        ("services/logged/logged.api.yaml", api),
        ("hooks/log.ts", log),
        ("services/logged/flow.test.yaml", test),
    ];
    let output = Project::new(&files).run(&server.base_url(), &[]).assert().get_output().clone();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5115"), "{said}");
    assert!(said.contains("console is not defined"), "{said}");
}

/// Two runtimes, and two tests run at once: `spins` holds one runtime for 3 s from the start,
/// while `answers` waits 500 ms on a call before its own hook. That hook runs on the other runtime,
/// so `answers` ends first; on one runtime it would wait for the spin and end after it.
#[tokio::test(flavor = "multi_thread")]
async fn with_two_hook_threads_a_hook_never_waits_for_a_busy_one() {
    let server = MockServer::start().await.unwrap();
    let config = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\nlimits:\n  hookThreads: 2\n";
    let hooks = concat!(
        "export function spin() {\n  const end = Date.now() + 3000;\n  while (Date.now() < end) {}\n  return {};\n}\n",
        "export function ok() {\n  return {};\n}\n",
    );
    let test = concat!(
        "tests:\n  - id: spins\n    steps:\n      - function: ../../hooks/busy.ts#spin\n        timeout: 10s\n",
        "  - id: answers\n    steps:\n      - call: scripted#slow\n        vars: {ms: 500}\n",
        "      - function: ../../hooks/busy.ts#ok\n        timeout: 10s\n",
    );
    let files = [
        ("vibranium.config.yaml", config),
        SCRIPTED,
        ("hooks/busy.ts", hooks),
        ("services/scripted/busy.test.yaml", test),
    ];
    let output =
        Project::new(&files).run(&server.base_url(), &["--concurrency", "2", "--reporter", "json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
    let events = events(&output.stdout);
    let finished: Vec<_> = of_kind(&events, "testFinished").iter().map(|event| event["test"].clone()).collect();
    assert_eq!(finished, ["scripted.busy#answers", "scripted.busy#spins"], "{events:#?}");
}
