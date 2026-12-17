use indexmap::IndexMap;
use serde_json::{Value, json};

use super::{Matrix, scalar_text};

fn matrix() -> Matrix {
    let vars = [("model", json!(["gpt-6", "claude"])), ("temperature", json!([0, 0.5, 1]))];
    let list = |value: Value| value.as_array().cloned().unwrap_or_default();
    Matrix { vars: vars.into_iter().map(|(name, values)| (name.to_owned(), list(values))).collect() }
}

#[test]
fn cells_cross_the_values_with_the_first_var_outermost() {
    let matrix = matrix();
    assert_eq!(matrix.cells(), 6);
    assert_eq!(matrix.cell(0), json!({"model": "gpt-6", "temperature": 0}).as_object().cloned());
    assert_eq!(matrix.cell(4), json!({"model": "claude", "temperature": 0.5}).as_object().cloned());
    assert_eq!(matrix.cell(6), None);
    assert_eq!(matrix.label(5).as_deref(), Some("model=claude · temperature=1"));
    assert_eq!(Matrix::default().cells(), 1);
}

#[test]
fn a_baseline_cell_replaces_only_the_vars_it_names() {
    let matrix = matrix();
    let partial: IndexMap<String, Value> = std::iter::once(("model".to_owned(), json!("gpt-6"))).collect();
    assert_eq!(matrix.replaced(4, &partial), Some(1));
    assert_eq!(matrix.replaced(1, &partial), Some(1));
    let unknown: IndexMap<String, Value> = std::iter::once(("model".to_owned(), json!("o3"))).collect();
    assert_eq!(matrix.replaced(4, &unknown), None);
    let full = json!({"model": "claude", "temperature": 1}).as_object().cloned().unwrap_or_default();
    assert_eq!(matrix.find(&full), Some(5));
}

#[test]
fn a_var_narrows_the_cells_by_its_values_text() {
    let matrix = matrix();
    assert_eq!(matrix.narrowed("temperature", "0.5"), Some(vec![1, 4]));
    assert_eq!(matrix.narrowed("model", "o3"), Some(Vec::new()));
    assert_eq!(matrix.narrowed("seed", "1"), None);
    assert_eq!(scalar_text(&json!(true)), "true");
    assert_eq!(scalar_text(&json!("a b")), "a b");
}
