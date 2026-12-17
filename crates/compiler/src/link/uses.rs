//! What a spot reads: vars set at some level for every profile (V2101), pipes that fit the
//! var's type (V2304), and step ids that ran earlier in the same test or block (V2105).

use std::collections::{HashMap, HashSet};

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::{Matcher, MatcherArg, Namespace, Reference, Segment, SourceSpan};
use vc_template::{PipeRegistry, Roots};

use super::layer::Scope;
use super::project::{self, Project, Source};
use crate::parts::Piece;
use crate::suggest;

/// The part of a file a check covers: a span minus some holes, and where it was reached from.
pub struct Spot<'s, 'a> {
    /// The file.
    pub source: &'s Source<'a>,
    /// The span checked.
    pub span: SourceSpan,
    /// Spans inside it checked elsewhere.
    pub holes: &'s [SourceSpan],
    /// The call that reached an api's templates.
    pub site: Option<SourceSpan>,
}

/// Checks the references of every spot it is given, reporting each one at most once.
pub struct Checker<'p, 'a> {
    /// The project.
    pub project: &'p Project<'a>,
    /// The profiles every var is looked up for; one unnamed profile when there are none.
    pub profiles: Vec<String>,
    pipes: PipeRegistry,
    /// Where each reference reported is in `found`.
    reported: HashMap<SourceSpan, usize>,
    /// What the references were found to get wrong.
    found: Vec<Diagnostic>,
    /// What else was found.
    pub diagnostics: Diagnostics,
    /// The shared actions that ran before the spot checked, with the names each saves.
    pub shared: Vec<(String, Vec<String>)>,
}

impl<'p, 'a> Checker<'p, 'a> {
    /// A checker over the config's profiles.
    pub fn new(project: &'p Project<'a>, profiles: Vec<String>) -> Self {
        let profiles = if profiles.is_empty() { vec![String::new()] } else { profiles };
        let pipes = PipeRegistry::builtin();
        Self {
            project,
            profiles,
            pipes,
            reported: HashMap::new(),
            found: Vec::new(),
            diagnostics: Diagnostics::new(),
            shared: Vec::new(),
        }
    }

    /// Checks every reference in `spot` against `scope`.
    pub fn check(&mut self, spot: &Spot<'_, '_>, scope: &Scope<'_>) {
        self.check_refs(spot, &spot_refs(spot), scope);
    }

    /// Checks `found`, the references [`spot_refs`] gave for `spot`, against `scope`.
    pub fn check_refs(&mut self, spot: &Spot<'_, '_>, found: &[&Reference], scope: &Scope<'_>) {
        for &reference in found {
            let diagnostic = match reference.ns {
                Namespace::Var => self.var(spot, reference, scope),
                Namespace::Step(id) => {
                    self.step((spot.source, reference), id, scope).or_else(|| self.bare(reference, id))
                }
                _ => None,
            };
            if let Some(diagnostic) = diagnostic {
                self.report(reference.span, diagnostic);
            }
        }
    }

    /// Checks the references of an api no test calls: V2105 for a first word that is not a root
    /// and not the `id` of any action, with `var.<word>` offered when a var has that name. An
    /// unset var and a `step.<id>` are not reported, since a caller may supply them.
    pub fn uncalled(&mut self, found: &[&Reference], scope: &Scope<'_>) {
        for &reference in found {
            let Namespace::Step(id) = reference.ns else { continue };
            let Some(name) = self.project.strings.resolve(id).filter(|_| reference.bare) else { continue };
            let mut actions = self.project.sources.iter().flat_map(project::actions);
            if actions.any(|action| project::text(action, "id") == Some(name)) {
                continue;
            }
            let diagnostic = Roots::undeclared(reference, name, &[]);
            let diagnostic = self.var_word(diagnostic, (reference, name), scope);
            self.report(reference.span, diagnostic);
        }
    }

    /// Everything found.
    pub fn finish(mut self) -> Diagnostics {
        self.diagnostics.extend(self.found);
        self.diagnostics
    }

    /// Keeps `diagnostic`, or, when one was already reported at `span`, adds its call sites to
    /// that one: an api's unset var names every call that reaches it, so `vc check` on any of
    /// those test files reports it.
    fn report(&mut self, span: SourceSpan, diagnostic: Diagnostic) {
        let Some(&at) = self.reported.get(&span) else {
            self.reported.insert(span, self.found.len());
            self.found.push(diagnostic);
            return;
        };
        let Some(first) = self.found.get_mut(at).filter(|first| first.code == diagnostic.code) else { return };
        let sites: Vec<_> = diagnostic.secondary.into_iter().filter(|site| !first.secondary.contains(site)).collect();
        first.secondary.extend(sites);
    }

    /// V2105 for a step id that did not run earlier: "not available here" when an action in the
    /// file or the config declares it, else "not a root or a step id".
    fn step(
        &self,
        (source, reference): (&Source<'_>, &Reference),
        id: vc_model::Sym,
        scope: &Scope<'_>,
    ) -> Option<Diagnostic> {
        let name = self.project.strings.resolve(id)?;
        if scope.ran(name) {
            return None;
        }
        let unavailable = *Roots::new().check(reference, self.project.strings).err()?;
        let mut declared = std::iter::once(source).chain(self.project.config()).flat_map(project::actions);
        if declared.any(|action| project::text(action, "id") == Some(name)) {
            return Some(unavailable);
        }
        let diagnostic = Roots::undeclared(reference, name, &scope.steps);
        Some(self.var_word(diagnostic, (reference, name), scope))
    }

    /// `diagnostic` with `var.<name>` as a suggested fix when a bare `name` is a var in scope.
    fn var_word(&self, diagnostic: Diagnostic, (reference, name): (&Reference, &str), scope: &Scope<'_>) -> Diagnostic {
        let is_var = self.profiles.iter().any(|profile| scope.sets(name, profile));
        if !reference.bare || !is_var || reference.root_span.byte_range().len() != name.len() {
            return diagnostic;
        }
        let edit = TextEdit::replace(reference.root_span, format!("var.{name}"));
        let diagnostic = diagnostic.help(format!("`{name}` is a var here: write `var.{name}`"));
        diagnostic.fix(Fix::suggested(format!("Write `var.{name}`"), vec![edit]))
    }

    /// V1019 for a step id written without `step.` (D847); the fix inserts it when the id's
    /// span is exact.
    fn bare(&self, reference: &Reference, id: vc_model::Sym) -> Option<Diagnostic> {
        let name = self.project.strings.resolve(id).filter(|_| reference.bare)?;
        let message = format!("`{name}` is now read as `step.{name}`");
        let diagnostic = Diagnostic::new(Code::V1019, reference.root_span, message).label("old spelling");
        let diagnostic = diagnostic.help("a step's response is read under the `step` root");
        if reference.root_span.byte_range().len() != name.len() {
            return Some(diagnostic);
        }
        let edit = TextEdit::replace(reference.root_span, format!("step.{name}"));
        Some(diagnostic.fix(Fix::certain(format!("Write `step.{name}`"), vec![edit])))
    }

    fn var(&self, spot: &Spot<'_, '_>, reference: &Reference, scope: &Scope<'_>) -> Option<Diagnostic> {
        let Some(Segment::Key(name)) = reference.path.segments.first() else { return None };
        let missing: Vec<&str> = self
            .profiles
            .iter()
            .map(String::as_str)
            .filter(|profile| !scope.sets_outside(name, profile, reference.span))
            .collect();
        if !missing.is_empty() {
            return (!self.takes_missing(reference)).then(|| self.unset(spot, (reference, name), (&missing, scope)));
        }
        if reference.path.segments.len() != 1 || reference.pipes.is_empty() {
            return None;
        }
        let ty = scope.ty(name)?;
        let problem = self.pipes.check_chain(&reference.pipes, ty).err()?;
        (problem.code == Code::V2304).then_some(*problem)
    }

    /// The pipes templates may call.
    pub const fn pipes(&self) -> &PipeRegistry {
        &self.pipes
    }

    /// Whether the reference's first pipe also runs on a missing value (`default`), so an
    /// unset var is not an error.
    pub fn takes_missing(&self, reference: &Reference) -> bool {
        let first = reference.pipes.first().and_then(|call| self.pipes.get(&call.name));
        first.is_some_and(|pipe| pipe.takes_missing)
    }

    /// V2101: `name` is set at no level for the `missing` profiles.
    fn unset(
        &self,
        spot: &Spot<'_, '_>,
        (reference, name): (&Reference, &str),
        (missing, scope): (&[&str], &Scope<'_>),
    ) -> Diagnostic {
        let message = format!("`${{var.{name}}}` is used but never set");
        let diagnostic = Diagnostic::new(Code::V2101, reference.span, message).label(self.label(name, missing));
        let set: Vec<&str> =
            self.profiles.iter().map(String::as_str).filter(|profile| !missing.contains(profile)).collect();
        let diagnostic = if set.is_empty() {
            diagnostic
        } else {
            diagnostic.note(format!(
                "{} {}; {} {}",
                profiles(&set),
                if set.len() == 1 { "sets it" } else { "set it" },
                profiles(missing),
                if missing.len() == 1 { "doesn't" } else { "don't" },
            ))
        };
        let diagnostic = match spot.site {
            Some(site) => diagnostic.secondary(site, "called from here"),
            None => diagnostic,
        };
        let diagnostic = self.saved_by_shared(name, spot.site.is_some()).into_iter().fold(diagnostic, Diagnostic::help);
        let first = missing.first().copied().unwrap_or_default();
        let place =
            if set.is_empty() { "in the config's vars".to_owned() } else { format!("under profiles.{first}.vars") };
        let diagnostic = diagnostic.help(format!("set it in this test's vars, in the file's vars, or {place}"));
        let others: Vec<&str> = scope.names(first).into_iter().filter(|other| *other != name).collect();
        did_you_mean(diagnostic, (spot.source, reference, name), &others)
    }

    /// The help for a name that a shared action saves, which is read as `${var.<id>.<name>}`. In
    /// an api reached by a `call`, the edit belongs to the call: it passes the value in its `vars`.
    fn saved_by_shared(&self, name: &str, called: bool) -> Option<String> {
        let (id, _) = self.shared.iter().find(|(_, saved)| saved.iter().any(|saved| saved == name))?;
        Some(if called {
            format!("`{id}` saves it: write `vars: {{{name}: ${{var.{id}.{name}}}}}` on the call")
        } else {
            format!("`{id}` saves it: write `${{var.{id}.{name}}}`")
        })
    }

    fn label(&self, name: &str, missing: &[&str]) -> String {
        match missing {
            [""] => format!("no level sets `{name}`"),
            all if all.len() == self.profiles.len() && all.len() > 1 => {
                format!("no level sets `{name}` for any profile")
            }
            some => format!("no level sets `{name}` for {}", profiles(some)),
        }
    }
}

/// "the profile `dev`", "the profiles `dev` and `staging`" or "the profiles `a`, `b` and `c`".
fn profiles(names: &[&str]) -> String {
    match names.split_last() {
        Some((only, [])) => format!("the profile `{only}`"),
        Some((last, rest)) => format!("the profiles {} and `{last}`", suggest::quoted(rest)),
        None => String::new(),
    }
}

/// Offers the known names close to the name: one as a fix (certain only for a case-only difference, D952) when the name's span is exact.
pub fn did_you_mean(
    diagnostic: Diagnostic,
    (source, reference, name): (&Source<'_>, &Reference, &str),
    known: &[&str],
) -> Diagnostic {
    offer(diagnostic, (source, reference, name), &suggest::close(name, known.iter().copied()))
}

/// Offers the `close` names: one as a fix (certain only for a case-only difference, D952) when the name's span is exact, several as help.
pub fn offer(
    diagnostic: Diagnostic,
    (source, reference, name): (&Source<'_>, &Reference, &str),
    close: &[&str],
) -> Diagnostic {
    let one = match *close {
        [] => return diagnostic,
        [one] => one,
        ref several => return diagnostic.help(format!("did you mean one of {}?", suggest::quoted(several))),
    };
    let diagnostic = diagnostic.help(format!("did you mean `{one}`?"));
    let at = reference.root_span.end;
    let exact = source.text.get(at.offset..=at.offset) == Some(".");
    let Some(range) = source.word_at(at.offset + 1, name).filter(|_| exact) else { return diagnostic };
    let edit = TextEdit { file: source.file, range, new_text: one.to_owned() };
    diagnostic.fix(suggest::fix(format!("Write `{one}`"), vec![edit], one.eq_ignore_ascii_case(name)))
}

/// Every reference to `ns` in `source` outside CEL, once per spot, in file order.
pub fn references<'a>(source: &Source<'a>, ns: Namespace) -> Vec<&'a Reference> {
    let mut found = Vec::new();
    let pieces = source.pieces(source.root.span, &[]).filter(|piece| !matches!(piece, Piece::Cel(_)));
    pieces.for_each(|piece| piece_refs(piece, &mut found));
    let mut seen = HashSet::new();
    found.retain(|reference| reference.ns == ns && seen.insert(reference.span));
    found
}

/// Every reference in the pieces of `spot`, in order.
pub fn spot_refs<'a>(spot: &Spot<'_, 'a>) -> Vec<&'a Reference> {
    let mut found = Vec::new();
    for piece in spot.source.pieces(spot.span, spot.holes) {
        piece_refs(piece, &mut found);
    }
    found
}

/// Every reference in a piece, in order.
pub fn piece_refs<'p>(piece: &'p Piece, found: &mut Vec<&'p Reference>) {
    match piece {
        Piece::Template(template) => found.extend(template.references()),
        Piece::Value(value) => value.collect_references(found),
        Piece::Matcher(matcher) => matcher_refs(matcher, found),
        Piece::Cel(cel) => found.extend(&cel.refs),
        Piece::Duration(_) | Piece::Size(_) => {}
    }
}

fn matcher_refs<'p>(matcher: &'p Matcher, found: &mut Vec<&'p Reference>) {
    match matcher {
        Matcher::Equals(value) | Matcher::StatusOf(value) => value.collect_references(found),
        Matcher::All(calls) => calls.iter().for_each(|call| arg_refs(&call.arg, found)),
        Matcher::Status(_) => {}
        Matcher::Score(spec) => spec.values().for_each(|value| value.collect_references(found)),
    }
}

fn arg_refs<'p>(arg: &'p MatcherArg, found: &mut Vec<&'p Reference>) {
    match arg {
        MatcherArg::Value(value) => value.collect_references(found),
        MatcherArg::Range(pair) => pair.iter().for_each(|arg| arg_refs(arg, found)),
        MatcherArg::Matcher(matcher) => matcher_refs(matcher, found),
        MatcherArg::Matchers(matchers) => matchers.iter().for_each(|matcher| matcher_refs(matcher, found)),
        MatcherArg::Fields(fields) => fields.iter().for_each(|(_, matcher)| matcher_refs(matcher, found)),
        MatcherArg::Paths(paths) => paths.iter().for_each(|(_, matcher)| matcher_refs(matcher, found)),
        MatcherArg::Duration(_) | MatcherArg::Size(_) => {}
    }
}
