use serde_json::{Value, json};
use vc_model::FileKind;

use crate::shapes;
use crate::shapes::{Shape, Ty, Unit};

fn config() -> &'static Shape {
    shapes::root(FileKind::Config)
}

fn schema(kind: FileKind) -> Value {
    named(kind.name())
}

fn named(name: &str) -> Value {
    super::schemas().into_iter().find(|schema| schema.name == name).unwrap().schema
}

#[test]
fn has_one_object_schema_per_kind() {
    let all = super::schemas();
    let names: Vec<&str> = FileKind::ALL.iter().map(|kind| kind.name()).chain(["rubric"]).collect();
    assert_eq!(all.iter().map(|s| s.name).collect::<Vec<_>>(), names);
    for schema in all {
        let schema = schema.schema;
        assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        let id = schema["$id"].as_str().unwrap();
        assert!(id.starts_with("https://v007m.github.io/vc-rs/schema/"), "{id}");
    }
    assert!(schema(FileKind::Test)["$id"].as_str().unwrap().ends_with("/test.schema.json"));
}

#[test]
fn a_created_file_names_its_schema_on_its_first_line() {
    let line = super::schema_line(FileKind::Api);
    assert_eq!(line, format!("# yaml-language-server: $schema={}", schema(FileKind::Api)["$id"].as_str().unwrap()));
}

#[test]
fn describes_keys_with_types_defaults_and_examples() {
    let config = schema(FileKind::Config);
    assert_eq!(config["required"], json!(["syntaxVersion"]));
    let version = &config["properties"]["syntaxVersion"];
    assert_eq!(version["type"], "integer");
    assert_eq!(version["examples"], json!([2]));
    assert_eq!(version["description"], "File-format version");
    let defaults = &config["$defs"]["defaults"]["properties"];
    let timeout = json!({ "type": "string", "description": "Per request", "default": "30s", "pattern": "^([0-9]+(ms|s|m|h|d))+$" });
    assert_eq!(defaults["timeout"], timeout, "a duration names its form");
    let limits = &config["$defs"]["limits"]["properties"];
    assert_eq!(limits["concurrency"]["default"], 16);
    let threads = &limits["hookThreads"];
    let bounds = (&threads["minimum"], &threads["maximum"], &threads["default"]);
    assert_eq!(bounds, (&json!(1), &json!(vc_model::HooksConfig::MAX_THREADS), &json!(1)), "D325's cap is the model's");
    assert!(config["properties"]["project"].get("default").is_none(), "a described default stays out");
}

#[test]
fn a_flow_auth_request_is_a_flow_request_def() {
    let config = schema(FileKind::Config);
    assert!(
        config["$defs"].get("flowRequest").is_some(),
        "{:?}",
        config["$defs"].as_object().map(|defs| defs.keys().collect::<Vec<_>>())
    );
    assert!(config["$defs"].get("flowStep").is_none(), "the retired word is gone from the schema");
}

#[test]
fn refers_to_nested_shapes_through_defs() {
    let api = schema(FileKind::Api);
    assert_eq!(api["properties"]["apis"]["items"], json!({ "$ref": "#/$defs/apiEntry" }));
    let entry = &api["$defs"]["apiEntry"];
    assert_eq!(entry["required"], json!(["id"]), "`path` is required per type, by the linker");
    assert_eq!(entry["properties"]["method"]["enum"][0], "GET");
    let expect = &entry["properties"]["expect"];
    assert!(expect.get("default").is_none(), "a `websocket` api's default is 101, so it is described: {expect}");
    assert!(api["$defs"].get("api").is_none(), "the root is not repeated in $defs");
    let test = schema(FileKind::Test);
    assert_eq!(test["$defs"]["testEntry"]["oneOf"], json!([{ "required": ["call"] }, { "required": ["steps"] }]));
    let action = &test["$defs"]["action"];
    assert_eq!(action["oneOf"].as_array().unwrap().len(), 4);
    assert_eq!(action["properties"]["auth"]["anyOf"][1], json!({ "$ref": "#/$defs/authUse" }));
}

#[test]
fn keeps_only_defaults_that_are_values_of_the_type() {
    let fit = |ty, text| super::fits(ty, &super::yaml(text).unwrap());
    assert!(fit(Ty::Int, "8") && !fit(Ty::Int, "eight"));
    assert!(fit(Ty::Bool, "false") && !fit(Ty::Bool, "'false'"));
    assert!(fit(Ty::Enum(&["api", "full"]), "api") && !fit(Ty::Enum(&["api"]), "all"));
    assert!(fit(Ty::Duration, "100ms") && !fit(Ty::Duration, "defaults.timeout"));
    assert!(fit(Ty::Size, "1mb") && !fit(Ty::Size, "big"));
    assert!(fit(Ty::List(&Ty::Int), "[401]") && fit(Ty::List(&Ty::Int), "[]") && !fit(Ty::List(&Ty::Int), "x"));
    assert!(fit(Ty::Either(&[Ty::Int, Ty::Duration]), "0s"));
    assert!(fit(Ty::Obj(config), "a: 1") && !fit(Ty::Obj(config), "the file's"));
    assert!(!fit(Ty::Text, "varlock") && !fit(Ty::Matcher(Unit::Plain), "1"));
}

#[test]
fn reads_yaml_values_as_json() {
    let json = |text| super::to_json(&super::yaml(text).unwrap());
    assert_eq!(json("{a: [1, 2.5, true, null, x], b: '3'}"), json!({ "a": [1, 2.5, true, null, "x"], "b": "3" }));
    assert_eq!(json("0x1F"), json!("0x1F"));
}

#[test]
fn the_committed_schemas_match_the_export() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema");
    for schema in super::schemas() {
        let file = folder.join(format!("{}.schema.json", schema.name));
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let committed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        assert!(committed == schema.schema, "{} is stale; run `vc schema export --out schema`", file.display());
    }
}

#[test]
fn every_schema_allows_a_top_level_dollar_schema_string() {
    for schema in super::schemas() {
        assert_eq!(schema.schema["properties"]["$schema"]["type"], "string", "{}", schema.name);
    }
}

#[test]
fn schema_has_no_file_id() {
    for kind in [FileKind::Test, FileKind::Api, FileKind::Load] {
        let properties = &schema(kind)["properties"];
        assert!(properties.get("id").is_none(), "{kind:?} still offers a file `id`");
        assert!(properties.get("name").is_some(), "{kind:?}");
    }
    assert!(schema(FileKind::Test)["$defs"]["testEntry"]["properties"].get("id").is_some(), "a test's own id stays");
}

#[test]
fn allow_failure_true_is_not_offered() {
    let defs = schema(FileKind::Test)["$defs"].clone();
    let alternatives = defs["testEntry"]["properties"]["allowFailure"]["anyOf"].as_array().unwrap().clone();
    assert!(!alternatives.contains(&json!({ "type": "boolean" })), "{alternatives:?}");
    assert!(alternatives.contains(&json!({ "const": false })), "{alternatives:?}");
    assert!(alternatives.contains(&json!({ "type": "string" })), "{alternatives:?}");
}

#[test]
fn thresholds_max_is_the_slowest_iteration() {
    let max = &schema(FileKind::Load)["$defs"]["thresholds"]["properties"]["max"];
    assert_eq!(max["description"], "Slowest iteration");
}

#[test]
fn no_description_cites_a_decision() {
    fn cites(text: &str) -> bool {
        text.match_indices("(D").any(|(at, _)| {
            let digits = text[at + 2..].bytes().take_while(u8::is_ascii_digit).count();
            digits > 0 && text[at + 2 + digits..].starts_with(')')
        })
    }
    fn walk(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) if cites(text) => found.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
            Value::Object(map) => map.values().for_each(|item| walk(item, found)),
            _ => {}
        }
    }
    for schema in super::schemas() {
        let mut found = Vec::new();
        walk(&schema.schema, &mut found);
        assert!(found.is_empty(), "{} cites a decision number: {found:?}", schema.name);
    }
}

#[test]
fn a_rubric_file_has_a_schema_with_the_keys_the_parser_reads() {
    let rubric = named("rubric");
    assert!(rubric["$id"].as_str().unwrap().ends_with("/rubric.schema.json"));
    let keys: Vec<&str> =
        rubric["properties"].as_object().unwrap().keys().map(String::as_str).filter(|key| *key != "$schema").collect();
    let mut expected = vc_parser::RUBRIC_KEYS.to_vec();
    expected.sort_unstable();
    let mut keys = keys;
    keys.sort_unstable();
    assert_eq!(keys, expected);
    assert_eq!(rubric["required"], json!(["output", "system", "criteria"]));
    assert_eq!(rubric["$defs"]["rubricOutput"]["properties"]["kind"]["enum"], json!(["passFail", "labels", "scale"]));
    let needs = &rubric["properties"]["needs"]["items"]["enum"];
    assert_eq!(needs, &json!(["question", "conversation", "answer", "contexts", "reference"]));
    let inputs = rubric["$defs"]["rubricExample"]["properties"].as_object().unwrap();
    let all: Vec<&str> = vc_model::RubricInput::ALL.iter().map(|input| input.key()).collect();
    assert!(all.iter().all(|input| inputs.contains_key(*input)), "an example may give every input: {inputs:?}");
}

/// E10 (D1533): the keys the safety and behaviour work added are in the editors' schemas.
#[test]
fn the_e10_keys_are_in_the_schemas() {
    let text = schema(FileKind::Test).to_string();
    for key in [r#""order":"#, r#""conversation":"#, r#""worstGroup":"#] {
        assert!(text.contains(key), "{key} is in the test schema");
    }
    assert!(text.contains("`tag:<ns>`"), "groupBy names its tag form");
    let config = schema(FileKind::Config).to_string();
    assert!(config.contains(r##""paraphrase":{"$ref":"#/$defs/paraphraseBudget""##), "ai.budget.paraphrase");
}
