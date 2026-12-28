//! A root field as one named operation: its arguments as variables, and a selection two levels
//! deep that leaves out fields with required arguments.

use std::fmt::Write as _;

use serde_json::Value;

use super::schema::{Schema, Ty, args, name};
use crate::naming::capitalised;

/// The arguments of a root field, each with its type.
pub type Arguments<'a> = Vec<(&'a str, Ty<'a>)>;

/// How many levels of fields are selected below a root field.
const DEPTH: usize = 2;

/// Where a selection is written: how many levels it may still go down, and its indent.
#[derive(Clone, Copy)]
struct Level {
    left: usize,
    indent: usize,
}

/// The operation of root `field` under `keyword` (`query`, `mutation`), as lines, and its
/// arguments with their types.
pub fn operation<'a>(schema: &Schema<'a>, keyword: &str, field: &'a Value) -> Option<(String, Arguments<'a>)> {
    let field_name = name(field)?;
    let ty = Ty::read(field.get("type")?)?;
    let arguments: Arguments<'_> = args(field).into_iter().map(|(arg, ty, _)| (arg, ty)).collect();
    let declared: Vec<String> = arguments.iter().map(|(arg, ty)| format!("${arg}: {}", ty.text())).collect();
    let passed: Vec<String> = arguments.iter().map(|(arg, _)| format!("{arg}: ${arg}")).collect();
    let mut out = format!("{keyword} {}{} {{\n", capitalised(field_name), listed(&declared));
    let _ = write!(out, "  {field_name}{}", listed(&passed));
    out.push_str(&selection(schema, ty.named(), Level { left: DEPTH, indent: 2 }));
    out.push_str("\n}\n");
    Some((out, arguments))
}

/// `items` in parentheses, or nothing when there are none.
fn listed(items: &[String]) -> String {
    if items.is_empty() { String::new() } else { format!("({})", items.join(", ")) }
}

/// ` { … }` selecting the fields of the type `named` at `at`; nothing for a scalar or an enum.
fn selection(schema: &Schema<'_>, named: &str, at: Level) -> String {
    let Level { left, indent } = at;
    let lines = match schema.kind(named) {
        Some("OBJECT" | "INTERFACE") => fields(schema, named, Level { left, indent: indent + 2 }),
        Some("UNION") => Vec::new(),
        _ => return String::new(),
    };
    let lines = if lines.is_empty() { vec![format!("{}__typename", " ".repeat(indent + 2))] } else { lines };
    format!(" {{\n{}\n{}}}", lines.join("\n"), " ".repeat(indent))
}

/// A line per field of `named` that takes no required argument: a leaf, or an object while
/// `at.left` lasts, with its own selection.
fn fields(schema: &Schema<'_>, named: &str, at: Level) -> Vec<String> {
    let Level { left, indent } = at;
    let mut lines = Vec::new();
    for field in schema.list(named, "fields") {
        let (Some(field_name), Some(ty)) = (name(field), field.get("type").and_then(Ty::read)) else { continue };
        if args(field).iter().any(|(_, ty, defaulted)| ty.required() && !defaulted) {
            continue;
        }
        let leaf = !matches!(schema.kind(ty.named()), Some("OBJECT" | "INTERFACE" | "UNION"));
        if leaf {
            lines.push(format!("{}{field_name}", " ".repeat(indent)));
        } else if left > 1 {
            let inner = selection(schema, ty.named(), Level { left: left - 1, indent });
            lines.push(format!("{}{field_name}{inner}", " ".repeat(indent)));
        }
    }
    lines
}
