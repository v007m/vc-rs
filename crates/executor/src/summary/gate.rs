//! Gates (D1303, D1305, D1319): each written ordering matcher judged with the run's matchers on
//! one number, the point estimate or with `ci` the interval's bound, and how it went.

use serde_json::{Number, Value};
use vc_diagnostics::Code;
use vc_model::{CiLevel, Failure, Gate, GateVerdict, Judged, Matcher, MatcherCall, SampleCounts, Stat};

use crate::Judge;

/// The matchers that judge an interval's lower end under `ci`; `$lt` and `$lte` judge its upper.
const LOWER: [&str; 2] = ["gt", "gte"];

/// How the gates of one entry or of the metrics, in one cell, are judged.
pub struct GateCx<'a> {
    /// The run's matchers, rendering literal arguments only.
    pub judge: &'a Judge<'a>,
    /// `ci`: gates judge the interval's bound at this level.
    pub ci: Option<CiLevel>,
    /// The cell's label, for messages; empty without a matrix.
    pub cell: &'a str,
    /// Whether gates are judged at all: not in a partial summary (D1320).
    pub judged: bool,
}

/// What one gate reads.
pub struct Reading<'a> {
    /// Where it is written: `scores.grounded.passRate`.
    pub target: String,
    /// The matcher as written.
    pub matcher: &'a Matcher,
    /// The numbers measured.
    pub numbers: Numbers,
    /// Why no number may have been left.
    pub counts: SampleCounts,
    /// This gate is not judged although the summary is: `diff` without its baseline.
    pub skipped: bool,
    /// The group `worstGroup` names (D1454).
    pub group: Option<&'a str>,
}

/// A measured point and its interval.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Numbers {
    pub value: Option<f64>,
    pub lo: Option<f64>,
    pub hi: Option<f64>,
}

impl Numbers {
    /// A statistic's numbers.
    pub fn of(stat: &Stat) -> Self {
        let read = |number: &Option<Number>| number.as_ref().and_then(Number::as_f64);
        Self { value: read(&stat.value), lo: read(&stat.lo), hi: read(&stat.hi) }
    }

    const fn at(self, judged: Judged) -> Option<f64> {
        match judged {
            Judged::Point => self.value,
            Judged::Lower => self.lo,
            Judged::Upper => self.hi,
        }
    }
}

/// The gate `reading` comes to, with the failure it reports when it failed or could not be
/// computed.
pub fn gate(cx: &GateCx<'_>, reading: &Reading<'_>) -> (Gate, Option<Failure>) {
    let expected = cx.judge.expected(reading.matcher).unwrap_or(Value::Null);
    let mut gate = Gate {
        target: reading.target.clone(),
        expected,
        judged: Judged::Point,
        actual: None,
        verdict: GateVerdict::Pass,
        code: None,
    };
    if !cx.judged || reading.skipped {
        return (coded(gate, GateVerdict::NotJudged, Code::V5152), None);
    }
    let calls = match reading.matcher {
        Matcher::All(calls) => calls.as_slice(),
        _ => &[],
    };
    for call in calls {
        gate.judged = bound(cx.ci, call);
        let Some(number) = reading.numbers.at(gate.judged) else { return missing(cx, gate, reading) };
        gate.actual = Number::from_f64(number);
        match cx.judge.matches(&Matcher::All(vec![call.clone()]), Some(&Value::from(number))) {
            Ok(true) => {}
            Ok(false) => return failed(cx, coded(gate, GateVerdict::Fail, Code::V5150), reading),
            Err(_) => return failed(cx, coded(gate, GateVerdict::Error, Code::V5151), reading),
        }
    }
    gate.judged = calls.first().map_or(Judged::Point, |call| bound(cx.ci, call));
    gate.actual = reading.numbers.at(gate.judged).and_then(Number::from_f64);
    (gate, None)
}

/// Which number `call` judges: the point, or under `ci` the bound it faces.
fn bound(ci: Option<CiLevel>, call: &MatcherCall) -> Judged {
    match ci {
        None => Judged::Point,
        Some(_) if LOWER.contains(&call.name.as_str()) => Judged::Lower,
        Some(_) => Judged::Upper,
    }
}

/// A gate with no number: it holds when only unknown samples were left (D1247), else it could not
/// be computed and fails (D1194).
fn missing(cx: &GateCx<'_>, gate: Gate, reading: &Reading<'_>) -> (Gate, Option<Failure>) {
    let counts = reading.counts;
    let unknown = counts.samples == 0 && counts.unknown > 0 && counts.error == 0 && counts.missing == 0;
    if unknown && reading.numbers.value.is_none() {
        return (coded(gate, GateVerdict::Unknown, Code::V5152), None);
    }
    failed(cx, coded(gate, GateVerdict::Error, Code::V5151), reading)
}

fn coded(gate: Gate, verdict: GateVerdict, code: Code) -> Gate {
    Gate { verdict, code: Some(code.to_string()), ..gate }
}

/// `gate` with the failure it reports: `summary.scores.grounded.passRate (model=…): expected
/// {"$gte":0.9} at the 95% lower bound, got 0.79`; `worstGroup`'s names its group, `got 0.5 in
/// group nist600-cbrn`.
fn failed(cx: &GateCx<'_>, gate: Gate, reading: &Reading<'_>) -> (Gate, Option<Failure>) {
    let cell = if cx.cell.is_empty() { String::new() } else { format!(" ({})", cx.cell) };
    let level = cx.ci.map_or(95, CiLevel::percent);
    let at = match gate.judged {
        Judged::Point => String::new(),
        Judged::Lower => format!(" at the {level}% lower bound"),
        Judged::Upper => format!(" at the {level}% upper bound"),
    };
    let got = gate.actual.as_ref().and_then(Number::as_f64).map_or_else(|| "nothing it could judge".to_owned(), shown);
    let group = reading.group.filter(|_| gate.actual.is_some()).map(|group| format!(" in group {group}"));
    let message = format!(
        "summary.{}{cell}: expected {}{at}, got {got}{}",
        gate.target,
        gate.expected,
        group.unwrap_or_default()
    );
    let failure = Failure::new(message).with_code(gate.code.clone().unwrap_or_default());
    (gate, Some(failure))
}

/// A number as messages show it: at most four decimals.
fn shown(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
