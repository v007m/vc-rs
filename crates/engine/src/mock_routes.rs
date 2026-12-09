//! `vc mock`'s route table (D994): each `http` api's method plus its path, split into
//! segments. A segment holding a reference matches any one segment; when two routes match,
//! the one with more literal segments wins, then the earlier one.

use vc_model::{ApiId, Method, Namespace, Part, Segment, Template};

/// One segment of a route's path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Text that must match as written.
    Literal(String),
    /// Any one segment; the var's name when the segment is exactly `${var.<name>}`.
    Any(Option<String>),
}

/// An api's route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub api: ApiId,
    pub method: Method,
    pub pieces: Vec<Piece>,
}

impl Route {
    /// `api`'s route.
    pub fn of(api: &vc_model::Api) -> Self {
        Self { api: api.id, method: api.method, pieces: pieces(&api.path) }
    }

    /// The route's path as the start lines show it: `/users/${var.userId}`.
    pub fn shape(&self) -> String {
        shape(&self.pieces)
    }

    /// The segments of `path` this route matches, as the values its `Any` pieces took; `None`
    /// when it does not match.
    fn captures(&self, segments: &[&str]) -> Option<Vec<String>> {
        if segments.len() != self.pieces.len() {
            return None;
        }
        let mut taken = Vec::new();
        for (piece, segment) in self.pieces.iter().zip(segments) {
            match piece {
                Piece::Literal(text) if text != segment => return None,
                Piece::Literal(_) => {}
                Piece::Any(_) => taken.push((*segment).to_owned()),
            }
        }
        Some(taken)
    }

    fn literals(&self) -> usize {
        self.pieces.iter().filter(|piece| matches!(piece, Piece::Literal(_))).count()
    }

    /// Whether `other` matches every request this route matches.
    fn same_as(&self, other: &Self) -> bool {
        self.method == other.method && alike(&self.pieces, &other.pieces)
    }
}

/// The routes in selection order.
#[derive(Clone, Debug, Default)]
pub struct Routes(Vec<Route>);

/// A request's matched route and the segments its `Any` pieces took.
pub type Found<'r> = (&'r Route, Vec<String>);

impl Routes {
    pub const fn new(routes: Vec<Route>) -> Self {
        Self(routes)
    }

    pub fn all(&self) -> &[Route] {
        &self.0
    }

    /// The route `method` and `path` (no query) reach: most literal segments, then earliest.
    pub fn find(&self, method: Method, path: &str) -> Option<Found<'_>> {
        let segments = split(path);
        let mut best: Option<Found<'_>> = None;
        for route in self.0.iter().filter(|route| route.method == method) {
            let Some(taken) = route.captures(&segments) else { continue };
            if best.as_ref().is_none_or(|(held, _)| route.literals() > held.literals()) {
                best = Some((route, taken));
            }
        }
        best
    }

    /// The earlier route that matches every request the route at `index` matches.
    pub fn shadowed_by(&self, index: usize) -> Option<ApiId> {
        let route = self.0.get(index)?;
        self.0.iter().take(index).find(|earlier| earlier.same_as(route)).map(|earlier| earlier.api)
    }
}

/// Whether two routes' pieces match the same requests: equal literals, and any reference for
/// any reference.
pub fn alike(mine: &[Piece], theirs: &[Piece]) -> bool {
    mine.len() == theirs.len()
        && mine.iter().zip(theirs).all(|pair| match pair {
            (Piece::Literal(mine), Piece::Literal(theirs)) => mine == theirs,
            (Piece::Any(_), Piece::Any(_)) => true,
            _ => false,
        })
}

/// A path's non-empty segments.
pub fn split(path: &str) -> Vec<&str> {
    path.split('/').filter(|segment| !segment.is_empty()).collect()
}

/// `pieces` written as a path: `/users/${var.userId}`, or `${…}` for any other reference.
pub fn shape(pieces: &[Piece]) -> String {
    let written = pieces.iter().map(|piece| match piece {
        Piece::Literal(text) => text.clone(),
        Piece::Any(Some(name)) => format!("${{var.{name}}}"),
        Piece::Any(None) => "${…}".to_owned(),
    });
    format!("/{}", written.collect::<Vec<_>>().join("/"))
}

/// A path template as characters and references.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Char(char),
    Ref(Option<String>),
}

/// The pieces of an api's `path`: a leading `http(s)://host` and anything before the first
/// `/` that holds a reference (a base URL written into the path) are dropped, and so is the
/// query.
pub fn pieces(path: &Template) -> Vec<Piece> {
    let tokens = from_root(&tokens(path));
    let cut = tokens.iter().position(|token| *token == Token::Char('?')).unwrap_or(tokens.len());
    let kept = tokens.get(..cut).unwrap_or_default();
    kept.split(|token| *token == Token::Char('/')).filter(|segment| !segment.is_empty()).map(piece).collect()
}

fn tokens(path: &Template) -> Vec<Token> {
    let mut tokens = Vec::new();
    for part in &path.parts {
        match part {
            Part::Literal(text) => tokens.extend(text.chars().map(Token::Char)),
            Part::Ref(reference) => tokens.push(Token::Ref(var_name(reference))),
        }
    }
    tokens
}

/// The var a reference reads when it is a plain `${var.<name>}`.
pub fn var_name(reference: &vc_model::Reference) -> Option<String> {
    let plain = reference.ns == Namespace::Var && reference.pipes.is_empty();
    match reference.path.segments.as_slice() {
        [Segment::Key(name)] if plain => Some(name.clone()),
        _ => None,
    }
}

/// The tokens from the path's first `/` on, when what comes before it is a base URL.
fn from_root(tokens: &[Token]) -> Vec<Token> {
    let text = text(tokens.get(..8).unwrap_or(tokens));
    let scheme =
        ["https://", "http://"].iter().find(|scheme| text.starts_with(*scheme)).map_or(0, |scheme| scheme.len());
    let rest = tokens.get(scheme..).unwrap_or_default();
    let slash = rest.iter().position(|token| *token == Token::Char('/')).unwrap_or(rest.len());
    let before = rest.get(..slash).unwrap_or_default();
    let based = scheme > 0 || before.iter().any(|token| matches!(token, Token::Ref(_)));
    if based { rest.get(slash..).unwrap_or_default().to_vec() } else { rest.to_vec() }
}

fn piece(segment: &[Token]) -> Piece {
    if let [Token::Ref(name)] = segment {
        return Piece::Any(name.clone());
    }
    if segment.iter().any(|token| matches!(token, Token::Ref(_))) {
        return Piece::Any(None);
    }
    Piece::Literal(text(segment))
}

/// The characters among `tokens`.
fn text(tokens: &[Token]) -> String {
    tokens.iter().filter_map(|token| if let Token::Char(c) = token { Some(*c) } else { None }).collect()
}

#[cfg(test)]
#[path = "mock_routes_tests.rs"]
mod tests;
