//! The part of GraphQL the demo's `/graphql` reads (D349): queries and mutations, named or not,
//! with variables, aliases, arguments and nested selections. Fragments, directives, block strings
//! and subscriptions are refused, in words.

use std::collections::BTreeMap;
use std::iter::Peekable;
use std::str::Chars;

use serde_json::{Map, Number, Value};

/// How deep a selection or a value may nest, so a hostile document cannot exhaust the stack.
const MAX_DEPTH: usize = 16;

/// What an operation may be; a subscription is refused.
const KINDS: [(&str, Kind); 2] = [("query", Kind::Query), ("mutation", Kind::Mutation)];

/// The words that are not enum values.
const KEYWORDS: [(&str, Value); 3] =
    [("true", Value::Bool(true)), ("false", Value::Bool(false)), ("null", Value::Null)];

type Source<'a> = Peekable<Chars<'a>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Query,
    Mutation,
}

/// An argument's value: a variable's name, or a value written in the document.
#[derive(Clone, PartialEq, Eq)]
pub enum Input {
    Var(String),
    Const(Value),
}

/// A variable an operation declares.
pub struct Declared {
    /// Non-null, with no default.
    pub required: bool,
    pub default: Option<Value>,
}

/// An argument written on a field.
pub struct Argument {
    pub name: String,
    pub value: Input,
}

pub struct Field {
    pub alias: Option<String>,
    pub name: String,
    pub args: Vec<Argument>,
    pub selection: Vec<Field>,
}

impl Field {
    /// The key the field answers under: its alias, else its name.
    pub fn key(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

pub struct Operation {
    pub kind: Kind,
    pub name: Option<String>,
    pub variables: BTreeMap<String, Declared>,
    pub selection: Vec<Field>,
}

#[derive(Clone, PartialEq)]
enum Token {
    Punct(char),
    Name(String),
    Number(Number),
    Text(String),
}

/// The operations of `source`, or why it does not parse.
pub fn parse(source: &str) -> Result<Vec<Operation>, String> {
    let mut parser = Parser { tokens: tokenize(source)?, at: 0, depth: 0 };
    let mut operations = Vec::new();
    while parser.peek().is_some() {
        operations.push(parser.operation()?);
    }
    if operations.is_empty() {
        return Err("the document has no operation".to_owned());
    }
    Ok(operations)
}

fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    let mut chars = source.chars().peekable();
    let mut found = Vec::new();
    loop {
        skip_ignored(&mut chars);
        let Some(&next) = chars.peek() else { return Ok(found) };
        found.push(token(next, &mut chars)?);
    }
}

/// Skips white space, commas and comments.
fn skip_ignored(chars: &mut Source<'_>) {
    while let Some(&next) = chars.peek() {
        if next == '#' {
            let _comment = chars.by_ref().take_while(|c| *c != '\n').count();
        } else if next.is_whitespace() || next == ',' || next == '\u{feff}' {
            let _consumed = chars.next();
        } else {
            return;
        }
    }
}

fn token(next: char, chars: &mut Source<'_>) -> Result<Token, String> {
    match next {
        '{' | '}' | '(' | ')' | '[' | ']' | ':' | '!' | '=' | '$' => {
            let _consumed = chars.next();
            Ok(Token::Punct(next))
        }
        '"' => text(chars).map(Token::Text),
        '-' | '0'..='9' => number(chars).map(Token::Number),
        '_' | 'a'..='z' | 'A'..='Z' => Ok(Token::Name(name(chars))),
        '.' | '@' => Err("the demo runs no fragments or directives".to_owned()),
        other => Err(format!("unexpected character {other:?}")),
    }
}

fn name(chars: &mut Source<'_>) -> String {
    let mut word = String::new();
    while let Some(next) = chars.next_if(|c| *c == '_' || c.is_ascii_alphanumeric()) {
        word.push(next);
    }
    word
}

fn number(chars: &mut Source<'_>) -> Result<Number, String> {
    let mut digits = String::new();
    while let Some(next) = chars.next_if(|c| c.is_ascii_digit() || "-+.eE".contains(*c)) {
        digits.push(next);
    }
    let whole = digits.parse::<i64>().ok().map(Number::from);
    let parsed = whole.or_else(|| digits.parse::<f64>().ok().and_then(Number::from_f64));
    parsed.ok_or_else(|| format!("{digits:?} is not a number"))
}

fn text(chars: &mut Source<'_>) -> Result<String, String> {
    let _consumed = chars.next();
    let mut out = String::new();
    loop {
        match chars.next() {
            Some('"') if out.is_empty() && chars.peek() == Some(&'"') => {
                return Err("the demo runs no block strings".to_owned());
            }
            Some('"') => return Ok(out),
            Some('\\') => out.push(escape(chars)?),
            Some('\n') | None => return Err("a string is not closed".to_owned()),
            Some(other) => out.push(other),
        }
    }
}

fn escape(chars: &mut Source<'_>) -> Result<char, String> {
    let bad = || "a string has an escape the demo cannot read".to_owned();
    Ok(match chars.next().ok_or_else(bad)? {
        escaped @ ('"' | '\\' | '/') => escaped,
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'b' => '\u{8}',
        'f' => '\u{c}',
        'u' => {
            let digits: String = chars.by_ref().take(4).collect();
            u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32).ok_or_else(bad)?
        }
        _ => return Err(bad()),
    })
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn eat(&mut self, punct: char) -> bool {
        let found = self.peek() == Some(&Token::Punct(punct));
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, punct: char) -> Result<(), String> {
        if self.eat(punct) { Ok(()) } else { Err(format!("expected `{punct}`, found {}", self.describe())) }
    }

    fn describe(&self) -> String {
        match self.peek() {
            None => "the end of the document".to_owned(),
            Some(Token::Punct(punct)) => format!("`{punct}`"),
            Some(Token::Name(word)) => format!("`{word}`"),
            Some(Token::Number(number)) => format!("`{number}`"),
            Some(Token::Text(_)) => "a string".to_owned(),
        }
    }

    fn name(&mut self) -> Result<String, String> {
        match self.peek() {
            Some(Token::Name(word)) => {
                let word = word.clone();
                self.at += 1;
                Ok(word)
            }
            _ => Err(format!("expected a name, found {}", self.describe())),
        }
    }

    /// Runs `parse` one level deeper.
    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        if self.depth >= MAX_DEPTH {
            return Err(format!("the document nests more than {MAX_DEPTH} levels deep"));
        }
        self.depth += 1;
        let parsed = parse(self);
        self.depth -= 1;
        parsed
    }

    fn operation(&mut self) -> Result<Operation, String> {
        if self.peek() == Some(&Token::Punct('{')) {
            let selection = self.selection()?;
            return Ok(Operation { kind: Kind::Query, name: None, variables: BTreeMap::new(), selection });
        }
        let kind = self.kind()?;
        let name = if matches!(self.peek(), Some(Token::Name(_))) { Some(self.name()?) } else { None };
        let variables = if self.eat('(') { self.declarations()? } else { BTreeMap::new() };
        Ok(Operation { kind, name, variables, selection: self.selection()? })
    }

    fn kind(&mut self) -> Result<Kind, String> {
        let word = self.name()?;
        if word == "subscription" {
            return Err("the demo runs no subscriptions".to_owned());
        }
        let found = KINDS.iter().find(|(keyword, _)| *keyword == word);
        found.map(|(_, kind)| *kind).ok_or_else(|| format!("expected `query` or `mutation`, found `{word}`"))
    }

    fn declarations(&mut self) -> Result<BTreeMap<String, Declared>, String> {
        let mut found = BTreeMap::new();
        while !self.eat(')') {
            self.expect('$')?;
            let name = self.name()?;
            self.expect(':')?;
            let non_null = self.type_ref()?;
            let default = if self.eat('=') { Some(self.constant()?) } else { None };
            found.insert(name, Declared { required: non_null && default.is_none(), default });
        }
        Ok(found)
    }

    /// Reads a type; whether it is non-null.
    fn type_ref(&mut self) -> Result<bool, String> {
        if self.eat('[') {
            self.type_ref()?;
            self.expect(']')?;
        } else {
            drop(self.name()?);
        }
        Ok(self.eat('!'))
    }

    fn selection(&mut self) -> Result<Vec<Field>, String> {
        self.expect('{')?;
        let mut fields = Vec::new();
        while !self.eat('}') {
            fields.push(self.nested(Self::field)?);
        }
        if fields.is_empty() { Err("a selection names at least one field".to_owned()) } else { Ok(fields) }
    }

    fn field(&mut self) -> Result<Field, String> {
        let first = self.name()?;
        let (alias, name) = if self.eat(':') { (Some(first), self.name()?) } else { (None, first) };
        let args = if self.eat('(') { self.arguments()? } else { Vec::new() };
        let opens = self.peek() == Some(&Token::Punct('{'));
        let selection = if opens { self.selection()? } else { Vec::new() };
        Ok(Field { alias, name, args, selection })
    }

    fn arguments(&mut self) -> Result<Vec<Argument>, String> {
        let mut found = Vec::new();
        while !self.eat(')') {
            let name = self.name()?;
            self.expect(':')?;
            let value = if self.eat('$') { Input::Var(self.name()?) } else { Input::Const(self.constant()?) };
            found.push(Argument { name, value });
        }
        Ok(found)
    }

    fn constant(&mut self) -> Result<Value, String> {
        let described = self.describe();
        match self.advance() {
            Some(Token::Number(number)) => Ok(Value::Number(number)),
            Some(Token::Text(text)) => Ok(Value::String(text)),
            Some(Token::Name(word)) => Ok(keyword(word)),
            Some(Token::Punct('[')) => self.nested(Self::list),
            Some(Token::Punct('{')) => self.nested(Self::object),
            _ => Err(format!("expected a value, found {described}")),
        }
    }

    fn list(&mut self) -> Result<Value, String> {
        let mut items = Vec::new();
        while !self.eat(']') {
            items.push(self.constant()?);
        }
        Ok(Value::Array(items))
    }

    fn object(&mut self) -> Result<Value, String> {
        let mut members = Map::new();
        while !self.eat('}') {
            let name = self.name()?;
            self.expect(':')?;
            members.insert(name, self.constant()?);
        }
        Ok(Value::Object(members))
    }
}

/// `true`, `false` and `null`; any other bare word is an enum value, read as its text.
fn keyword(word: String) -> Value {
    let known = KEYWORDS.iter().find(|(spelled, _)| *spelled == word);
    known.map_or(Value::String(word), |(_, value)| value.clone())
}

#[cfg(test)]
#[path = "graphql_parse_tests.rs"]
mod tests;
