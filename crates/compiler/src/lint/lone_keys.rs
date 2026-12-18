//! V2211: a key that does something only beside another one that is missing: `parallel`
//! without `repeat` or `forEach`, an `abortOn` metric no threshold names, and in an
//! `http.tls.clients` entry `cert` without `key`, `key` without `cert`, or `passphrase` without
//! `pkcs12` (D350); on a test, `defaults` without `steps`, and `body`, `poll`, `exchange`, `save`,
//! `loop` and `tools` beside `steps`, which no step takes from the test (D851).

use vc_diagnostics::{Code, Diagnostic};
use vc_model::FileKind;
use vc_parser::{Entry, Node};

use super::{Lint, LintCx};
use crate::link;
use crate::link::Source;

/// Each `http.tls.clients` key, the partner it needs, and the help when that partner is missing.
const TLS_PARTNERS: [(&str, &str, &str); 3] = [
    ("cert", "key", "a PEM client certificate needs `cert` and `key`: add `key`, or give `pkcs12` instead"),
    ("key", "cert", "a PEM client certificate needs `cert` and `key`: add `cert`, or give `pkcs12` instead"),
    ("passphrase", "pkcs12", "`passphrase` unlocks a `pkcs12` bundle: add `pkcs12`, or remove `passphrase`"),
];

/// The keys a test with `steps` cannot write beside them: a step sends its own `body`, `poll` and
/// `exchange` and saves its own values, and loops with its own `loop` and `tools` (D1350); the
/// other four have moved into `defaults` (D851).
const BESIDE_STEPS: [&str; 10] =
    ["body", "poll", "exchange", "save", "auth", "headers", "query", "expect", "loop", "tools"];

/// The keys of [`BESIDE_STEPS`] that `defaults` can hold.
const SHAREABLE: [&str; 4] = ["auth", "headers", "query", "expect"];

/// Reports every key whose partner is missing.
pub struct LoneKeys;

impl Lint for LoneKeys {
    fn code(&self) -> Code {
        Code::V2211
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for source in &cx.project.sources {
            found.extend(link::actions(source).into_iter().filter_map(|action| self.parallel(action)));
            if source.kind == FileKind::Test {
                found.extend(link::list(source.root, "tests").iter().flat_map(|test| self.defaults(test)));
            }
            if source.kind == FileKind::Load {
                found.extend(self.abort_on(source));
            }
            if source.kind == FileKind::Config {
                found.extend(link::tls_clients(source.root).iter().flat_map(|client| self.tls_client(client)));
            }
        }
        found
    }
}

impl LoneKeys {
    /// `parallel` on an action that does not loop.
    fn parallel(&self, action: &Node) -> Option<Diagnostic> {
        let entry = action.entry("parallel")?;
        if action.get("repeat").is_some() || action.get("forEach").is_some() {
            return None;
        }
        let diagnostic = Diagnostic::new(self.code(), entry.key_span, "`parallel` on an action that does not loop");
        let diagnostic = diagnostic.label("needs `repeat` or `forEach`");
        Some(diagnostic.help(
            "`parallel` sets how many iterations run at a time: add `repeat: 10` or `forEach`, or remove `parallel`",
        ))
    }

    /// `defaults` on a test without `steps`, and the keys a test with `steps` cannot write beside them.
    fn defaults(&self, test: &Node) -> Vec<Diagnostic> {
        if test.get("steps").is_none() {
            let entry = test.entry("defaults");
            return entry.map(|entry| self.unneeded(entry)).into_iter().collect();
        }
        BESIDE_STEPS.iter().filter_map(|key| test.entry(key)).map(|entry| self.beside(entry)).collect()
    }

    fn unneeded(&self, entry: &Entry) -> Diagnostic {
        Diagnostic::new(self.code(), entry.key_span, "`defaults` on a test without `steps`")
            .label("needs `steps`")
            .help("`defaults` is what every step starts from: use `steps`, or write its keys on the test itself")
    }

    fn beside(&self, entry: &Entry) -> Diagnostic {
        let key = entry.key.as_str();
        let message = format!("`{key}` beside `steps` is taken by no step");
        let help = if SHAREABLE.contains(&key) {
            format!("write `{key}` inside `defaults`, which already holds keys")
        } else {
            format!("write `{key}` on the step that needs it")
        };
        Diagnostic::new(self.code(), entry.key_span, message).label("needs a step of its own").help(help)
    }

    /// The `abortOn` metrics that neither the scenario's nor a mix test's `thresholds` name.
    fn abort_on(&self, source: &Source<'_>) -> Vec<Diagnostic> {
        let root = source.root;
        let holders = std::iter::once(root).chain(link::list(root, "mix"));
        let named: Vec<&str> = holders
            .filter_map(|holder| holder.get("thresholds"))
            .flat_map(Node::entries)
            .map(|entry| entry.key.as_str())
            .collect();
        let metrics = link::list(root, "abortOn").iter().filter_map(|node| Some((node, node.as_str()?)));
        metrics
            .filter(|(_, metric)| !named.contains(metric))
            .map(|(node, metric)| self.unthresholded(node, metric))
            .collect()
    }

    /// `cert` or `key` without the other, and `passphrase` without `pkcs12`, in a client entry. A
    /// `cert` or `key` beside `pkcs12` is V1016, a link error, so these lints do not run then.
    fn tls_client(&self, client: &Node) -> Vec<Diagnostic> {
        let lone = TLS_PARTNERS.into_iter().filter(|(_, partner, _)| client.get(partner).is_none());
        lone.filter_map(|(key, partner, help)| Some(self.unpaired(client.entry(key)?, (partner, help)))).collect()
    }

    fn unpaired(&self, entry: &Entry, (partner, help): (&str, &str)) -> Diagnostic {
        let message = format!("`{}` without `{partner}`", entry.key);
        Diagnostic::new(self.code(), entry.key_span, message).label(format!("needs `{partner}`")).help(help)
    }

    fn unthresholded(&self, node: &Node, metric: &str) -> Diagnostic {
        let message = format!("`abortOn` names `{metric}`, which has no threshold");
        Diagnostic::new(self.code(), node.span, message)
            .label("never breached")
            .note("a run stops early only when a threshold on the metric is breached")
            .help(format!(
                "add a threshold such as `thresholds: {{{metric}: {{$lt: …}}}}`, or remove `{metric}` from `abortOn`"
            ))
    }
}
