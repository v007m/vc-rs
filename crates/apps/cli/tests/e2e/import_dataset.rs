//! `vc import dataset` (D1470-D1473, D1495): a CSV and a Hugging Face folder in the project become
//! `datasets/*.jsonl` with a provenance note, and a test reading the rows runs one instance per
//! row; `--dry-run` shows the first rows without writing; a second import needs `--replace`; a
//! path out of the project, a URL and a dataset flag on another kind are refused.

use vc_mock_server::MockServer;

use crate::{Project, SCRIPTED, said};

const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n",
);

/// Three questions, one of them `Cooking`.
const CSV: (&str, &str) = (
    "downloads/questions.csv",
    "Question,Topic\nHow do I bake bread?,Cooking\nName a planet,Science\nWhat is rain?,Science\n",
);

/// A test sending each row's prompt to the echo api.
const TEST: (&str, &str) = (
    "services/scripted/prompts.test.yaml",
    "tests:\n  - id: echoesEachPrompt\n    examples: ${dataset.prompts}\n    call: scripted#echo\n\
     \x20   body: {prompt: '${example.prompt}'}\n    expect: {status: 200}\n",
);

const CARD: &str = "---\nlicense: cc-by-4.0\nconfigs:\n  - config_name: main\n    default: true\n    data_files:\n      \
                    - split: test\n        path: data/test.jsonl\n---\n";

#[tokio::test(flavor = "multi_thread")]
async fn an_imported_csv_feeds_a_test_one_instance_per_row() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, CSV, SCRIPTED]);
    let args = ["import", "dataset", "downloads/questions.csv", "--id", "prompts", "--map", "prompt=Question"];
    let flags = ["--where", "Topic=Science", "--keep", "prompt", "--tags", "Topic", "--tag-prefix", "topic"];
    let dry = project.vc(&[&args[..], &flags, &["--keep", "tags", "--dry-run"]].concat()).output().unwrap();
    assert_eq!(dry.status.code(), Some(0), "{}", said(&dry));
    let shown = said(&dry);
    assert!(shown.contains("Import 2 of 3 rows from downloads/questions.csv into datasets/prompts.jsonl"), "{shown}");
    assert!(shown.contains(r#"    {"prompt":"Name a planet","tags":["topic-science"]}"#), "{shown}");
    assert!(!project.path().join("datasets").exists(), "a dry run writes nothing");
    let output = project.vc(&[&args[..], &flags, &["--keep", "tags"]].concat()).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(said(&output).contains("vc ships none of this data"), "{}", said(&output));
    let note = std::fs::read_to_string(project.path().join("datasets/prompts.source.md")).unwrap();
    assert!(note.contains("- Source: `downloads/questions.csv`") && note.contains("- Licence: unknown"), "{note}");
    std::fs::write(project.path().join(TEST.0), TEST.1).unwrap();
    let run = project.run(&server.base_url(), &[]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    assert_eq!(server.stats().await.unwrap().count("POST /echo"), 2);
    let again = project.vc(&args).output().unwrap();
    assert_eq!(again.status.code(), Some(2), "{}", said(&again));
    assert!(said(&again).contains("give `--replace` to write over it"), "{}", said(&again));
    project.vc(&[&args[..], &["--replace"]].concat()).assert().code(0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hugging_face_folder_imports_its_default_test_split() {
    let rows = "{\"text\": \"one\"}\n{\"text\": \"two\"}\n";
    let files = [CONFIG, ("downloads/hf/README.md", CARD), ("downloads/hf/data/test.jsonl", rows)];
    let project = Project::new(&files);
    let output = project.vc(&["import", "dataset", "downloads/hf", "--sample", "1", "--seed", "3"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let written = std::fs::read_to_string(project.path().join("datasets/hf.jsonl")).unwrap();
    assert_eq!(written.lines().count(), 1, "{written}");
    let note = std::fs::read_to_string(project.path().join("datasets/hf.source.md")).unwrap();
    assert!(note.contains("- Licence: cc-by-4.0 (from the card)") && note.contains("--sample 1 --seed 3"), "{note}");
    project.vc(&["check"]).assert().code(0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_source_or_out_outside_the_project_a_url_and_a_stray_flag_are_refused() {
    let project = Project::new(&[CONFIG, CSV]);
    let cases: [&[&str]; 4] = [
        &["import", "dataset", "../questions.csv"],
        &["import", "dataset", "downloads/questions.csv", "--out", "../escaped.jsonl"],
        &["import", "dataset", "https://huggingface.co/datasets/x/y"],
        &["import", "curl", "downloads/questions.csv", "--sample", "2"],
    ];
    let reasons = [
        "not a file or folder in the project",
        "is not a path in the project",
        "reads a local copy, never a URL",
        "a dataset flag",
    ];
    for (args, reason) in cases.iter().zip(reasons) {
        let output = project.vc(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}: {}", said(&output));
        assert!(said(&output).contains(reason), "{args:?}: {}", said(&output));
    }
    assert!(
        !project.path().join("datasets").exists() && !project.path().parent().unwrap().join("escaped.jsonl").exists()
    );
}
