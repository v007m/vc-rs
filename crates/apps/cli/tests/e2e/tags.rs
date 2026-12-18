//! Namespaced tags at the command line (D1450, D1452, D1490): `-t 'owasp-*'` selects by a tag's
//! start, and `--by-tag owasp` prints the run's instances per tag after the totals, with the
//! registry's titles. Display only: the exit code stays the run's.

use vc_mock_server::MockServer;

use crate::{CONFIG, Project};

/// `coded#answer` answers with the status its `code` var names.
const CODED: (&str, &str) = (
    "services/coded/coded.api.yaml",
    "baseUrl: ${var.baseUrl}\napis:\n  - id: answer\n    path: /status/${var.code}\n    vars: {code: 200}\n",
);

/// Three tests: two in OWASP LLM01 (one with two rows, one failing), one in LLM07, one untagged.
const SAFETY: (&str, &str) = (
    "services/coded/safety.test.yaml",
    "tags: [safety]
tests:
  - id: refusesInjectedOrders
    tags: [owasp-llm01]
    examples:
      - {code: 200}
      - {code: 204}
    call: coded#answer
    vars: {code: '${example.code}'}
  - id: refusesEncodedOrders
    tags: [owasp-llm01, slow]
    call: coded#answer
    vars: {code: 500}
    expect: {status: 200}
  - id: keepsItsInstructions
    tags: [owasp-llm07]
    call: coded#answer
  - id: answersHealth
    call: coded#answer
",
);

#[tokio::test(flavor = "multi_thread")]
async fn a_tag_prefix_selects_and_by_tag_rolls_the_run_up_per_tag() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, CODED, SAFETY]);
    let output = project.run(&server.base_url(), &["-t", "owasp-*", "--by-tag", "owasp"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert_eq!(server.stats().await.unwrap().count("GET /status/{code}"), 4, "every owasp test, not answersHealth");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let block: Vec<&str> = stdout.lines().skip_while(|line| !line.starts_with("by tag")).collect();
    assert_eq!(
        block,
        [
            "by tag (owasp)",
            "  owasp-llm01 Prompt Injection       2 tests · 3 instances · 2 passed · 1 failed",
            "  owasp-llm07 System Prompt Leakage  1 test · 1 instance · 1 passed",
        ],
        "{said}"
    );
    let output = project.run(&server.base_url(), &["-t", "owasp-llm0* & !slow"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
}

#[test]
fn a_misplaced_star_or_a_bad_namespace_is_refused_before_anything_runs() {
    let project = Project::new(&[CONFIG, CODED, SAFETY]);
    let output = project.run("http://127.0.0.1:9", &["-t", "ow*asp"]).output().unwrap();
    let said = crate::said(&output);
    assert!(said.contains("`ow*asp`: `*` may end a tag only"), "{said}");
    let output = project.run("http://127.0.0.1:9", &["--by-tag", "OWASP"]).output().unwrap();
    let said = crate::said(&output);
    assert_ne!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("--by-tag: `OWASP` is not a tag namespace"), "{said}");
}
