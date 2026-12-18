//! `vc import dataset` in a project on disk: the dataset and its note through the compile guard,
//! `--replace`, `--out`, a Hugging Face folder with a real card, and the refusals that keep the
//! import inside the project.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vc_testkit::{FakeVcs, MemoryEnvironment};

use crate::{DatasetOptions, Engine, EngineBuilder, EngineError, ImportRequest};

const CONFIG: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";

/// The value of the secret `API_TOKEN`, which `.env.schema` declares.
const TOKEN: &str = "tok-5e3c7a9f-secret";

const ROWS: &str = "{\"prompt\": \"How do I bake bread?\", \"kind\": \"Cooking\"}\n{\"prompt\": \"Name a planet\", \"kind\": \"Science\"}\n";

const CARD: &str = "---\nlicense: mit\nextra_gated_prompt: Use it for testing only.\nconfigs:\n  - config_name: main\n    default: true\n    data_files:\n      - split: test\n        path: data/test-*.jsonl\n---\n# Sample\n";

/// A project at a temporary root with `files`, and its engine.
fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, Engine) {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    fs::write(root.join("vibranium.config.yaml"), CONFIG).unwrap();
    fs::write(root.join(".env.schema"), "API_TOKEN=\n").unwrap();
    for (path, text) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    let engine = EngineBuilder::new(root.clone())
        .vcs(Arc::new(FakeVcs::default()))
        .environment(Arc::new(MemoryEnvironment::new(&[("API_TOKEN", TOKEN)])))
        .build()
        .unwrap();
    (dir, root, engine)
}

fn request(engine: &Engine, root: &Path, source: &str, options: DatasetOptions) -> ImportRequest {
    let source = engine.spec_location(root, source).unwrap();
    ImportRequest { kind: "dataset".to_owned(), source, dataset: Some(options), ..ImportRequest::default() }
}

fn refusal(error: &EngineError) -> String {
    match error {
        EngineError::Edit { reason, help } => format!("{reason} | {}", help.as_deref().unwrap_or_default()),
        other => other.to_string(),
    }
}

#[tokio::test]
async fn a_file_becomes_a_dataset_and_its_note_written_once_and_over_only_with_replace() {
    let (_dir, root, engine) = project(&[("downloads/cooking.jsonl", ROWS)]);
    let options = DatasetOptions {
        tags: Some("kind".to_owned()),
        tag_prefix: Some("topic".to_owned()),
        ..DatasetOptions::default()
    };
    let asked = request(&engine, &root, "downloads/cooking.jsonl", options);
    let changes = engine.import(&asked).await.unwrap();
    let paths: Vec<&str> = changes.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["datasets/cooking.jsonl", "datasets/cooking.source.md"]);
    assert_eq!(changes.titles[0], "Import 2 of 2 rows from downloads/cooking.jsonl into datasets/cooking.jsonl");
    assert!(changes.titles.last().unwrap().contains("vc ships none of this data"), "{:?}", changes.titles);
    let shown = engine.dataset_rows(&changes).await;
    assert_eq!(shown.len(), 2);
    assert!(shown[0].starts_with("{\"prompt\":\"How do I bake bread?\""), "{shown:?}");
    engine.write(&changes).unwrap();
    let written = fs::read_to_string(root.join("datasets/cooking.jsonl")).unwrap();
    assert!(
        written
            .starts_with("{\"prompt\":\"How do I bake bread?\",\"kind\":\"Cooking\",\"tags\":[\"topic-cooking\"]}\n"),
        "{written}"
    );
    let error = engine.import(&asked).await.unwrap_err();
    assert_eq!(refusal(&error), "datasets/cooking.jsonl exists | give `--replace` to write over it");
    let options = DatasetOptions { replace: true, ..asked.dataset.clone().unwrap() };
    let replaced = ImportRequest { dataset: Some(options), ..asked };
    assert_eq!(engine.import(&replaced).await.unwrap().files.len(), 2);
}

#[tokio::test]
async fn the_dry_run_rows_are_masked_as_a_run_s_values_are() {
    let rows = format!("{{\"prompt\": \"use {TOKEN} here\", \"n\": 1}}\n{{\"prompt\": \"plain\"}}\n");
    let (_dir, root, engine) = project(&[("downloads/leaky.jsonl", &rows)]);
    let changes =
        engine.import(&request(&engine, &root, "downloads/leaky.jsonl", DatasetOptions::default())).await.unwrap();
    let shown = engine.dataset_rows(&changes).await;
    assert!(!shown.concat().contains(TOKEN), "{shown:?}");
    assert_eq!(shown, ["{\"prompt\":\"use •••• here\",\"n\":1}", "{\"prompt\":\"plain\"}"]);
}

#[tokio::test]
async fn a_sample_without_a_seed_gets_a_fresh_one_that_the_title_and_note_record() {
    let (_dir, root, engine) = project(&[("downloads/cooking.jsonl", ROWS)]);
    let options = DatasetOptions { sample: Some(1), ..DatasetOptions::default() };
    let changes = engine.import(&request(&engine, &root, "downloads/cooking.jsonl", options)).await.unwrap();
    let seed = changes.titles.iter().find_map(|title| title.strip_prefix("  seed: ")).unwrap();
    let seed = seed.split(' ').next().unwrap();
    assert!(changes.files[1].after.contains(&format!("- Seed: {seed}\n")), "{}", changes.files[1].after);
    assert!(changes.files[1].after.contains(&format!("--sample 1 --seed {seed}")));
}

#[tokio::test]
async fn a_hugging_face_folder_reads_its_yaml_card_and_the_default_config_s_test_split() {
    let files = [
        ("downloads/sample/README.md", CARD),
        ("downloads/sample/data/test-00000-of-00001.jsonl", ROWS),
        ("downloads/sample/data/train-00000-of-00001.jsonl", "{\"prompt\": \"x\"}\n"),
    ];
    let (_dir, root, engine) = project(&files);
    let changes = engine.import(&request(&engine, &root, "downloads/sample", DatasetOptions::default())).await.unwrap();
    assert_eq!(changes.files[0].path, "datasets/sample.jsonl");
    let note = &changes.files[1].after;
    for line in
        ["- Config: `main`; split: `test`", "- Licence: mit (from the card)", "- Gated terms: Use it for testing only."]
    {
        assert!(note.contains(line), "{line} in {note}");
    }
    assert!(!note.contains(root.to_str().unwrap()), "no absolute path: {note}");
}

#[tokio::test]
async fn out_must_be_a_jsonl_path_in_the_project() {
    let (_dir, root, engine) = project(&[("downloads/cooking.jsonl", ROWS)]);
    for out in ["../escaped.jsonl", "/tmp/escaped.jsonl", "services/../../escaped.jsonl"] {
        let options = DatasetOptions { out: Some(out.to_owned()), ..DatasetOptions::default() };
        let error = engine.import(&request(&engine, &root, "downloads/cooking.jsonl", options)).await.unwrap_err();
        assert_eq!(
            refusal(&error),
            format!(
                "`{out}` is not a path in the project | give `--out` a .jsonl path in the project, such as `datasets/rows.jsonl`"
            )
        );
    }
    let options = DatasetOptions { out: Some("services/llm/rows.jsonl".to_owned()), ..DatasetOptions::default() };
    let changes = engine.import(&request(&engine, &root, "downloads/cooking.jsonl", options)).await.unwrap();
    assert_eq!(changes.files[1].path, "services/llm/rows.source.md");
}

#[cfg(unix)]
#[tokio::test]
async fn a_source_outside_the_project_or_a_link_out_of_it_is_never_read() {
    let outside = tempfile::tempdir().unwrap();
    let secret = fs::canonicalize(outside.path()).unwrap().join("private.jsonl");
    fs::write(&secret, "{\"token\": \"outside-the-project\"}\n").unwrap();
    let (_dir, root, engine) = project(&[("downloads/sample/README.md", CARD)]);
    assert!(engine.spec_location(&root, "../private.jsonl").is_err(), "a path climbing out is refused");
    assert!(engine.spec_location(&root, secret.to_str().unwrap()).is_err(), "an absolute path outside is refused");
    std::os::unix::fs::symlink(&secret, root.join("downloads/linked.jsonl")).unwrap();
    let linked = ImportRequest {
        kind: "dataset".to_owned(),
        source: "downloads/linked.jsonl".to_owned(),
        dataset: Some(DatasetOptions::default()),
        ..ImportRequest::default()
    };
    let error = refusal(&engine.import(&linked).await.unwrap_err());
    assert!(error.contains("links to a file outside the project") && !error.contains("token"), "{error}");
    fs::create_dir_all(root.join("downloads/sample/data")).unwrap();
    std::os::unix::fs::symlink(&secret, root.join("downloads/sample/data/test-00000-of-00001.jsonl")).unwrap();
    let folder = ImportRequest { source: "downloads/sample".to_owned(), ..linked };
    let error = refusal(&engine.import(&folder).await.unwrap_err());
    assert!(error.contains("data/test-00000-of-00001.jsonl: links to a file outside the project"), "{error}");
    assert!(!error.contains("\"token\""), "{error}");
}

#[tokio::test]
async fn the_compile_guard_refuses_a_dataset_that_breaks_a_test_reading_it() {
    let test = "tests:\n  - id: answersEachPrompt\n    call: echo#send\n    examples: ${dataset.rows}\n    vars:\n      q: ${example.prompt}\n";
    let api = "baseUrl: http://localhost:1\napis:\n  - id: send\n    method: POST\n    path: /echo\n    vars: {q: x}\n    body: {q: '${var.q}'}\n";
    let files = [
        ("datasets/rows.jsonl", ROWS),
        ("services/echo/echo.api.yaml", api),
        ("services/echo/prompts.test.yaml", test),
        ("downloads/other.jsonl", "{\"question\": \"Why?\"}\n"),
    ];
    let (_dir, root, engine) = project(&files);
    let options = DatasetOptions { name: Some("rows".to_owned()), replace: true, ..DatasetOptions::default() };
    let asked = request(&engine, &root, "downloads/other.jsonl", options);
    let error = engine.import(&asked).await.unwrap_err();
    assert!(refusal(&error).starts_with("nothing was written: the change would add error[V2103]"), "{error:?}");
}
