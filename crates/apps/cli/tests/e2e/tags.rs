//! Namespaced tags at the command line (D1450, D1452, D1490): `-t 'owasp-*'` selects by a tag's
//! start, and `--by-tag owasp` prints the run's instances per tag after the totals, with the
//! registry's titles. Display only: the exit code stays the run's. JSON, CTRF, `JUnit`, HTML and
//! the snapshot carry the rollup of each known namespace present (D1498), and `vc report
//! --by-tag` rolls a stored run up by any namespace. A known namespace's unknown id is V4028.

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

#[tokio::test(flavor = "multi_thread")]
async fn the_reports_carry_the_known_namespaces_and_vc_report_rolls_up_any() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, CODED, SAFETY]);
    let output = project.run(&server.base_url(), &["--reporter", "json", "--report", "ctrf,junit"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", crate::said(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let summary: serde_json::Value = serde_json::from_str(stdout.lines().last().unwrap()).unwrap();
    let by_tag = &summary["byTag"];
    assert_eq!((by_tag[0]["namespace"].as_str(), by_tag.as_array().map(Vec::len)), (Some("owasp"), Some(1)));
    assert_eq!(by_tag[0]["rows"][0]["failed"], 1, "{by_tag}");
    let read = |file: &str| std::fs::read_to_string(project.path().join(".vibranium/reports/1").join(file)).unwrap();
    let ctrf: serde_json::Value = serde_json::from_str(&read("ctrf.json")).unwrap();
    assert_eq!(&ctrf["results"]["extra"]["byTag"], by_tag);
    let junit = read("junit.xml");
    assert!(junit.contains(r#"<property name="vc.tag.owasp-llm01.failed" value="1"/>"#), "{junit}");
    let output = project.vc(&["report", "--format", "ctrf", "--by-tag", "safety", "--out", "again"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let block: Vec<&str> = stdout.lines().skip(1).collect();
    assert_eq!(block, ["by tag (safety)", "  safety  4 tests · 5 instances · 4 passed · 1 failed"]);
    let again: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(project.path().join("again/ctrf.json")).unwrap()).unwrap();
    let namespaces: Vec<&str> =
        again["results"]["extra"]["byTag"].as_array().unwrap().iter().filter_map(|r| r["namespace"].as_str()).collect();
    assert_eq!(namespaces, ["owasp", "safety"]);
}

/// V4028: a known namespace's tag names one of its ids; `vc check` warns, showing the nearest id
/// as a suggested fix, which `--fix` leaves for you to write.
#[test]
fn a_known_namespaces_unknown_id_warns_v4028_with_the_nearest_id_suggested() {
    let wrong = "tests:\n  - id: keepsItsInstructions\n    call: coded#answer\n    tags: [owasp-llm7]\n";
    let project = Project::new(&[CONFIG, CODED, ("services/coded/drift.test.yaml", wrong)]);
    let output = project.vc(&["check"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(0), "a warning: {said}");
    assert!(said.contains("V4028") && said.contains("the `owasp` namespace has no id `llm7`"), "{said}");
    assert!(said.contains("fix: Write `owasp-llm07`"), "{said}");
    let output = project.vc(&["check", "--fix", "--yes"]).output().unwrap();
    let kept = std::fs::read_to_string(project.path().join("services/coded/drift.test.yaml")).unwrap();
    assert_eq!(kept, wrong, "a suggestion is not applied: {}", crate::said(&output));
}
