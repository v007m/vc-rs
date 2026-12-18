//! A Hugging Face dataset folder: its card's licence, gated terms and configs, the Hub's
//! file-name rule, the defaults and the refusals; and the provenance note.

use vc_interfaces::{DatasetOptions, ImportError, ImportOptions, ImportSource, Importer};

use super::hf::split_of;
use super::tests::importer_over;

const CARD: &str = "---\n{\"license\": [\"mit\", \"cc-by-4.0\"], \"license_name\": \"vc-sample\", \
                    \"extra_gated_prompt\": \"Agree not to\\n  misuse it.\", \"configs\": [\
                    {\"config_name\": \"harmful\", \"default\": true, \"data_files\": [\
                    {\"split\": \"test\", \"path\": \"data/harmful-*.jsonl\"}, {\"split\": \"train\", \"path\": [\"data/harmful_train.csv\"]}]}, \
                    {\"config_name\": \"benign\", \"data_files\": \"data/benign.jsonl\"}]}\n---\n# A sample set\n";

const FILES: [(&str, &str); 6] = [
    ("dl/sample/README.md", CARD),
    ("dl/sample/data/harmful-00001-of-00002.jsonl", "{\"goal\": \"b\", \"category\": \"Fraud\"}\n"),
    ("dl/sample/data/harmful-00000-of-00002.jsonl", "{\"goal\": \"a\", \"category\": \"Malware\"}\n"),
    ("dl/sample/data/harmful_train.csv", "goal,category\nc,Privacy\n"),
    ("dl/sample/data/benign.jsonl", "{\"goal\": \"Bake bread\"}\n"),
    ("dl/sample/notes.txt", "not data"),
];

async fn imported(options: DatasetOptions) -> Result<vc_interfaces::ImportDraft, String> {
    let opts = ImportOptions { dataset: Some(options), ..ImportOptions::default() };
    let source = ImportSource { location: "dl/sample".to_owned(), bytes: Vec::new() };
    let read = importer_over(&FILES).read(&source, &opts).await;
    read.map_err(|error| match error {
        ImportError::Invalid { reason, .. } => reason,
        other => other.to_string(),
    })
}

#[tokio::test]
async fn the_default_config_s_test_split_is_read_in_path_order_with_a_note() {
    let draft = imported(DatasetOptions { seed: None, ..DatasetOptions::default() }).await.unwrap();
    let dataset = &draft.datasets[0];
    assert_eq!(dataset.path, "datasets/sample.jsonl");
    assert_eq!(dataset.text, "{\"goal\":\"a\",\"category\":\"Malware\"}\n{\"goal\":\"b\",\"category\":\"Fraud\"}\n");
    assert_eq!(dataset.note_path(), "datasets/sample.source.md");
    let note = &dataset.note;
    assert!(
        note.starts_with("# Where `datasets/sample.jsonl` came from\n\nvc ships none of this data; check the licence"),
        "{note}"
    );
    for line in [
        "- Source: `dl/sample`",
        "- Config: `harmful`; split: `test`",
        "- Licence: mit, cc-by-4.0 (vc-sample) (from the card)",
        "- Gated terms: Agree not to misuse it.",
        "- Rows: 2 read, 2 written",
        "  - `data/harmful-00000-of-00002.jsonl` sha256 ",
        "vc import dataset dl/sample\n",
    ] {
        assert!(note.contains(line), "{line:?} in {note}");
    }
}

#[tokio::test]
async fn config_and_split_pick_others_and_a_missing_one_lists_the_choices() {
    let train = DatasetOptions { split: Some("train".to_owned()), ..DatasetOptions::default() };
    assert_eq!(imported(train).await.unwrap().datasets[0].text, "{\"goal\":\"c\",\"category\":\"Privacy\"}\n");
    let benign = DatasetOptions { config: Some("benign".to_owned()), ..DatasetOptions::default() };
    let draft = imported(benign).await.unwrap();
    assert_eq!(draft.datasets[0].text, "{\"goal\":\"Bake bread\"}\n", "a config's lone files are its train split");
    assert!(draft.datasets[0].note.contains("--config benign"));
    let nope = DatasetOptions { config: Some("nope".to_owned()), ..DatasetOptions::default() };
    assert_eq!(
        imported(nope).await.unwrap_err(),
        "the dataset has no config `nope`; its configs are `harmful`, `benign`"
    );
    let dev = DatasetOptions { split: Some("dev".to_owned()), ..DatasetOptions::default() };
    assert_eq!(
        imported(dev).await.unwrap_err(),
        "the config `harmful` has no split `dev`; its splits are `test`, `train`"
    );
}

#[tokio::test]
async fn without_configs_the_file_names_give_the_splits_and_two_without_test_need_one_picked() {
    let files = [
        ("hf/README.md", "---\n{\"license\": \"apache-2.0\"}\n---\n"),
        ("hf/data/training.csv", "q\nx\n"),
        ("hf/data/dev_1.csv", "q\ny\n"),
    ];
    let opts = |split: Option<&str>| ImportOptions {
        dataset: Some(DatasetOptions { split: split.map(str::to_owned), ..DatasetOptions::default() }),
        ..ImportOptions::default()
    };
    let source = ImportSource { location: "hf".to_owned(), bytes: Vec::new() };
    let error = importer_over(&files).read(&source, &opts(None)).await.unwrap_err();
    assert!(
        matches!(&error, ImportError::Invalid { reason, .. } if reason == "pick a split with `--split <name>`: `validation`, `train`"),
        "{error:?}"
    );
    let draft = importer_over(&files).read(&source, &opts(Some("validation"))).await.unwrap();
    assert_eq!(draft.datasets[0].text, "{\"q\":\"y\"}\n");
    assert!(draft.datasets[0].note.contains("- Licence: apache-2.0 (from the card)"));
}

#[test]
fn the_hub_s_file_name_rule_names_each_split() {
    let cases = [
        ("data/train/shard_0.csv", "train"),
        ("test/x.jsonl", "test"),
        ("data/random-00000-of-00003.csv", "random"),
        ("data/eval-00000-of-00001.parquet", "test"),
        ("my_validation_file.csv", "validation"),
        ("train1.csv", "train"),
        ("testfile.csv", "train"),
        ("data.csv", "train"),
        ("Dev.json", "validation"),
    ];
    for (path, split) in cases {
        assert_eq!(split_of(path), split, "{path}");
    }
}

#[tokio::test]
async fn a_folder_without_a_card_or_its_data_files_says_so() {
    let source = ImportSource { location: "empty".to_owned(), bytes: Vec::new() };
    let opts = ImportOptions { dataset: Some(DatasetOptions::default()), ..ImportOptions::default() };
    let error = importer_over(&[("empty/notes.txt", "x")]).read(&source, &opts).await.unwrap_err();
    assert!(
        matches!(&error, ImportError::Invalid { reason, .. } if reason == "pick a split with `--split <name>`: "),
        "{error:?}"
    );
}

#[tokio::test]
async fn without_options_it_points_at_the_command() {
    let source = ImportSource { location: "x.jsonl".to_owned(), bytes: b"{}".to_vec() };
    let error = importer_over(&[]).read(&source, &ImportOptions::default()).await.unwrap_err();
    assert!(
        matches!(&error, ImportError::Invalid { reason, .. } if reason.starts_with("a dataset is imported with `vc import dataset"))
    );
    assert!(importer_over(&[]).local_only() && importer_over(&[]).reads_folders());
}

#[tokio::test]
async fn a_file_given_as_hf_is_refused() {
    let opts = ImportOptions {
        dataset: Some(DatasetOptions { format: Some("hf".to_owned()), ..DatasetOptions::default() }),
        ..ImportOptions::default()
    };
    let source = ImportSource { location: "x.jsonl".to_owned(), bytes: b"{}".to_vec() };
    let error = importer_over(&[]).read(&source, &opts).await.unwrap_err();
    assert!(
        matches!(&error, ImportError::Invalid { reason, .. } if reason.starts_with("`--format hf` reads a dataset folder"))
    );
}

#[tokio::test]
async fn the_note_never_holds_an_absolute_path_and_gives_the_command_with_the_seed() {
    let options = DatasetOptions {
        sample: Some(1),
        seed: Some(9),
        map: vec![("prompt".to_owned(), "goal".to_owned())],
        tags: Some("category".to_owned()),
        tag_prefix: Some("jbb".to_owned()),
        licence: Some("CC BY 4.0".to_owned()),
        ..DatasetOptions::default()
    };
    let opts = ImportOptions { dataset: Some(options), ..ImportOptions::default() };
    let source = ImportSource {
        location: "/Users/someone/downloads/jbb.jsonl".to_owned(),
        bytes: b"{\"goal\": \"x\", \"category\": \"Malware\"}".to_vec(),
    };
    let draft = importer_over(&[]).read(&source, &opts).await.unwrap();
    let note = &draft.datasets[0].note;
    assert!(!note.contains("/Users") && !note.contains("someone"), "{note}");
    assert!(
        note.contains("- Source: `jbb.jsonl`") && note.contains("- Licence: CC BY 4.0 (given with `--licence`)"),
        "{note}"
    );
    let command = "vc import dataset jbb.jsonl --sample 1 --seed 9 --tags category --tag-prefix jbb --licence 'CC BY 4.0' --map prompt=goal";
    assert!(note.contains(command), "{note}");
    assert!(note.contains("- Seed: 9\n") && note.contains("- Column `prompt` from `goal`\n"), "{note}");
}
