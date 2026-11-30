//! `vc load` keeps the warnings its iterations raise (#128, D770): a `graphql` api whose 200
//! carries errors warns V5128 on every call, and the run lists that warning once with its
//! count, in the JSON report's notices and on stderr.

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::{CONFIG, Project, said};

/// `accounts#getSecretNote` answers partial data with one `FORBIDDEN` error.
const APIS: (&str, &str) = (
    "services/accounts/accounts.api.yaml",
    concat!(
        "type: graphql\nbaseUrl: ${var.baseUrl}\ngraphql:\n  path: /graphql/reply\napis:\n",
        "  - id: getSecretNote\n    body:\n      query: 'query Q($reply: JSON) { user { secretNote } }'\n",
        "      variables:\n        reply:\n          data: {user: {secretNote: null}}\n",
        "          errors: [{message: secretNote is not allowed, path: [user, secretNote], extensions: {code: FORBIDDEN}}]\n",
    ),
);
const TESTS: (&str, &str) =
    ("services/accounts/notes.test.yaml", "tests:\n  - id: readsNote\n    call: accounts#getSecretNote\n");
const PEAK: (&str, &str) = (
    "load/accounts/peak.load.yaml",
    "mix:\n  - {test: accounts.notes#readsNote, weight: 1}\nstages:\n  - {duration: 2s, users: 2}\n",
);

const WARNING: &str =
    "V5128: The response has GraphQL errors: FORBIDDEN at user.secretNote: secretNote is not allowed (";

#[tokio::test(flavor = "multi_thread")]
async fn a_warning_every_iteration_raises_is_listed_once_with_its_count() {
    let server = MockServer::start().await.unwrap();
    let base = format!("vars.baseUrl={}", server.base_url());
    let project = Project::new(&[CONFIG, APIS, TESTS, PEAK]);
    let output = project.vc(&["load", "accounts.peak", "--set", &base, "--json"]).output().unwrap();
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
    let printed = WARNING.replacen("V5128: ", "warning[V5128]: ", 1);
    assert_eq!(stderr.matches(&printed).count(), 1, "printed once, not once an iteration: {stderr}");
}
