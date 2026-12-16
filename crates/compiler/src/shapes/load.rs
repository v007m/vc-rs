//! `*.load.yaml`.

use super::common;
use super::types;
use super::types::{Shape, Ty, Unit};
use super::{Renamed, load_words, renamed};

/// Metrics `abortOn` names: each threshold metric but `cost`, a run total that a rolling window
/// cannot judge (D1177).
const ABORT_METRICS: &[&str] = &[
    "p50",
    "p90",
    "p95",
    "p99",
    "max",
    "errorRate",
    "rps",
    "iterations",
    "firstTokenP50",
    "firstTokenP95",
    "firstTokenP99",
    "perTokenP95",
    "outputTokens",
];

shape! {
    load_file = Shape::new("load", "A load file: existing tests as a traffic mix", &[
        types::key("name", Ty::Text).doc("Shown in the load report"),
        types::key("mix", Ty::List(&Ty::Obj(mix))).required().doc("The tests and their weights"),
        types::key("stages", Ty::List(&Ty::Obj(stage))).required().doc("Users ramp from the previous stage's count"),
        types::key("thinkTime", Ty::Either(&[Ty::Duration, Ty::Obj(think_time)])).default("0s")
            .doc("Pause between iterations"),
        types::key("expect", Ty::Enum(&["api", "all"])).default("api").doc("`all` evaluates every test's `expect`"),
        types::key("thresholds", Ty::Obj(thresholds)).doc("Matchers on load metrics"),
        types::key("abortOn", Ty::List(&Ty::Enum(ABORT_METRICS))).default("[]").doc("Stop early when one of these scenario thresholds is breached"),
    ])
    .renamed(&[common::FILE_ID, renamed("checks", Renamed::Value(load_words::checks), "D882")])
}

shape! {
    mix = Shape::new("mixEntry", "One test in the traffic mix", &[
        types::key("test", Ty::Ref).required().doc("The test's full ID").example("orders.checkout#placesOrder"),
        types::key("weight", Ty::Int).required().min(1).doc("Relative share of iterations").example("3"),
        types::key("thresholds", Ty::Obj(thresholds)).doc("Thresholds for this test only"),
    ])
}

shape! {
    stage = Shape::new("stage", "One load stage", &[
        types::key("duration", Ty::Duration).required().doc("How long the stage lasts").example("2m"),
        types::key("users", Ty::Int).required().min(0).doc("Users at the end of the stage").example("50"),
    ])
}

shape! {
    think_time = Shape::new("thinkTime", "A random pause", &[
        types::key("min", Ty::Duration).required().doc("Shortest pause"),
        types::key("max", Ty::Duration).required().doc("Longest pause"),
    ])
}

shape! {
    thresholds = Shape::new("thresholds", "Matchers on load metrics", &[
        types::key("p50", Ty::Ordering(Unit::Duration)).doc("Median latency").example("{$lt: 200ms}"),
        types::key("p90", Ty::Ordering(Unit::Duration)).doc("90th percentile latency"),
        types::key("p95", Ty::Ordering(Unit::Duration)).doc("95th percentile latency"),
        types::key("p99", Ty::Ordering(Unit::Duration)).doc("99th percentile latency"),
        types::key("max", Ty::Ordering(Unit::Duration)).doc("Slowest iteration"),
        types::key("errorRate", Ty::Ordering(Unit::Rate)).doc("Share of failed iterations").example("{$lt: 1%}"),
        types::key("rps", Ty::Ordering(Unit::Plain)).doc("Requests per second").example("{$gte: 100}"),
        types::key("iterations", Ty::Ordering(Unit::Plain)).doc("Iterations completed per second; the summary prints it as `(x/s)`").example("{$gte: 20}"),
        types::key("firstTokenP50", Ty::Ordering(Unit::Duration)).doc("Median time to the first token of a streamed `ai` call").example("{$lt: 500ms}"),
        types::key("firstTokenP95", Ty::Ordering(Unit::Duration)).doc("95th percentile time to the first token"),
        types::key("firstTokenP99", Ty::Ordering(Unit::Duration)).doc("99th percentile time to the first token"),
        types::key("perTokenP95", Ty::Ordering(Unit::Duration)).doc("95th percentile of each streamed call's mean gap between output tokens").example("{$lt: 50ms}"),
        types::key("outputTokens", Ty::Ordering(Unit::Plain)).doc("Output tokens of `ai` calls per second over the run").example("{$gte: 100}"),
        types::key("cost", Ty::Ordering(Unit::Plain)).doc("What the run's `ai` calls cost, in USD").example("{$lt: 5}"),
    ])
}

#[cfg(test)]
#[path = "load_tests.rs"]
mod tests;
