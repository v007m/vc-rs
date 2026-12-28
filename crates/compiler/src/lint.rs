//! The lint stage: lifecycle rules (V3xxx) over a linked project whose program was built. Each
//! rule is a [`Lint`] in a file of its own, listed once in [`LintRegistry::builtin`].

mod ai;
mod allow_reasons;
mod body_paths;
mod body_schemas;
mod config_uses;
#[cfg(test)]
mod convention_tests;
mod default_profiles;
mod deprecated_calls;
mod expired;
mod graphql;
mod graphql_names;
mod graphql_operations;
mod graphql_schemas;
mod graphql_selections;
mod graphql_undeclared;
mod graphql_values;
mod graphql_variables;
mod header_names;
mod item_ids;
mod jwt_keys;
mod load_ranges;
mod lone_keys;
mod loop_setup;
mod metric_thresholds;
mod names;
mod path_encode;
mod placeholders;
mod redact_rules;
mod scores;
mod shared_writes;
mod sigv4_scopes;
mod sigv4_secrets;
mod skip_reasons;
mod source_headers;
mod status_kinds;
mod step_ids;
mod tag_ns;
mod test_cache;
#[cfg(test)]
mod tests;
mod tls_literals;
mod urls;

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FileKind, Method, Program};
use vc_parser::Node;

use crate::graphql::{Documents, Operations};
use crate::link;
use crate::link::{Project, ProtocolRulesRegistry, Source, Today, whole_lines};

/// What a lint reads: the project's trees and the program built from them.
pub struct LintCx<'p, 'a> {
    /// The linked files.
    pub project: &'p Project<'a>,
    /// The program built from them.
    pub program: &'p Program,
    /// The compile rules of each api type, which decide an api's method.
    pub rules: &'p ProtocolRulesRegistry,
    /// The GraphQL documents of the compile, each parsed once.
    pub documents: &'p Documents<'a>,
    /// Each GraphQL document parsed once against each schema it is checked by.
    pub operations: &'p Operations,
    /// Today's date in UTC, when the caller knows it, recording what the checks read of it.
    pub today: &'p Today,
}

/// One lifecycle rule.
pub trait Lint {
    /// The code of every diagnostic it reports.
    fn code(&self) -> Code;
    /// What it finds.
    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic>;
}

/// The lints the stage runs, in order.
pub struct LintRegistry {
    lints: Vec<Box<dyn Lint>>,
}

impl LintRegistry {
    /// Every built-in lint.
    pub fn builtin() -> Self {
        let lints: Vec<Box<dyn Lint>> = vec![
            Box::new(default_profiles::DefaultProfiles),
            Box::new(skip_reasons::SkipReasons),
            Box::new(allow_reasons::AllowReasons),
            Box::new(expired::SKIPS),
            Box::new(shared_writes::SharedWrites),
            Box::new(test_cache::TestCache),
            Box::new(deprecated_calls::DeprecatedCalls),
            Box::new(lone_keys::LoneKeys),
            Box::new(load_ranges::LoadRanges),
            Box::new(metric_thresholds::ThresholdMatchers),
            Box::new(metric_thresholds::ThresholdUnits),
            Box::new(header_names::HeaderNames),
            Box::new(redact_rules::RedactRules),
            Box::new(body_schemas::BodySchemas),
            Box::new(graphql_operations::GraphqlOperations),
            Box::new(graphql_variables::GraphqlVariables),
            Box::new(graphql_undeclared::GraphqlUndeclared),
            Box::new(graphql_schemas::GraphqlSchemas),
            Box::new(graphql_values::GraphqlValues),
            Box::new(graphql_selections::GraphqlSelections),
            Box::new(sigv4_scopes::Sigv4Scopes),
            Box::new(jwt_keys::ShortHmacKeys),
            Box::new(status_kinds::StatusKinds),
        ];
        Self { lints }
    }

    /// The naming-convention lints (V4, D180): warnings, each a registry entry like the rest.
    pub fn conventions() -> Self {
        let lints: Vec<Box<dyn Lint>> = vec![
            Box::new(item_ids::TestIds),
            Box::new(item_ids::ApiIds),
            Box::new(step_ids::StepIds),
            Box::new(names::FileNames),
            Box::new(names::Labels),
            Box::new(tag_ns::NamespacedTags),
            Box::new(urls::ApiUrls),
            Box::new(placeholders::PathPlaceholders),
            Box::new(path_encode::PathEncode),
            Box::new(body_paths::JsonPaths),
            Box::new(expired::ALLOWED_FAILURES),
            Box::new(source_headers::SourceHeaders),
            Box::new(tls_literals::TlsLiterals),
            Box::new(sigv4_secrets::Sigv4Secrets),
            Box::new(jwt_keys::JwtKeys),
            Box::new(graphql_names::GraphqlNames),
            Box::new(ai::UnknownPrices),
            Box::new(ai::StreamsOverHttp),
            Box::new(scores::IdleThresholds),
            Box::new(scores::SelfJudges),
            Box::new(loop_setup::LoopSetup),
        ];
        Self { lints }
    }

    /// Runs every lint over `cx`.
    pub fn run(&self, cx: &LintCx<'_, '_>) -> Diagnostics {
        self.lints.iter().flat_map(|lint| lint.check(cx)).collect()
    }
}

impl<'a> LintCx<'_, 'a> {
    /// Every test file.
    fn test_files(&self) -> impl Iterator<Item = &Source<'a>> {
        self.project.sources.iter().filter(|source| source.kind == FileKind::Test)
    }

    /// Every test, with its file.
    fn tests(&self) -> impl Iterator<Item = (&Source<'a>, &'a Node)> {
        self.test_files().flat_map(|source| link::list(source.root, "tests").iter().map(move |test| (source, test)))
    }

    /// The method the `call` at `node` sends, as its api's type decides: a `graphql` api's is
    /// `POST` (D343).
    fn method(&self, source: &Source<'_>, node: &Node) -> Option<Method> {
        let call = link::text(node, "call")?;
        let item = *self.project.apis.get(&source.resolve(call))?;
        let protocol = self.project.protocol(self.project.source(item).root, item.node);
        Some(self.rules.get(protocol).ok()?.method(item.node))
    }
}
