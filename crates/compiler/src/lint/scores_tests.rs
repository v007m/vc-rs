use vc_diagnostics::{Code, Diagnostic};

use crate::testing::feed;

/// The V4024 warnings of an `ai` api whose `expect.scores` holds `judged: entry`, on line 9.
fn warnings(entry: &str) -> Vec<Diagnostic> {
    let apis = format!(
        "baseUrl: ${{var.apiUrl}}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n    ai: {{format: openai-chat}}\n    expect:\n      scores:\n        judged: {entry}\n"
    );
    let compiled = feed(&apis, "tests: []\n");
    assert!(compiled.program.is_some(), "{:?}", compiled.diagnostics);
    compiled.diagnostics.iter().filter(|found| found.code == Code::V4024).cloned().collect()
}

#[test]
fn a_threshold_beside_weight_zero_is_v4024_at_the_threshold() {
    let found = warnings("{scorer: match, value: refund, threshold: 0.8, weight: 0}");
    let [warning] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(warning.message, "`threshold` beside `weight: 0` gates nothing");
    assert_eq!((warning.primary.span.start.line, warning.secondary.len()), (9, 1));
    assert!(warning.fixes.is_empty(), "{warning:?}");
    assert_eq!(warning.help, ["remove `weight: 0` to gate, or `threshold` to measure only"]);
}

#[test]
fn a_gating_or_a_measured_only_entry_is_not_reported() {
    let entries = [
        "{scorer: match, value: refund, threshold: 0.8}",
        "{scorer: match, value: refund, threshold: 0.8, weight: 0.5}",
        "{scorer: match, value: refund, weight: 0}",
        "{scorer: match, value: refund}",
    ];
    for entry in entries {
        assert_eq!(warnings(entry), [], "{entry}");
    }
}
