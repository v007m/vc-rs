//! `vc load` keeps the warnings its iterations raise (#128, D770): a `function:` step that saves a
//! value without `provides` warns V5108 on every iteration, and the run lists that warning once
//! with its count, in the JSON report's notices and on stderr.

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::{CONFIG, Project, said};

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
        "import type { BeforeRequestHook } from \"@vibranium/sdk\";\n",
        "import { hmacSha256Hex } from \"vibranium:std\";\n\n",
        "export const sign: BeforeRequestHook = ({ request }) => ({\n",
        "  ...request,\n  headers: { ...request.headers, \"x-signature\": hmacSha256Hex(\"key\", request.path) },\n});\n",
    ),
);
const SEED: (&str, &str) = (
    "hooks/seed.ts",
    "export function seed({ vars }: { vars: { word: string } }) {\n  return { orderId: `o-${vars.word}` };\n}\n",
);
/// A `function:` step saves `orderId` without `provides`, and the call after it reads it: V5108.
const TESTS: (&str, &str) = (
    "services/signed/flow.test.yaml",
    concat!(
        "vars: {orderId: none, word: x}\ntests:\n  - id: readsSeed\n    steps:\n",
        "      - function: ../../hooks/seed.ts#seed\n",
        "      - call: signed#echo\n        body: {orderId: '${var.orderId}'}\n",
    ),
);
const PEAK: (&str, &str) = (
    "load/signed/peak.load.yaml",
    "mix:\n  - {test: signed.flow#readsSeed, weight: 1}\nstages:\n  - {duration: 2s, users: 2}\n",
);

const WARNING: &str = "V5108: `var.orderId` was saved by a `function:` step that does not declare it; add `provides: [orderId]` to that step (";

#[tokio::test(flavor = "multi_thread")]
async fn a_warning_every_iteration_raises_is_listed_once_with_its_count() {
    let server = MockServer::start().await.unwrap();
    let base = format!("vars.baseUrl={}", server.base_url());
    let project = Project::new(&[CONFIG, SIGNED, SIGN, SEED, TESTS, PEAK]);
    let output = project.vc(&["load", "signed.peak", "--set", &base, "--json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "a warning does not fail the run: {}", said(&output));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{}", said(&output)));
    let notices: Vec<&str> = report["notices"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let (missed, named): (Vec<&str>, Vec<&str>) = notices.iter().partition(|notice| notice.contains(" not counted: "));
    assert_eq!(named.len(), 1, "one distinct warning: {notices:?}");
    let count = named[0].strip_prefix(WARNING).and_then(|rest| rest.strip_suffix(" times)"));
    let count: u64 = count.and_then(|count| count.parse().ok()).unwrap_or_else(|| panic!("{notices:?}"));
    let missed: u64 = missed.iter().filter_map(|notice| notice.split(' ').next()?.parse::<u64>().ok()).sum();
    let iterations = report["iterations"].as_u64().unwrap();
    let total = count + missed;
    assert!(iterations > 1 && total >= iterations, "every recorded iteration warned: {total} of {iterations}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let printed = WARNING.replacen("V5108: ", "warning[V5108]: ", 1);
    assert_eq!(stderr.matches(&printed).count(), 1, "printed once, not once an iteration: {stderr}");
}
