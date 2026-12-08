//! The JSON twin of a YAML example (D18): the same file written as JSON, which the docs site shows
//! as the JSON tab (`site/plugins/remark-yaml-json-tabs.mjs`) and the docs check compiles as the
//! `.json` kind, expecting the same result.
//!
//! The YAML is read with vc's own YAML reader and written as JSON in the order it was written;
//! the workspace has no serde YAML crate, and this is what vc itself reads. It matches the site
//! plugin (the `yaml` npm package, YAML 1.2 core schema) except where noted:
//!
//! - a float with no fraction (`1.0`) is written as an integer, as JavaScript does;
//! - `0x1F` and `0o17` are written as the numbers they are;
//! - a block with a line of just `...`, or one that is not a map or a list, has no twin;
//! - the plugin expands aliases and merge keys, but vc's reader refuses aliases (V1007), so an
//!   example that uses one fails its YAML check first; `.inf` and `.nan` have no JSON form and
//!   give no twin;
//! - comments are dropped.

use vc_model::{FileKind, SourceFileId, SourcePath};
use vc_parser::{Node, ScalarKind, Syntax, Value};

/// The word in a fence's info string that keeps its block YAML-only.
pub const NOJSON: &str = "nojson";

/// `text` with the indent every non-blank line shares removed, as an excerpt of a nested list has.
fn dedent(text: &str) -> String {
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    let indent = lines.map(|line| line.len() - line.trim_start().len()).min().unwrap_or(0);
    text.lines().map(|line| line.get(indent..).unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

/// `yaml` as JSON text, or `None` when it has no twin (see the module's list).
pub fn to_json(yaml: &str) -> Option<String> {
    if yaml.lines().any(|line| line.trim() == "...") {
        return None;
    }
    let (root, diagnostics) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, &dedent(yaml));
    let root = root.filter(|root| !diagnostics.has_errors() && !matches!(root.value, Value::Scalar(_)))?;
    let mut out = String::new();
    write(&root, &mut out)?;
    Some(out)
}

fn write(node: &Node, out: &mut String) -> Option<()> {
    match &node.value {
        Value::Scalar(scalar) => out.push_str(&scalar_json(&scalar.text, scalar.kind)?),
        Value::Seq(items) => {
            out.push('[');
            for (at, item) in items.iter().enumerate() {
                out.push_str(if at == 0 { "" } else { "," });
                write(item, out)?;
            }
            out.push(']');
        }
        Value::Map(entries) => {
            out.push('{');
            for (at, entry) in entries.iter().enumerate() {
                out.push_str(if at == 0 { "" } else { "," });
                out.push_str(&serde_json::to_string(&entry.key).ok()?);
                out.push(':');
                write(&entry.value, out)?;
            }
            out.push('}');
        }
    }
    Some(())
}

fn scalar_json(text: &str, kind: ScalarKind) -> Option<String> {
    match kind {
        ScalarKind::Null => Some("null".to_owned()),
        ScalarKind::Bool => Some(text.to_owned()),
        ScalarKind::Int => Some(integer(text)?.to_string()),
        ScalarKind::Float => float(text),
        ScalarKind::String => serde_json::to_string(text).ok(),
    }
}

fn integer(text: &str) -> Option<i128> {
    let (sign, digits) = text.strip_prefix('-').map_or_else(|| (1, text.trim_start_matches('+')), |rest| (-1, rest));
    let (radix, digits) = match (digits.strip_prefix("0x"), digits.strip_prefix("0o")) {
        (Some(hex), _) => (16, hex),
        (_, Some(octal)) => (8, octal),
        _ => (10, digits),
    };
    i128::from_str_radix(digits, radix).ok().map(|value| value * sign)
}

fn float(text: &str) -> Option<String> {
    let number: f64 = text.parse().ok().filter(|number: &f64| number.is_finite())?;
    if number.fract() == 0.0 && number.abs() < 1e15 {
        return Some(format!("{number:.0}"));
    }
    serde_json::Number::from_f64(number).map(|number| number.to_string())
}

/// The path of the JSON twin of the definition file at `path`; any other path as it is.
pub fn twin_path(path: &str) -> String {
    let named = SourcePath::new(path).ok().and_then(|path| FileKind::from_path(&path));
    match (named, path.strip_suffix(".yaml")) {
        (Some(_), Some(stem)) => format!("{stem}.json"),
        _ => path.to_owned(),
    }
}

/// `files` (path, text) with each definition file, but those in `plain`, written as JSON; `None`
/// when one has no twin.
pub fn twin_files(files: &[(String, String)], plain: &[String]) -> Option<Vec<(String, String)>> {
    let mut twin = Vec::new();
    for (path, text) in files {
        let moved = twin_path(path);
        if moved == *path || plain.contains(path) {
            twin.push((path.clone(), text.clone()));
        } else {
            twin.push((moved, to_json(text)?));
        }
    }
    Some(twin)
}

/// A JSON file name as the YAML one it is the twin of, for comparing diagnostics.
pub fn untwin(message: &str) -> String {
    [".api", ".test", ".load", ".config"]
        .iter()
        .fold(message.to_owned(), |text, kind| text.replace(&format!("{kind}.json"), &format!("{kind}.yaml")))
}
