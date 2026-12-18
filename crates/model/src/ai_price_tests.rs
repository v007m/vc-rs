use super::{Price, PriceTable, micros};
use crate::ModelError;

#[test]
fn the_vendored_table_reads_and_prices_the_common_models() {
    let table = PriceTable::vendored().unwrap();
    assert_eq!(table.snapshot.len(), "2026-12-16".len());
    assert!(table.source.starts_with("https://github.com/BerriAI/litellm/blob/"));
    let mini = Price { input: 150_000, output: 600_000, cached_input: Some(75_000), cache_write: None };
    assert_eq!(table.get("gpt-4o-mini"), Some(&mini));
    assert_eq!(table.get("gpt-4o-mini-2024-07-18"), Some(&mini));
    let haiku = table.get("claude-haiku-4-5").unwrap();
    assert_eq!((haiku.cached_input, haiku.cache_write), (Some(100_000), Some(1_250_000)));
    assert!(table.get("gemini-2.5-flash").is_some());
    assert_eq!(table.get("mock"), None);
}

#[test]
fn a_table_names_what_it_lacks() {
    let bad = |text: &str| match PriceTable::parse(text) {
        Err(ModelError::BadPriceTable(why)) => why,
        other => format!("{other:?}"),
    };
    assert!(bad("{").contains("EOF"));
    assert_eq!(bad(r#"{"source": "s", "models": {}}"#), "no `snapshot` date");
    assert_eq!(bad(r#"{"snapshot": "d", "models": {}}"#), "no `source`");
    assert_eq!(bad(r#"{"snapshot": "d", "source": "s"}"#), "no `models` map");
    assert_eq!(bad(r#"{"snapshot": "d", "source": "s", "models": {"m": {"input": 1}}}"#), "`m` is not a price");
    let negative = r#"{"snapshot": "d", "source": "s", "models": {"m": {"input": 1, "output": -2}}}"#;
    assert_eq!(bad(negative), "`m` is not a price");
    let cached = r#"{"snapshot": "d", "source": "s", "models": {"m": {"input": 1, "output": 2, "cachedInput": "x"}}}"#;
    assert_eq!(bad(cached), "`m` is not a price");
}

#[test]
fn micros_reads_decimals_and_exponents_exactly() {
    let cases = [
        ("0.15", Some(150_000)),
        ("2", Some(2_000_000)),
        ("2.", Some(2_000_000)),
        (".5", Some(500_000)),
        ("+1.25", Some(1_250_000)),
        ("7.5e-2", Some(75_000)),
        ("1E-7", Some(0)),
        ("1.25e2", Some(125_000_000)),
        ("0.0000005", Some(1)),
        ("0.0000004", Some(0)),
        ("0.00000049", Some(0)),
        ("000.001", Some(1_000)),
        ("0", Some(0)),
        ("-1", None),
        ("", None),
        (".", None),
        ("1e", None),
        ("1.2.3", None),
        ("abc", None),
        ("99999999999999999999", None),
        ("1e30", None),
    ];
    for (text, micros_of) in cases {
        assert_eq!(micros(text), micros_of, "{text}");
    }
}
