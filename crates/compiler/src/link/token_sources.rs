//! The auths an `oauth2TokenExchange` takes its tokens from (D1544, D1547): `subjectAuth` and
//! `actorAuth` must name an auth that gets a token (V2329), and auths must not take tokens from
//! each other in a loop (V2330), which would leave each waiting on the other's single fetch.
//! An unknown ID is V2002, reported with the other references.

use std::collections::HashMap;

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_parser::Node;

use super::project::{self, Project};
use crate::shapes::article;

/// The keys that name the auth a token comes from.
pub const SOURCE_KEYS: [&str; 2] = ["subjectAuth", "actorAuth"];

/// The auth types that put no token in an `authorization` header after a scheme word.
const NO_TOKEN: [&str; 5] = ["basic", "digest", "apiKey", "mtls", "awsSigV4"];

/// The word that turns auth off.
const NONE: &str = "none";

/// One `subjectAuth` or `actorAuth`: the key, the auth it names and the node naming it.
struct Edge<'a> {
    key: &'static str,
    to: &'a str,
    node: &'a Node,
}

/// Every config auth's token sources against the rules.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let Some(config) = project.config() else { return Diagnostics::new() };
    let auths = project::list(config.root, "auth");
    let kinds: HashMap<&str, &str> =
        auths.iter().filter_map(|auth| Some((id(auth)?, project::text(auth, "type")?))).collect();
    let edges: Vec<(&str, Vec<Edge<'_>>)> = auths.iter().filter_map(|auth| Some((id(auth)?, sources(auth)))).collect();
    let mut diagnostics: Diagnostics =
        edges.iter().flat_map(|(_, out)| out).filter_map(|edge| no_token(edge, &kinds)).collect();
    let graph: HashMap<&str, &[Edge<'_>]> = edges.iter().map(|(from, out)| (*from, out.as_slice())).collect();
    let mut walk = Walk { graph: &graph, open: Vec::new(), done: Vec::new(), found: Diagnostics::new() };
    for (from, _) in &edges {
        walk.visit(from);
    }
    diagnostics.extend(walk.found);
    diagnostics
}

/// The auth's `id`.
fn id(auth: &Node) -> Option<&str> {
    project::text(auth, "id")
}

/// The auths `auth` takes tokens from: each source key's ID, written alone or as `use`.
fn sources(auth: &Node) -> Vec<Edge<'_>> {
    let named = SOURCE_KEYS.iter().filter_map(|key| Some((*key, auth.get(key)?)));
    let named = named.filter_map(|(key, value)| {
        let node = value.get("use").unwrap_or(value);
        Some(Edge { key, to: node.as_str()?, node })
    });
    named.collect()
}

/// V2329 at a source that names `none` or an auth of a type that gets no token.
fn no_token(edge: &Edge<'_>, kinds: &HashMap<&str, &str>) -> Option<Diagnostic> {
    let what = if edge.to == NONE {
        "no auth".to_owned()
    } else {
        let kind = kinds.get(edge.to).filter(|kind| NO_TOKEN.contains(kind))?;
        format!("{} auth", article(&format!("`{kind}`")))
    };
    let message = format!("`{}` names {what}, which gives no token", edge.key);
    let diagnostic = Diagnostic::new(Code::V2329, edge.node.span, message)
        .label("there is no token to exchange here")
        .help("name an auth that gets a token, such as a `bearer`, `jwt`, `flow`, `plugin` or `oauth2*` one, or write the token as a var");
    Some(diagnostic)
}

/// A depth-first walk that reports each loop once, at the source that closes it.
struct Walk<'g, 'a> {
    graph: &'g HashMap<&'a str, &'g [Edge<'a>]>,
    open: Vec<&'a str>,
    done: Vec<&'a str>,
    found: Diagnostics,
}

impl<'a> Walk<'_, 'a> {
    fn visit(&mut self, from: &'a str) {
        if self.done.contains(&from) || self.open.contains(&from) {
            return;
        }
        self.open.push(from);
        for edge in self.graph.get(from).copied().unwrap_or_default() {
            if self.open.contains(&edge.to) {
                self.found.push(self.cycle(edge));
            } else {
                self.visit(edge.to);
            }
        }
        self.open.pop();
        self.done.push(from);
    }

    /// V2330 for the loop `edge` closes back into the open path.
    fn cycle(&self, edge: &Edge<'_>) -> Diagnostic {
        let start = self.open.iter().position(|id| *id == edge.to).unwrap_or_default();
        let mut chain: Vec<&str> = self.open[start..].to_vec();
        chain.push(edge.to);
        let message = format!("auths take tokens from each other in a loop: {}", chain.join(" → "));
        Diagnostic::new(Code::V2330, edge.node.span, message)
            .label("this source closes the loop")
            .help("each auth would wait on the other's token; take one of them from a var with `subjectToken` or `actorToken`")
    }
}

#[cfg(test)]
#[path = "token_sources_tests.rs"]
mod tests;
