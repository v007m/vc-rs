//! A test's `summary` (D1300) and `matrix` (D1314): the reducers per score label, the metrics,
//! and the settings they share. Every gate is an ordering matcher and every value literal
//! (D1301); what a key needs beside it is checked in link (`link/summary.rs`, `link/matrix.rs`).

use vc_diagnostics::Code;

use super::types;
use super::types::{Shape, Ty, Unit};

/// A share gate: `{$gte: 0.9}` or `{$gte: 90%}`.
const SHARE: Ty = Ty::Ordering(Unit::Rate);

/// A plain-number gate.
const PLAIN: Ty = Ty::Ordering(Unit::Plain);

/// A latency gate.
const LATENCY: Ty = Ty::Ordering(Unit::Duration);

/// `passAny` and `passAll`: a whole number k, measured, or a share gate.
const PASS_K: Ty = Ty::Either(&[Ty::Int, SHARE]);

/// The literal value of one matrix var: a list of scalars.
pub const MATRIX: Ty = Ty::MapOf(&Ty::List(&Ty::Value));

shape! {
    /// `summary` on a test (D1300).
    summary = Shape::new("summary", "Run-level reducers over a test's scores, with cost and latency gates", &[
        types::key("scores", Ty::MapOf(&Ty::Obj(summary_entry))).doc("Reducers per `expect.scores` label of the test")
            .example("{grounded: {passRate: {$gte: 90%}}}"),
        types::key("overall", Ty::Obj(summary_entry)).doc("Per instance, the weighted mean of the score entries: `mean`, `passRate`, `ci`, `diff` and `excluded`")
            .example("{mean: {$gte: 0.8}}"),
        types::key("cost", PLAIN).doc("The calls' total `response.ai.cost` per cell, in USD").example("{$lt: 2}"),
        types::key("p50", LATENCY).doc("Median call latency per cell").example("{$lt: 800ms}"),
        types::key("p90", LATENCY).doc("90th percentile call latency per cell"),
        types::key("p95", LATENCY).doc("95th percentile call latency per cell").example("{$lt: 1500ms}"),
        types::key("p99", LATENCY).doc("99th percentile call latency per cell"),
        types::key("max", LATENCY).doc("Slowest call per cell"),
        types::key("firstTokenP50", LATENCY).doc("Median time to the first token of a streamed `ai` call"),
        types::key("firstTokenP95", LATENCY).doc("95th percentile time to the first token").example("{$lt: 800ms}"),
        types::key("firstTokenP99", LATENCY).doc("99th percentile time to the first token"),
        types::key("perTokenP95", LATENCY).doc("95th percentile of each streamed call's mean gap between output tokens"),
        types::key("cluster", Ty::Text).doc("The example column whose equal values make one cluster, for clustered intervals")
            .example("source"),
        types::key("baseline", Ty::Obj(baseline)).doc("What `diff` compares against: a matrix cell or another test")
            .example("{cell: {model: gpt-6}}"),
    ])
}

shape! {
    /// One entry under `summary.scores.<label>`, or `summary.overall` (D1301).
    summary_entry = Shape::new("summaryEntry", "Reducers over one score label's samples: measured, and gated where a matcher is written", &[
        types::key("passRate", SHARE).default("measured").doc("Share of passing samples, rows weighted equally").example("{$gte: 90%}"),
        types::key("mean", PLAIN).default("measured").doc("Mean score value").example("{$gte: 0.8}"),
        types::key("ci", Ty::Int).default("none: gates judge the point estimate; intervals show at 95%")
            .doc("80, 90, 95 or 99: `$gte` and `$gt` judge the interval's lower end, `$lte` and `$lt` its upper end").example("95"),
        types::key("k", Ty::Int).min(1).default("the samples per row").doc("The k of `passAny` and `passAll`, at most `repeat`").example("3"),
        types::key("passAny", PASS_K).doc("pass@k: a whole number measures it with that k; a matcher gates it").example("{$gte: 95%}"),
        types::key("passAll", PASS_K).doc("pass^k: a whole number measures it with that k; a matcher gates it").example("{$gte: 70%}"),
        types::key("groupBy", Ty::Text).doc("The example column whose values group the rows, or `tag:<ns>` for each row's tags in a namespace; needs `examples`").example("topic"),
        types::key("groupBaseline", Ty::Value).doc("The group `gap` is measured against; needs `groupBy`").example("billing"),
        types::key("gap", PLAIN).default("measured with `groupBy`").doc("The largest difference between group means").example("{$lte: 0.1}"),
        types::key("worstGroup", PLAIN).default("measured with `groupBy`").doc("The lowest group mean; needs `groupBy`").example("{$gte: 0.9}"),
        types::key("entropy", PLAIN).doc("Mean within-unit entropy of the categories, in bits").example("{$gte: 0.5}"),
        types::key("distribution", Ty::Obj(distribution)).doc("Category shares, and their distance to a reference").example("{}"),
        types::key("diff", PLAIN).default("measured with `summary.baseline`").doc("Paired difference of means against the baseline; needs `examples`")
            .example("{$gte: -0.05}"),
        types::key("excluded", SHARE).default("measured").doc("Share of samples that were unknown, error or missing").example("{$lte: 10%}"),
        types::key("labels", Ty::Text).doc("The example column of human `pass`/`fail` labels, for judge agreement").example("humanVerdict"),
        types::key("tpr", SHARE).default("measured with `labels`").doc("Agreement on human-pass rows").example("{$gte: 80%}"),
        types::key("tnr", SHARE).default("measured with `labels`").doc("Agreement on human-fail rows").example("{$gte: 80%}"),
        types::key("kappa", PLAIN).default("measured with `labels`").doc("Cohen's κ against the human labels").example("{$gte: 0.6}"),
    ])
}

shape! {
    /// `distribution` in a summary entry (D1309).
    distribution = Shape::new("summaryDistribution", "Category shares, and their total-variation distance to a reference", &[
        types::key("reference", Ty::MapOf(&Ty::Value)).doc("Each category's expected share; they sum to 1").example("{yes: 0.5, no: 0.5}"),
        types::key("distance", PLAIN).doc("Total-variation distance to `reference`, from 0 to 1").example("{$lte: 0.2}"),
    ])
}

shape! {
    /// `baseline` in a summary (D1310).
    baseline = Shape::new("summaryBaseline", "What `diff` compares against", &[
        types::key("cell", Ty::MapOf(&Ty::Value)).doc("The target cell with these matrix vars set to these values").example("{model: gpt-6}"),
        types::key("test", Ty::Ref).doc("Another test with the same `examples`, paired by row").example("support.refunds#answersWithClaude"),
    ])
    .one_of(&["cell", "test"], Code::V2223)
}
