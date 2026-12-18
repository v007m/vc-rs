use std::collections::HashMap;
use std::fmt;

use serde_json::Value;
use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_model::PipeCall;

use crate::pipe_fns::PipeFn;
use crate::{TemplateError, codes};

/// The type of a value as far as the compiler can tell before the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ValueType {
    /// Not known until run time; fits everywhere.
    Any,
    /// A string, number or boolean.
    Scalar,
    /// A string or a number.
    TextOrNumber,
    /// A string or a boolean.
    TextOrBool,
    /// A string.
    Text,
    /// A number.
    Number,
    /// `true` or `false`.
    Bool,
    /// A list.
    List,
    /// An object.
    Object,
}

impl ValueType {
    /// Whether a value of type `actual` may be passed where `self` is expected.
    #[must_use]
    pub fn accepts(self, actual: Self) -> bool {
        let within = match self {
            Self::Scalar => matches!(actual, Self::Text | Self::Number | Self::Bool),
            Self::TextOrNumber => matches!(actual, Self::Text | Self::Number),
            Self::TextOrBool => matches!(actual, Self::Text | Self::Bool),
            _ => false,
        };
        self == actual || self == Self::Any || actual == Self::Any || within
    }

    /// The type in the syntax reference's words: `a list`, `text`.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Any => "any value",
            Self::Scalar => "text, a number or a boolean",
            Self::TextOrNumber => "text or a number",
            Self::TextOrBool => "text or a boolean",
            Self::Text => "text",
            Self::Number => "a number",
            Self::Bool => "a boolean",
            Self::List => "a list",
            Self::Object => "an object",
        }
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.describe())
    }
}

/// The kind of literal a pipe argument must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ArgType {
    /// Any literal.
    Any,
    /// A whole number of zero or more.
    Count,
    /// Text: `paraphrase`'s api, `'<fileId#apiId>'`.
    Text,
    /// A rewrite number from 1 to 5: `paraphrase`'s variant.
    Variant,
}

impl ArgType {
    fn accepts(self, value: &Value) -> bool {
        match self {
            Self::Any => true,
            Self::Count => value.as_u64().is_some(),
            Self::Text => value.is_string(),
            Self::Variant => value.as_u64().is_some_and(|variant| (1..=5).contains(&variant)),
        }
    }

    /// The argument kind in the syntax reference's words: `a whole number ≥ 0`.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Any => "any literal",
            Self::Count => "a whole number ≥ 0",
            Self::Text => "text",
            Self::Variant => "a rewrite number from 1 to 5",
        }
    }
}

impl fmt::Display for ArgType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.describe())
    }
}

/// What a pipe takes and gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PipeSignature {
    /// One entry per argument, in order.
    pub args: &'static [ArgType],
    /// The value the pipe applies to.
    pub input: ValueType,
    /// The value it gives.
    pub output: ValueType,
}

impl PipeSignature {
    /// A pipe from `input` to `output` taking `args`.
    #[must_use]
    pub const fn new(input: ValueType, output: ValueType, args: &'static [ArgType]) -> Self {
        Self { args, input, output }
    }
}

/// One registered pipe: what it takes and gives, and what it does at run time.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct PipeDef {
    /// What it takes and gives.
    pub signature: PipeSignature,
    /// What it does.
    pub apply: PipeFn,
    /// Whether it also runs on a value that is missing, given as `null` (`default`).
    pub takes_missing: bool,
    /// Whether it draws from the run's random source, so `--seed` repeats it (`random`).
    pub draws: bool,
    /// Whether it asks the run for its value before the render (`paraphrase`, D1448).
    pub asks: bool,
}

impl PipeDef {
    /// A pipe with `signature` that runs `apply` on values that are present.
    #[must_use]
    pub const fn new(signature: PipeSignature, apply: PipeFn) -> Self {
        Self { signature, apply, takes_missing: false, draws: false, asks: false }
    }

    /// The same pipe, also run on a missing value, given as `null`.
    #[must_use]
    pub const fn taking_missing(mut self) -> Self {
        self.takes_missing = true;
        self
    }

    /// The same pipe, marked as drawing from the run's random source.
    #[must_use]
    pub const fn drawing(mut self) -> Self {
        self.draws = true;
        self
    }

    /// The same pipe, marked as asking the run for its value before the render.
    #[must_use]
    pub const fn asking(mut self) -> Self {
        self.asks = true;
        self
    }
}

/// The pipes by name: the built-ins, plus any a plugin registers under its prefix.
#[derive(Clone, Debug, Default)]
pub struct PipeRegistry {
    pipes: HashMap<String, PipeDef>,
}

impl PipeRegistry {
    /// A registry holding the built-in pipes.
    #[must_use]
    pub fn builtin() -> Self {
        let pipes = crate::builtin_pipes::BUILTIN.iter();
        let mut pipes: HashMap<String, PipeDef> = pipes.map(|(name, def)| ((*name).to_owned(), *def)).collect();
        for (old, new) in crate::builtin_pipes::RENAMED {
            if let Some(def) = pipes.get(*new).copied() {
                pipes.insert((*old).to_owned(), def);
            }
        }
        Self { pipes }
    }

    /// The current name of an old pipe name (`json` is `fromJson`), for V1019.
    #[must_use]
    pub fn renamed_to(name: &str) -> Option<&'static str> {
        crate::builtin_pipes::RENAMED.iter().find(|(old, _)| *old == name).map(|(_, new)| *new)
    }

    /// Adds a plugin pipe, named under its plugin's prefix: `acme.mask`.
    ///
    /// # Errors
    ///
    /// [`TemplateError::UnprefixedPipe`] for a name without a `prefix.`, and
    /// [`TemplateError::DuplicatePipe`] for a name already registered.
    pub fn register(&mut self, name: &str, def: PipeDef) -> Result<(), TemplateError> {
        let words: Vec<&str> = name.split('.').collect();
        if words.len() < 2 || words.contains(&"") {
            return Err(TemplateError::UnprefixedPipe(name.to_owned()));
        }
        if self.pipes.contains_key(name) {
            return Err(TemplateError::DuplicatePipe(name.to_owned()));
        }
        self.pipes.insert(name.to_owned(), def);
        Ok(())
    }

    /// The pipe `name`, if registered.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&PipeDef> {
        self.pipes.get(name)
    }

    /// Checks a chain of pipes applied to a value of type `input`, and gives the result type.
    ///
    /// # Errors
    ///
    /// The first unknown pipe (with did-you-mean), wrong argument count or type, or pipe that
    /// cannot take the type the previous step gives.
    pub fn check_chain(&self, pipes: &[PipeCall], input: ValueType) -> Result<ValueType, Box<Diagnostic>> {
        pipes.iter().try_fold(input, |current, call| {
            let signature = self.check(call)?;
            if signature.input.accepts(current) {
                return Ok(signature.output);
            }
            let message = format!("pipe `{}` takes {}, not {current}", call.name, signature.input);
            Err(Box::new(Diagnostic::new(codes::PIPE_TYPE, call.span, message)))
        })
    }

    /// Checks one call: the pipe exists and its arguments fit its signature.
    ///
    /// # Errors
    ///
    /// An unknown pipe (with did-you-mean) or the wrong argument count or type.
    pub fn check(&self, call: &PipeCall) -> Result<PipeSignature, Box<Diagnostic>> {
        let Some(def) = self.get(&call.name) else { return Err(Box::new(self.unknown(call))) };
        let params = def.signature.args;
        if params.len() != call.args.len() {
            let message = format!("pipe `{}` takes {}, not {}", call.name, arguments(params.len()), call.args.len());
            return Err(Box::new(Diagnostic::new(codes::PIPE_CALL, call.span, message)));
        }
        let bad = params.iter().zip(&call.args).enumerate().find(|(_, (param, arg))| !param.accepts(arg));
        bad.map_or(Ok(def.signature), |(index, (param, _))| {
            let message = format!("argument {} of pipe `{}` must be {param}", index + 1, call.name);
            Err(Box::new(Diagnostic::new(codes::PIPE_CALL, call.span, message)))
        })
    }

    /// V1019 when `call` names a pipe by its old spelling; the fix writes the new name when the
    /// name's span is exact.
    #[must_use]
    pub fn old_spelling(call: &PipeCall) -> Option<Diagnostic> {
        let new = Self::renamed_to(&call.name)?;
        let message = format!("pipe `{}` is now `{new}`", call.name);
        let diagnostic = Diagnostic::new(Code::V1019, call.name_span, message).label("old spelling");
        let diagnostic = diagnostic.help(format!("write `{new}`"));
        if call.name_span.byte_range().len() != call.name.len() {
            return Some(diagnostic);
        }
        let edit = TextEdit::replace(call.name_span, new);
        Some(diagnostic.fix(Fix::certain(format!("Rename `{}` to `{new}`", call.name), vec![edit])))
    }

    fn unknown(&self, call: &PipeCall) -> Diagnostic {
        let diagnostic = Diagnostic::new(codes::PIPE_CALL, call.name_span, format!("unknown pipe `{}`", call.name));
        let mut names: Vec<&str> =
            self.pipes.keys().map(String::as_str).filter(|name| Self::renamed_to(name).is_none()).collect();
        names.sort_unstable();
        let list = names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
        let Some((name, certain)) = Self::pick(call, &names) else {
            return diagnostic.help(format!("the pipes are {list}"));
        };
        let diagnostic = diagnostic.help(format!("did you mean `{name}`?")).help(format!("the pipes are {list}"));
        if call.name_span.byte_range().len() != call.name.len() {
            return diagnostic;
        }
        let title = format!("Write `{name}`");
        let edit = vec![TextEdit::replace(call.name_span, name)];
        diagnostic.fix(if certain { Fix::certain(title, edit) } else { Fix::suggested(title, edit) })
    }

    /// The pipe `call` most likely means among `names`, and whether it differs in case alone
    /// (the only certain one, D952): else a synonym, else the nearest name within two edits.
    fn pick<'a>(call: &PipeCall, names: &[&'a str]) -> Option<(&'a str, bool)> {
        if let Some(same) = names.iter().find(|name| name.eq_ignore_ascii_case(&call.name)) {
            return Some((same, true));
        }
        let synonym = crate::pipe_synonyms::pipe_for(&call.name);
        if let Some(name) = synonym.and_then(|pipe| names.iter().find(|name| **name == pipe)) {
            return Some((name, false));
        }
        let near = names.iter().map(|name| (strsim::damerau_levenshtein(name, &call.name), *name));
        near.filter(|(distance, _)| *distance <= 2).min().map(|(_, name)| (name, false))
    }
}

/// "no arguments", "1 argument" or "2 arguments".
fn arguments(count: usize) -> String {
    match count {
        0 => "no arguments".to_owned(),
        1 => "1 argument".to_owned(),
        _ => format!("{count} arguments"),
    }
}
