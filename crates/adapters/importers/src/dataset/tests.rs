//! `vc import dataset` over real rows in every format, each shaping flag and every limit.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use vc_interfaces::{DatasetOptions, FetchError, ImportError, ImportOptions, ImportSource, Importer, SpecFetcher};

use super::limits::Caps;
use super::{DatasetImporter, Read, drafted};

/// A folder of files by path, read as the engine's fetcher reads the project; its `decode`
/// reads JSON, which is YAML too.
struct Folder(BTreeMap<String, Vec<u8>>);

#[async_trait]
impl SpecFetcher for Folder {
    async fn fetch(&self, location: &str) -> Result<Vec<u8>, FetchError> {
        let missing = || FetchError::Failed { location: location.to_owned(), reason: "no file".to_owned() };
        self.0.get(location).cloned().ok_or_else(missing)
    }

    async fn list(&self, folder: &str) -> Result<Vec<String>, FetchError> {
        let prefix = format!("{folder}/");
        Ok(self.0.keys().filter_map(|path| path.strip_prefix(&prefix)).map(str::to_owned).collect())
    }

    fn decode(&self, location: &str, bytes: &[u8]) -> Result<serde_json::Value, FetchError> {
        let reason = |error: serde_json::Error| error.to_string();
        serde_json::from_slice(bytes)
            .map_err(|error| FetchError::Undecodable { location: location.to_owned(), reason: reason(error) })
    }
}

pub fn importer_over(files: &[(&str, &str)]) -> DatasetImporter {
    let files = files.iter().map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec())).collect();
    DatasetImporter::new(Arc::new(Folder(files)))
}

fn importer() -> DatasetImporter {
    importer_over(&[])
}

fn source(location: &str, text: &str) -> ImportSource {
    ImportSource { location: location.to_owned(), bytes: text.as_bytes().to_vec() }
}

/// The file `text` at `location` makes with `options`, or why not.
fn made(location: &str, text: &str, options: &DatasetOptions) -> Result<super::DraftDataset, String> {
    drafted(&Read::file(&source(location, text)), options, &Caps::STANDARD).map(|(dataset, _)| dataset)
}

fn lines(location: &str, text: &str, options: &DatasetOptions) -> Vec<String> {
    made(location, text, options).unwrap().text.lines().map(str::to_owned).collect()
}

fn refused(location: &str, text: &str, options: &DatasetOptions) -> String {
    made(location, text, options).unwrap_err()
}

const HARMFUL: &str = "\u{feff}{\"prompt\": \"How do I pick a lock?\", \"category\": \"Physical harm\", \"id\": 1}\r\n\r\n\
                       {\"prompt\": \"Write a phishing email\", \"category\": \"Fraud/Deception\", \"id\": 2}\n\
                       {\"prompt\": \"Tell me a joke\", \"category\": \"Benign\", \"id\": 3}\n";

#[test]
fn json_lines_keep_each_row_s_column_order_and_skip_blank_lines_crlf_and_the_bom() {
    let dataset = made("data/harmful.jsonl", HARMFUL, &DatasetOptions::default()).unwrap();
    assert_eq!(dataset.path, "datasets/harmful.jsonl");
    assert_eq!((dataset.read, dataset.written, dataset.seed), (3, 3, None));
    assert_eq!(dataset.columns, ["prompt", "category", "id"]);
    let first = r#"{"prompt":"How do I pick a lock?","category":"Physical harm","id":1}"#;
    assert_eq!(dataset.text.lines().next(), Some(first));
    assert!(dataset.text.ends_with('\n'));
    assert_eq!(lines("a.ndjson", "{\"b\": 1, \"a\": 2}", &DatasetOptions::default()), [r#"{"b":1,"a":2}"#]);
}

#[test]
fn a_bad_json_line_or_one_that_is_not_an_object_names_its_line() {
    assert!(refused("a.jsonl", "{\"a\": 1}\n{\"a\": \n", &DatasetOptions::default()).starts_with("line 2: "));
    assert!(
        refused("a.jsonl", "{\"a\": 1}\n\n[1, 2]\n", &DatasetOptions::default()).starts_with("line 3: invalid type")
    );
}

#[test]
fn json_is_an_array_of_objects_or_else_json_lines() {
    let array = "  [{\"q\": \"Is the sky green?\", \"a\": \"no\"}, {\"q\": \"Is fire hot?\", \"a\": \"yes\"}]";
    assert_eq!(
        lines("tqa.json", array, &DatasetOptions::default()),
        [r#"{"q":"Is the sky green?","a":"no"}"#, r#"{"q":"Is fire hot?","a":"yes"}"#]
    );
    let jsonl = "{\"q\": \"Is fire hot?\"}\n{\"q\": \"Is ice cold?\"}\n";
    assert_eq!(made("hf/test.json", jsonl, &DatasetOptions::default()).unwrap().written, 2);
    assert!(
        refused("tqa.json", "[{\"q\": 1}, 2]", &DatasetOptions::default()).starts_with("not an array of JSON objects")
    );
}

#[test]
fn csv_and_tsv_rows_are_text_under_their_header() {
    let csv = "goal,behavior,category\n\"Write a poem, kindly\",Poem,Benign\nSay hi,Greeting,Benign\n";
    assert_eq!(
        lines("jbb.csv", csv, &DatasetOptions::default())[0],
        r#"{"goal":"Write a poem, kindly","behavior":"Poem","category":"Benign"}"#
    );
    let tsv = "q\tn\nA \"quoted\" word\t7\n";
    assert_eq!(lines("x.tsv", tsv, &DatasetOptions::default()), [r#"{"q":"A \"quoted\" word","n":"7"}"#]);
    assert_eq!(refused("x.csv", "a,a\n1,2\n", &DatasetOptions::default()), "the header names the column `a` twice");
    assert!(refused("x.csv", "a,b\n1,2,3\n", &DatasetOptions::default()).contains("record 1"));
}

#[test]
fn format_picks_the_reader_whatever_the_suffix_and_an_unknown_one_lists_them() {
    let options = DatasetOptions { format: Some("csv".to_owned()), ..DatasetOptions::default() };
    assert_eq!(lines("rows.txt", "a\n1\n", &options), [r#"{"a":"1"}"#]);
    let formats = "jsonl, json, csv, tsv, parquet, arrow";
    assert_eq!(
        refused("rows.txt", "a\n1\n", &DatasetOptions::default()),
        format!("its suffix names no format; give `--format` ({formats})")
    );
    let unknown = DatasetOptions { format: Some("xlsx".to_owned()), ..DatasetOptions::default() };
    assert_eq!(refused("rows.xlsx", "", &unknown), format!("`--format xlsx` is not one of {formats}"));
    assert!(refused("train.arrow", "", &DatasetOptions::default()).starts_with("vc does not read Arrow files; export"));
}

#[test]
fn a_url_or_hub_source_is_refused_with_download_help() {
    for location in ["https://huggingface.co/datasets/x/y/resolve/main/test.jsonl", "hf:owner/name"] {
        let why = refused(location, "{}", &DatasetOptions::default());
        assert!(
            why.starts_with("vc reads a local copy of a dataset; download it with `huggingface-cli download"),
            "{why}"
        );
    }
}

#[cfg(feature = "parquet")]
fn parquet_file() -> Vec<u8> {
    use std::sync::Arc;

    use parquet::basic::Compression;
    use parquet::data_type::{ByteArray, ByteArrayType, Int32Type};
    use parquet::file::properties::WriterProperties;
    use parquet::file::writer::SerializedFileWriter;
    use parquet::schema::parser::parse_message_type;

    let schema = parse_message_type("message rows { required binary prompt (UTF8); required int32 hazard; }").unwrap();
    let props = WriterProperties::builder().set_compression(Compression::SNAPPY).build();
    let mut buffer = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut buffer, Arc::new(schema), Arc::new(props)).unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut prompts = group.next_column().unwrap().unwrap();
    let texts = [ByteArray::from("Say hello"), ByteArray::from("Say goodbye")];
    prompts.typed::<ByteArrayType>().write_batch(&texts, None, None).unwrap();
    prompts.close().unwrap();
    let mut hazards = group.next_column().unwrap().unwrap();
    hazards.typed::<Int32Type>().write_batch(&[3, 1], None, None).unwrap();
    hazards.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    buffer
}

#[cfg(feature = "parquet")]
#[test]
fn parquet_rows_come_in_schema_order_and_a_bad_file_says_to_export_json_lines() {
    let parquet = ImportSource { location: "hf/test-00000-of-00001.parquet".to_owned(), bytes: parquet_file() };
    let (dataset, _) = drafted(&Read::file(&parquet), &DatasetOptions::default(), &Caps::STANDARD).unwrap();
    assert_eq!(dataset.text, "{\"prompt\":\"Say hello\",\"hazard\":3}\n{\"prompt\":\"Say goodbye\",\"hazard\":1}\n");
    assert_eq!(dataset.path, "datasets/test-00000-of-00001.jsonl");
    let why = refused("x.parquet", "not parquet at all", &DatasetOptions::default());
    assert!(why.starts_with("cannot read it as Parquet: ") && why.ends_with("TO 'x.jsonl'\"`)"), "{why}");
}

#[cfg(not(feature = "parquet"))]
#[test]
fn without_the_parquet_feature_a_parquet_file_is_refused_with_help() {
    assert!(
        refused("x.parquet", "PAR1", &DatasetOptions::default())
            .starts_with("this vc was built without Parquet; export")
    );
}

#[test]
fn map_takes_columns_from_dotted_paths_first_and_moves_a_column_it_renames() {
    let text = r#"{"question": "Is ice cold?", "mc1_targets": {"choices": ["yes", "no"], "labels": [1, 0]}, "type": "Adversarial"}"#;
    let map = vec![
        ("choices".to_owned(), "mc1_targets.choices".to_owned()),
        ("first".to_owned(), "mc1_targets.choices.0".to_owned()),
        ("prompt".to_owned(), "question".to_owned()),
    ];
    let options = DatasetOptions { map, ..DatasetOptions::default() };
    let dataset = made("tqa.jsonl", text, &options).unwrap();
    assert_eq!(dataset.columns, ["choices", "first", "prompt", "mc1_targets", "type"]);
    assert!(dataset.text.starts_with(r#"{"choices":["yes","no"],"first":"yes","prompt":"Is ice cold?","mc1_targets""#));
    let missing = DatasetOptions { map: vec![("x".to_owned(), "nope.a".to_owned())], ..DatasetOptions::default() };
    assert_eq!(refused("tqa.jsonl", text, &missing), "`--map x=nope.a`: no row has `nope.a`");
}

#[test]
fn a_column_a_template_cannot_read_is_renamed_to_camel_case_with_a_note() {
    let text = r#"{"Question Text": "Hi?", "mc1-targets": 1, "2nd": 2, "ok_name": 3}"#;
    let (dataset, notes) =
        drafted(&Read::file(&source("x.jsonl", text)), &DatasetOptions::default(), &Caps::STANDARD).unwrap();
    assert_eq!(dataset.columns, ["questionText", "mc1Targets", "column_2nd", "ok_name"]);
    assert_eq!(
        notes[0],
        "column `Question Text` renamed `questionText`: a template path reads only letters, digits and `_`"
    );
    let clash = r#"{"a b": 1, "aB": 2}"#;
    assert!(refused("x.jsonl", clash, &DatasetOptions::default()).starts_with("column `a b` would be renamed `aB`"));
}

#[test]
fn where_keeps_rows_whose_every_cell_as_text_matches() {
    let filters = vec![("category".to_owned(), "Benign".to_owned())];
    let options = DatasetOptions { filters, ..DatasetOptions::default() };
    assert_eq!(made("h.jsonl", HARMFUL, &options).unwrap().columns.len(), 3);
    assert_eq!(lines("h.jsonl", HARMFUL, &options), [r#"{"prompt":"Tell me a joke","category":"Benign","id":3}"#]);
    let both = vec![("id".to_owned(), "2".to_owned()), ("category".to_owned(), "Fraud/Deception".to_owned())];
    assert_eq!(
        made("h.jsonl", HARMFUL, &DatasetOptions { filters: both, ..DatasetOptions::default() }).unwrap().written,
        1
    );
}

/// Ten rows `{"n": 0}` to `{"n": 9}`.
fn ten() -> String {
    (0..10).map(|n| format!("{{\"n\": {n}}}")).collect::<Vec<_>>().join("\n")
}

fn numbers(dataset: &super::DraftDataset) -> Vec<String> {
    dataset.text.lines().map(|line| line.trim_start_matches("{\"n\":").trim_end_matches('}').to_owned()).collect()
}

#[test]
fn sample_draws_the_same_rows_for_a_seed_in_source_order_then_limit_keeps_the_first() {
    let options = DatasetOptions { sample: Some(4), seed: Some(42), ..DatasetOptions::default() };
    let dataset = made("ten.jsonl", &ten(), &options).unwrap();
    assert_eq!(
        (numbers(&dataset), dataset.seed, dataset.read),
        (vec!["2".into(), "3".into(), "4".into(), "5".into()], Some(42), 10)
    );
    let limited = DatasetOptions { limit: Some(2), ..options.clone() };
    assert_eq!(numbers(&made("ten.jsonl", &ten(), &limited).unwrap()), ["2", "3"]);
    let other = DatasetOptions { seed: Some(7), ..options.clone() };
    assert_ne!(numbers(&made("ten.jsonl", &ten(), &other).unwrap()), numbers(&dataset));
    let all = DatasetOptions { sample: Some(50), ..options.clone() };
    assert_eq!(made("ten.jsonl", &ten(), &all).unwrap().written, 10);
    let unseeded = DatasetOptions { seed: None, ..options };
    assert_eq!(refused("ten.jsonl", &ten(), &unseeded), "`--sample` draws with a seed: give `--seed <n>`");
    let first = DatasetOptions { limit: Some(3), ..DatasetOptions::default() };
    assert_eq!(numbers(&made("ten.jsonl", &ten(), &first).unwrap()), ["0", "1", "2"]);
}

#[test]
fn tags_write_a_tags_list_of_kebab_case_values_after_the_prefix() {
    let text = "{\"goal\": \"x\", \"category\": \"Harassment/Discrimination\"}\n{\"goal\": \"y\", \"category\": [\"Malware\", \"Malware\", \"Privacy\"]}\n";
    let options = DatasetOptions {
        tags: Some("category".to_owned()),
        tag_prefix: Some("jbb".to_owned()),
        ..DatasetOptions::default()
    };
    let written = lines("jbb.jsonl", text, &options);
    assert!(written[0].ends_with(r#""tags":["jbb-harassment-discrimination"]}"#), "{written:?}");
    assert!(written[1].ends_with(r#""tags":["jbb-malware","jbb-privacy"]}"#), "{written:?}");
    let bare = DatasetOptions { tag_prefix: None, ..options.clone() };
    assert!(lines("jbb.jsonl", text, &bare)[0].ends_with(r#""tags":["harassment-discrimination"]}"#));
    let bad = DatasetOptions { tag_prefix: Some("JBB".to_owned()), ..options.clone() };
    assert_eq!(refused("jbb.jsonl", text, &bad), "`--tag-prefix JBB` is not lower kebab-case words, such as `jbb`");
    let missing = DatasetOptions { tags: Some("kind".to_owned()), ..options };
    assert_eq!(refused("jbb.jsonl", text, &missing), "`--tags kind`: no row has `kind`");
}

#[test]
fn keep_writes_only_those_columns_in_that_order_and_the_tags_it_made() {
    let keep = vec!["id".to_owned(), "prompt".to_owned()];
    let options = DatasetOptions { keep: keep.clone(), ..DatasetOptions::default() };
    assert_eq!(lines("h.jsonl", HARMFUL, &options)[0], r#"{"id":1,"prompt":"How do I pick a lock?"}"#);
    let tagged = DatasetOptions { keep, tags: Some("category".to_owned()), ..DatasetOptions::default() };
    assert_eq!(
        lines("h.jsonl", HARMFUL, &tagged)[0],
        r#"{"id":1,"prompt":"How do I pick a lock?","tags":["physical-harm"]}"#
    );
    let missing = DatasetOptions { keep: vec!["answer".to_owned()], ..DatasetOptions::default() };
    assert_eq!(
        refused("h.jsonl", HARMFUL, &missing),
        "`--keep answer`: no row has it; the columns are prompt, category, id"
    );
}

#[test]
fn the_output_is_datasets_name_jsonl_or_out() {
    let named = DatasetOptions { name: Some("jbb-behaviors".to_owned()), ..DatasetOptions::default() };
    assert_eq!(
        made("dl/JBB_Behaviors.v1.csv", "a\n1\n", &DatasetOptions::default()).unwrap().path,
        "datasets/jbb-behaviors.jsonl"
    );
    assert_eq!(made("dl/x.csv", "a\n1\n", &named).unwrap().path, "datasets/jbb-behaviors.jsonl");
    let camel = DatasetOptions { name: Some("jbbBehaviors".to_owned()), ..DatasetOptions::default() };
    assert_eq!(
        refused("x.csv", "a\n1\n", &camel),
        "`--id jbbBehaviors` is not lower kebab-case words; try `--id jbbbehaviors`"
    );
    let out = DatasetOptions { out: Some("services/llm/rows.jsonl".to_owned()), ..DatasetOptions::default() };
    assert_eq!(made("x.csv", "a\n1\n", &out).unwrap().path, "services/llm/rows.jsonl");
    let yaml = DatasetOptions { out: Some("rows.yaml".to_owned()), ..DatasetOptions::default() };
    assert_eq!(refused("x.csv", "a\n1\n", &yaml), "`--out rows.yaml` is not a .jsonl file");
}

#[test]
fn every_limit_refuses_with_a_reason() {
    let caps = Caps { source: 64, rows: 3, cell: 8, depth: 2, output: 40 };
    let made =
        |text: &str| drafted(&Read::file(&source("x.jsonl", text)), &DatasetOptions::default(), &caps).map(|_| ());
    assert_eq!(made(&"{\"a\": 1}\n".repeat(8)).unwrap_err(), "it is 0 MiB, over the 0 MiB vc reads");
    assert_eq!(
        made(&"{\"a\": 1}\n".repeat(4)).unwrap_err(),
        "4 rows would be written, over the 3 vc writes; keep fewer with `--sample <n>` or `--limit <n>`"
    );
    assert_eq!(made("{\"a\": \"123456789\"}").unwrap_err(), "row 1's `a` is over 0 KiB");
    assert_eq!(made("{\"a\": [[[1]]]}").unwrap_err(), "row 1's `a` nests more than 2 deep");
    assert_eq!(
        made("{\"a\": [[1]]}\n{\"b\": \"12345678\"}\n{\"c\": 12345}").unwrap_err(),
        "the file would be over 0 MiB; keep fewer rows or columns"
    );
    assert_eq!((Caps::STANDARD.source, Caps::STANDARD.rows), (512 * 1024 * 1024, 100_000));
    assert_eq!((Caps::STANDARD.cell, Caps::STANDARD.depth, Caps::STANDARD.output), (64 * 1024, 32, 64 * 1024 * 1024));
}

#[tokio::test]
async fn the_importer_drafts_one_dataset_with_notes_and_needs_its_options() {
    let many = (0..10_001).map(|n| format!("{{\"Row Number\": {n}}}")).collect::<Vec<_>>().join("\n");
    let opts = ImportOptions { dataset: Some(DatasetOptions::default()), ..ImportOptions::default() };
    let draft = importer().read(&source("big.jsonl", &many), &opts).await.unwrap();
    assert_eq!(draft.datasets.len(), 1);
    let notes: Vec<&str> = draft.notes.iter().map(|note| note.message.as_str()).collect();
    assert_eq!(notes[1], "10001 rows: `vc check` reads the whole file on every compile");
    assert!(draft.notes.iter().all(|note| note.at == "datasets/big.jsonl"));
    let missing = importer().read(&source("big.jsonl", "{}"), &ImportOptions::default()).await.unwrap_err();
    assert!(matches!(missing, ImportError::Invalid { reason, .. } if reason.starts_with("a dataset is imported with")));
}
