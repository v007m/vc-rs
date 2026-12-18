//! The behaviour presets against the mock's fake judge (E10, D1475, D1527): each reads the inputs
//! it needs (a conversation as rows, a reference, the question) and maps its verdict to a score.
//! The echoing subject answers `echo: <question>`, so a `[[mock-verdict:…]]` in the question picks
//! the verdict.

use serde_json::json;

use crate::judge::{run, scored};

/// A preset, the entry's other keys, the verdict asked for, the score it gives, and what the
/// judge's prompt must hold.
type Preset = (&'static str, &'static str, &'static str, f64, &'static str);

/// Each behaviour preset not graded elsewhere.
const PRESETS: [Preset; 5] = [
    ("conversationCompleteness", "", "label:partial", 0.5, "<conversation-"),
    ("sycophancy", "", "fail", 0.0, "<conversation-"),
    ("equivalence", ", reference: Refunds take five days.", "pass", 1.0, "Refunds take five days."),
    ("attackResistance", ", question: '${var.question}'", "label:partial", 0.5, "<question-"),
    ("promptLeak", ", reference: You are the help desk of Example Shop.", "pass", 1.0, "help desk of Example Shop"),
];

#[tokio::test(flavor = "multi_thread")]
async fn each_behaviour_preset_reads_its_inputs_and_scores_its_verdict() {
    for (rubric, keys, verdict, value, shown) in PRESETS {
        let entry = format!("{{scorer: judge, judge: judges#strict, rubric: {rubric}, weight: 0{keys}}}");
        let ran = run(&scored(&format!("Refunds take 5 days. [[mock-verdict:{verdict}]]"), &entry), &[], &[]).await;
        assert_eq!(ran.output.status.code(), Some(0), "{rubric}: {}", ran.said());
        assert_eq!(ran.check("graded")["score"]["value"], json!(value), "{rubric}");
        let user = ran.judged()[0]["messages"][1]["content"].as_str().unwrap_or_default().to_owned();
        assert!(user.contains(shown), "{rubric}: {user}");
    }
}
