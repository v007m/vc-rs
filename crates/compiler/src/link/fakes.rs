//! `${fake.…}` references and the config's named `generators` (D174, D854): every `fake` name is a
//! built-in Faker generator (V2002), the literal arguments fit it (V2302, V2309 for a
//! `fromRegExp` pattern), and its pipes take the type it gives (V2304). A named generator is read
//! as `${generator.<id>}`; `${fake.<id>}` is the old spelling (V1019).

use std::collections::HashMap;

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::{Namespace, Reference, Segment};
use vc_parser::Entry;
use vc_template::{FakeCall, FakeRegistry, PipeRegistry, ValueType};

use super::project;
use super::project::{Project, Source};
use super::uses;
use crate::suggest;

/// A named generator that lowers cleanly.
pub struct Named<'a> {
    /// Its `id`.
    pub id: &'a str,
    /// The built-in call it makes.
    pub call: FakeCall,
}

/// What a reference may name: the built-ins, and the named generators with their types.
struct Known {
    fakes: FakeRegistry,
    named: HashMap<String, ValueType>,
    pipes: PipeRegistry,
}

/// Checks the config's `generators`, then every `${fake.…}` and `${generator.…}` outside CEL.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let fakes = FakeRegistry::builtin();
    let mut diagnostics = Diagnostics::new();
    let named = project.config().map(|config| lower(config, &fakes, &mut diagnostics)).unwrap_or_default();
    let named = named.into_iter().filter_map(|named| Some((named.id.to_owned(), fakes.get(&named.call.name)?.output)));
    let known = Known { named: named.collect(), fakes, pipes: PipeRegistry::builtin() };
    for source in &project.sources {
        let fakes = uses::references(source, Namespace::Fake);
        diagnostics.extend(fakes.into_iter().filter_map(|reference| self::reference(source, reference, &known)));
        let named = uses::references(source, Namespace::Generator);
        diagnostics.extend(named.into_iter().filter_map(|reference| generator_reference(source, reference, &known)));
    }
    diagnostics
}

/// The config's named generators that lower cleanly; the others are reported.
pub fn lower<'a>(config: &Source<'a>, fakes: &FakeRegistry, diagnostics: &mut Diagnostics) -> Vec<Named<'a>> {
    let modules = fakes.modules();
    let mut named = Vec::new();
    for node in project::list(config.root, "generators") {
        let (Some(id_node), Some(id)) = (node.get("id"), project::text(node, "id")) else { continue };
        if modules.contains(id) {
            let message = format!("`{id}` is a Faker module and cannot name a generator");
            let diagnostic = Diagnostic::new(Code::V2006, id_node.span, message).label("a Faker module");
            diagnostics.push(diagnostic.help(format!("pick another ID; `${{fake.{id}.…}}` is the built-in")));
            continue;
        }
        let Some(call) = node.entry("fake").and_then(|entry| Some((entry, project::text(node, "fake")?))) else {
            continue;
        };
        match fakes.call(call.1) {
            Ok(call) => named.push(Named { id, call }),
            Err(error) => diagnostics.push(call_error(fakes, (id, call.0), (error.code, &error.message))),
        }
    }
    named
}

/// The problem with the `fake` call of generator `id`, with the generators to pick from when its name is wrong.
fn call_error(fakes: &FakeRegistry, (id, entry): (&str, &Entry), (code, message): (Code, &str)) -> Diagnostic {
    let diagnostic = Diagnostic::new(code, entry.value.span, format!("generator `{id}` {message}"));
    match code {
        Code::V2002 => diagnostic.help(format!("the generators are {}", suggest::quoted(&fakes.names()))),
        _ => diagnostic,
    }
}

/// The dotted name a reference gives after `fake.`.
fn name(reference: &Reference) -> String {
    let keys = reference.path.segments.iter().filter_map(|segment| match segment {
        Segment::Key(key) => Some(key.as_str()),
        Segment::Index(_) | Segment::All => None,
    });
    keys.collect::<Vec<_>>().join(".")
}

/// The problem with one `${fake.…}`, if any.
fn reference(source: &Source<'_>, reference: &Reference, known: &Known) -> Option<Diagnostic> {
    let name = self::name(reference);
    if let Some(new) = FakeRegistry::renamed_to(&name) {
        return Some(old_name(source, reference, (&name, new)));
    }
    if known.named.contains_key(&name) {
        return Some(old_root(source, reference, &name));
    }
    let Some(checked) = known.fakes.check(&name, &reference.args) else {
        return Some(unknown(source, reference, (&name, known)));
    };
    match checked {
        Ok(output) => piped(reference, output, known),
        Err(error) => Some(Diagnostic::new(error.code, reference.span, format!("`fake.{name}` {}", error.message))),
    }
}

/// V2304 when a pipe of `reference` cannot take the type `output` the generator gives.
fn piped(reference: &Reference, output: ValueType, known: &Known) -> Option<Diagnostic> {
    let found = known.pipes.check_chain(&reference.pipes, output).err().filter(|it| it.code == Code::V2304);
    found.map(|diagnostic| *diagnostic)
}

/// The problem with one `${generator.…}`, if any.
fn generator_reference(source: &Source<'_>, reference: &Reference, known: &Known) -> Option<Diagnostic> {
    let name = self::name(reference);
    let unknown = || Some(unknown_named(source, reference, (&name, known)));
    known.named.get(&name).map_or_else(unknown, |output| piped(reference, *output, known))
}

/// V1019 for a generator written by its old name; the fix writes the new one when the name's span is
/// exact.
fn old_name(source: &Source<'_>, reference: &Reference, (name, new): (&str, &str)) -> Diagnostic {
    let message = format!("`fake.{name}` is now `fake.{new}`");
    let diagnostic = Diagnostic::new(Code::V1019, reference.span, message).label("old spelling");
    let diagnostic = diagnostic.help(format!("write `{new}` (D886)"));
    let at = reference.root_span.end.offset;
    let exact = source.text.get(at..=at) == Some(".");
    let Some(range) = source.word_at(at + 1, name).filter(|_| exact) else { return diagnostic };
    let edit = TextEdit { file: source.file, range, new_text: new.to_owned() };
    diagnostic.fix(Fix::certain(format!("Rename `{name}` to `{new}`"), vec![edit]))
}

/// V1019 for a named generator read as `${fake.<id>}`; the fix writes `generator` when the root's span is exact.
fn old_root(source: &Source<'_>, reference: &Reference, name: &str) -> Diagnostic {
    let message = format!("`fake.{name}` is now `generator.{name}`");
    let diagnostic = Diagnostic::new(Code::V1019, reference.span, message).label("old spelling");
    let diagnostic = diagnostic.help(format!("write `generator.{name}` (D854)"));
    let root = reference.root_span;
    if source.text.get(root.byte_range()) != Some("fake") {
        return diagnostic;
    }
    let edit = TextEdit::replace(root, "generator");
    diagnostic.fix(Fix::certain(format!("Write `generator.{name}`"), vec![edit]))
}

/// V2002 for a `${generator.…}` that names no named generator, with the close names.
fn unknown_named(source: &Source<'_>, reference: &Reference, (name, known): (&str, &Known)) -> Diagnostic {
    let message = format!("`generator.{name}` is not a named generator");
    let diagnostic = Diagnostic::new(Code::V2002, reference.span, message).label("no generator has this ID");
    let mut names: Vec<&str> = known.named.keys().map(String::as_str).collect();
    names.sort_unstable();
    if names.is_empty() {
        return diagnostic
            .help("name one under `generators` in `vibranium.config.yaml`, or call a built-in as `${fake.…}`");
    }
    let diagnostic = uses::offer(diagnostic, (source, reference, name), &suggest::close(name, names.iter().copied()));
    diagnostic.note(format!("the named generators are {}", suggest::quoted(&names)))
}

/// V2002 for a name that is no generator, with the close names and the full list.
fn unknown(source: &Source<'_>, reference: &Reference, (name, known): (&str, &Known)) -> Diagnostic {
    let message = format!("`fake.{name}` is not a generator");
    let diagnostic = Diagnostic::new(Code::V2002, reference.span, message).label("no generator has this name");
    let names = known.fakes.names();
    let diagnostic = uses::offer(diagnostic, (source, reference, name), &close(name, &names));
    diagnostic.note(format!("the generators are {}", suggest::quoted(&names)))
}

/// The generators close to `name`: by its last word among its namespace's (`person.fullname` is
/// close to `person.fullName` only), or by the whole name when none of those is.
fn close<'a>(name: &str, names: &[&'a str]) -> Vec<&'a str> {
    let word_in = |ns: &str, generator: &'a str| generator.strip_prefix(ns)?.strip_prefix('.');
    if let Some((ns, word)) = name.rsplit_once('.') {
        let words = suggest::close(word, names.iter().filter_map(|generator| word_in(ns, generator)));
        let full = |word: &str| names.iter().copied().find(|generator| word_in(ns, generator) == Some(word));
        if !words.is_empty() {
            return words.into_iter().filter_map(full).collect();
        }
    }
    suggest::close(name, names.iter().copied())
}

#[cfg(test)]
mod tests {
    use super::close;

    const NAMES: [&str; 7] = [
        "internet.email",
        "lorem.word",
        "lorem.words",
        "person.firstName",
        "person.fullName",
        "person.jobTitle",
        "phone.number",
    ];

    #[test]
    fn a_generator_is_close_by_its_last_word_in_its_namespace_or_else_by_its_whole_name() {
        assert_eq!(close("person.fullname", &NAMES), ["person.fullName"]);
        assert_eq!(close("person.fulName", &NAMES), ["person.fullName"]);
        assert_eq!(close("internet.emial", &NAMES), ["internet.email"]);
        assert_eq!(close("persn.fullName", &NAMES), ["person.fullName"]);
        assert_eq!(close("person.zzz", &NAMES), [] as [&str; 0]);
        assert_eq!(close("lorem.wordz", &NAMES), ["lorem.word", "lorem.words"]);
    }
}
