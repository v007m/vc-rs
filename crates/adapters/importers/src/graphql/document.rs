//! A root field as one named operation: its arguments as variables, and a selection two levels
//! deep that leaves out fields with required arguments.

use std::fmt::Write as _;

use serde_json::Value;

use super::schema::{Schema, Ty, args, name};
use crate::naming::capitalised;

/// The arguments of a root field, each with its type.
pub type Arguments<'a> = Vec<(&'a str, Ty<'a>)>;

/// A root field's operation: its document, the required arguments it declares and passes, and
/// the optional ones it leaves out.
pub struct Operation<'a> {
    pub document: String,
    pub arguments: Arguments<'a>,
    pub optional: Vec<&'a str>,
}

/// How many levels of fields are selected below a root field.
const DEPTH: usize = 2;

/// Where a selection is written: how many levels it may still go down, and its indent.
#[derive(Clone, Copy)]
struct Level {
    left: usize,
    indent: usize,
}

/// Writes the operations of a schema's root fields, and keeps the fields it left out of their
/// selections because their type, or an argument they need, could not be read.
pub struct Writer<'s, 'a> {
    schema: &'s Schema<'a>,
    /// `Type.field` of each field left out that way, in the order first met.
    pub unread: Vec<String>,
}

impl<'s, 'a> Writer<'s, 'a> {
    /// A writer of the operations of `schema`.
    pub const fn new(schema: &'s Schema<'a>) -> Self {
        Self { schema, unread: Vec::new() }
    }

    /// The operation of root `field` under `keyword` (`query`, `mutation`), declaring and
    /// passing only its required arguments (non-null, with no default); `None` when its type or
    /// an argument it needs cannot be read.
    pub fn operation(&mut self, keyword: &str, field: &'a Value) -> Option<Operation<'a>> {
        let field_name = name(field)?;
        let ty = Ty::read(field.get("type")?)?;
        let (required, optional): (Vec<_>, Vec<_>) =
            args(field)?.into_iter().partition(|(_, ty, defaulted)| ty.required() && !defaulted);
        let arguments: Arguments<'_> = required.into_iter().map(|(arg, ty, _)| (arg, ty)).collect();
        let declared: Vec<String> = arguments.iter().map(|(arg, ty)| format!("${arg}: {}", ty.text())).collect();
        let passed: Vec<String> = arguments.iter().map(|(arg, _)| format!("{arg}: ${arg}")).collect();
        let mut out = format!("{keyword} {}{} {{\n", capitalised(field_name), listed(&declared));
        let _ = write!(out, "  {field_name}{}", listed(&passed));
        out.push_str(&self.selection(ty.named(), Level { left: DEPTH, indent: 2 }));
        out.push_str("\n}\n");
        let optional = optional.into_iter().map(|(arg, ..)| arg).collect();
        Some(Operation { document: out, arguments, optional })
    }

    /// ` { … }` selecting the fields of the type `named` at `at`; nothing for a scalar or an enum.
    fn selection(&mut self, named: &str, at: Level) -> String {
        let Level { left, indent } = at;
        let lines = match self.schema.kind(named) {
            Some("OBJECT" | "INTERFACE") => self.fields(named, Level { left, indent: indent + 2 }),
            Some("UNION") => Vec::new(),
            _ => return String::new(),
        };
        let lines = if lines.is_empty() { vec![format!("{}__typename", " ".repeat(indent + 2))] } else { lines };
        format!(" {{\n{}\n{}}}", lines.join("\n"), " ".repeat(indent))
    }

    /// A line per field of `named` that takes no required argument: a leaf, or an object while
    /// `at.left` lasts, with its own selection.
    fn fields(&mut self, named: &str, at: Level) -> Vec<String> {
        let Level { left, indent } = at;
        let mut lines = Vec::new();
        for field in self.schema.list(named, "fields") {
            let Some(field_name) = name(field) else { continue };
            let (Some(ty), Some(args)) = (field.get("type").and_then(Ty::read), args(field)) else {
                self.unread(named, field_name);
                continue;
            };
            if args.iter().any(|(_, ty, defaulted)| ty.required() && !defaulted) {
                continue;
            }
            let leaf = !matches!(self.schema.kind(ty.named()), Some("OBJECT" | "INTERFACE" | "UNION"));
            if leaf {
                lines.push(format!("{}{field_name}", " ".repeat(indent)));
            } else if left > 1 {
                let inner = self.selection(ty.named(), Level { left: left - 1, indent });
                lines.push(format!("{}{field_name}{inner}", " ".repeat(indent)));
            }
        }
        lines
    }

    /// Keeps `named.field` as left out, once.
    fn unread(&mut self, named: &str, field: &str) {
        let at = format!("{named}.{field}");
        if !self.unread.contains(&at) {
            self.unread.push(at);
        }
    }
}

/// `items` in parentheses, or nothing when there are none.
fn listed(items: &[String]) -> String {
    if items.is_empty() { String::new() } else { format!("({})", items.join(", ")) }
}
