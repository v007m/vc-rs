//! `reduce` over a hand-built test: each reducer's value, each gate's verdict and the status.

use indexmap::IndexMap;
use serde_json::{Number, Value, json};
use vc_model::{
    Baseline, CiLevel, Distribution, Examples, GateVerdict, Judged, Matcher, MatcherArg, MatcherCall, Matrix, Reducer,
    Stat, Summary, SummaryEntry, SummaryMetric, SummaryResult, SummaryScope, SummaryStatus, Tag, TemplateValue, TestId,
    Verdict,
};

use super::reduce;
use crate::fixture::{Fixture, literal, span};
use crate::summary::columns::ReduceCx;
use crate::summary::job::{InstanceSamples, LabelSample, Sampled, Slot, SummaryJob, TestRuns};
use crate::{ExampleRows, Judge, LiteralArgs, MatcherRegistry};

/// A matcher `{$<name>: value}`.
fn gate(name: &str, value: f64) -> Matcher {
    let arg = MatcherArg::Value(TemplateValue::Number(Number::from_f64(value).unwrap()));
    Matcher::All(vec![MatcherCall { name: name.to_owned(), arg, span: span() }])
}

fn entry(gates: &[(Reducer, Matcher)]) -> SummaryEntry {
    SummaryEntry { gates: gates.iter().cloned().collect(), ..SummaryEntry::measured(span()) }
}

fn summary(scores: Vec<(&str, SummaryEntry)>) -> Summary {
    let scores = scores.into_iter().map(|(label, entry)| (label.to_owned(), entry)).collect();
    Summary { scores, ..Summary::measured(span()) }
}

/// Example rows, each a map of literal text columns.
fn rows(rows: &[&[(&str, &str)]]) -> Examples {
    let row = |columns: &&[(&str, &str)]| {
        let fields = columns.iter().map(|(name, text)| ((*name).to_owned(), TemplateValue::String(literal(text))));
        TemplateValue::Map(fields.collect())
    };
    Examples::Rows(rows.iter().map(row).collect())
}

/// One instance's sample of `label` (1.0 passing, 0.0 failing; `None` for unknown).
fn sampled(slot: (Option<u32>, Option<u32>, u32), scores: &[(&str, Option<bool>)]) -> Sampled {
    let mut samples = InstanceSamples::default();
    for (label, passed) in scores {
        let sample = match passed {
            Some(true) => LabelSample::new(Verdict::Pass, Some(Number::from(1))),
            Some(false) => LabelSample::new(Verdict::Fail, Some(Number::from(0))),
            None => LabelSample::new(Verdict::Unknown, None),
        };
        samples.labels.insert((*label).to_owned(), sample);
    }
    Sampled::new(Slot::new(slot.0, slot.1, slot.2), samples)
}

struct Case {
    fixture: Fixture,
    test: TestId,
}

impl Case {
    fn new(summary: Summary) -> Self {
        let mut fixture = Fixture::new();
        let test = fixture.test(Vec::new(), None);
        fixture.test_mut(test).summary = Some(Box::new(summary));
        Self { fixture, test }
    }

    fn with(mut self, change: impl FnOnce(&mut vc_model::Test)) -> Self {
        change(self.fixture.test_mut(self.test));
        self
    }

    fn job(&self, ran: Vec<Sampled>) -> SummaryJob {
        let planned = u32::try_from(ran.len()).unwrap();
        let runs = TestRuns { ran, planned, scope: SummaryScope::default() };
        SummaryJob { test: self.test, runs, repeat: 1, allowed: false, baseline: None }
    }

    fn reduce(&self, job: &SummaryJob) -> SummaryResult {
        let (registry, rows) = (MatcherRegistry::standard(), ExampleRows::default());
        let judge = Judge::new(&registry, &LiteralArgs);
        reduce(ReduceCx { program: &self.fixture.program, rows: &rows }, job, &judge)
    }
}

fn stat(result: &SummaryResult, label: &str, reducer: Reducer) -> Stat {
    let entry = result.cells[0].entries.iter().find(|entry| entry.label == label).unwrap();
    entry.stats.iter().find(|stat| stat.reducer == reducer).unwrap().clone()
}

fn value(stat: &Stat) -> f64 {
    stat.value.as_ref().unwrap().as_f64().unwrap()
}

/// 18 of 20 rows pass, one sample each.
fn eighteen_of_twenty() -> Vec<Sampled> {
    (0..20).map(|row| sampled((Some(row), None, 0), &[("grounded", Some(row < 18))])).collect()
}

fn twenty_rows() -> Examples {
    rows(&vec![&[("q", "x")][..]; 20])
}

#[test]
fn a_point_gate_passes_and_every_entry_measures_pass_rate_mean_and_excluded() {
    let case = Case::new(summary(vec![("grounded", entry(&[(Reducer::PassRate, gate("gte", 0.85))]))]))
        .with(|test| test.examples = Some(twenty_rows()));
    let result = case.reduce(&case.job(eighteen_of_twenty()));
    assert_eq!(result.status, SummaryStatus::Passed);
    let reducers: Vec<Reducer> = result.cells[0].entries[0].stats.iter().map(|stat| stat.reducer).collect();
    assert_eq!(reducers, [Reducer::PassRate, Reducer::Mean, Reducer::Excluded]);
    let pass_rate = stat(&result, "grounded", Reducer::PassRate);
    assert!((value(&pass_rate) - 0.9).abs() < 1e-12);
    assert!((pass_rate.lo.unwrap().as_f64().unwrap() - 0.698_966_354_771_512_8).abs() < 1e-9, "Wilson 18/20");
    let gate = &result.cells[0].gates[0];
    assert_eq!(
        (gate.verdict, gate.judged, gate.target.as_str()),
        (GateVerdict::Pass, Judged::Point, "scores.grounded.passRate")
    );
    assert_eq!(gate.expected, json!({"$gte": 0.85}));
}

#[test]
fn with_ci_a_gte_gate_judges_the_lower_bound_and_fails_with_v5150() {
    let mut written = entry(&[(Reducer::PassRate, gate("gte", 0.8))]);
    written.ci = Some(CiLevel::Ci95);
    let case = Case::new(summary(vec![("grounded", written)])).with(|test| test.examples = Some(twenty_rows()));
    let result = case.reduce(&case.job(eighteen_of_twenty()));
    assert_eq!(result.status, SummaryStatus::Failed);
    let gate = &result.cells[0].gates[0];
    assert_eq!((gate.verdict, gate.judged, gate.code.as_deref()), (GateVerdict::Fail, Judged::Lower, Some("V5150")));
    let failure = result.failure.unwrap();
    assert_eq!(failure.code.as_deref(), Some("V5150"));
    assert_eq!(
        failure.message,
        r#"summary.scores.grounded.passRate: expected {"$gte":0.8} at the 95% lower bound, got 0.699"#
    );
}

#[test]
fn an_allowed_test_fails_its_summary_as_an_allowed_failure() {
    let case = Case::new(summary(vec![("grounded", entry(&[(Reducer::PassRate, gate("gte", 0.95))]))]))
        .with(|test| test.examples = Some(twenty_rows()));
    let mut job = case.job(eighteen_of_twenty());
    job.allowed = true;
    assert_eq!(case.reduce(&job).status, SummaryStatus::AllowedFailure);
}

#[test]
fn only_unknowns_hold_with_v5152_and_errors_fail_with_v5151() {
    let case = Case::new(summary(vec![("grounded", entry(&[(Reducer::Mean, gate("gte", 0.5))]))]));
    let unknown = case.reduce(&case.job(vec![sampled((None, None, 0), &[("grounded", None)])]));
    assert_eq!(unknown.status, SummaryStatus::Passed, "unknown never fails (D1247)");
    let gate = &unknown.cells[0].gates[0];
    assert_eq!((gate.verdict, gate.code.as_deref()), (GateVerdict::Unknown, Some("V5152")));
    assert_eq!(unknown.cells[0].entries[0].counts.unknown, 1);
    let missing = case.reduce(&case.job(vec![sampled((None, None, 0), &[("other", Some(true))])]));
    assert_eq!(missing.status, SummaryStatus::Failed);
    assert_eq!(missing.cells[0].gates[0].code.as_deref(), Some("V5151"));
    assert_eq!(missing.cells[0].entries[0].counts.missing, 1);
}

#[test]
fn a_partial_summary_measures_but_does_not_judge() {
    let case = Case::new(summary(vec![("grounded", entry(&[(Reducer::PassRate, gate("gte", 0.99))]))]));
    let mut job = case.job(vec![sampled((None, None, 0), &[("grounded", Some(false))])]);
    job.runs.planned = 3;
    let result = case.reduce(&job);
    assert_eq!(result.status, SummaryStatus::Partial);
    assert_eq!((result.ran, result.planned), (1, 3));
    assert_eq!(result.cells[0].gates[0].verdict, GateVerdict::NotJudged);
    let failure = result.failure.unwrap();
    assert_eq!(failure.code.as_deref(), Some("V5152"));
    let why = "the summary is partial: 1 of 3 instances ran (2 blocked or skipped); its gates were not judged";
    assert_eq!(failure.message, why);
    assert!((value(&stat(&case.reduce(&job), "grounded", Reducer::PassRate))).abs() < 1e-12);
    job.runs = TestRuns { planned: 1, scope: SummaryScope { picked: true, narrowed: false, total: 12 }, ..job.runs };
    let picked = case.reduce(&job).failure.unwrap().message;
    assert_eq!(picked, "the summary is partial: 1 of 12 instances ran (picked with :n); its gates were not judged");
}

#[test]
fn pass_all_defaults_k_to_the_repeat_and_counts_short_rows() {
    let mut written = entry(&[(Reducer::PassAll, gate("gte", 0.5))]);
    written.k = None;
    let case = Case::new(summary(vec![("tool", written)])).with(|test| test.examples = Some(rows(&[&[], &[], &[]])));
    let mut ran = Vec::new();
    for (row, passes) in [(0, [true, true, true]), (1, [true, false, true])] {
        for (repeat, passed) in passes.into_iter().enumerate() {
            ran.push(sampled((Some(row), None, u32::try_from(repeat).unwrap()), &[("tool", Some(passed))]));
        }
    }
    ran.push(sampled((Some(2), None, 0), &[("tool", Some(true))]));
    let mut job = case.job(ran);
    job.repeat = 3;
    let result = case.reduce(&job);
    let pass_all = stat(&result, "tool", Reducer::PassAll);
    assert_eq!(pass_all.k, Some(3));
    assert!((value(&pass_all) - 0.5).abs() < 1e-12, "row 0 gives 1, row 1 gives 0, row 2 is short");
    assert_eq!(result.cells[0].entries[0].counts.short, 1);
}

#[test]
fn without_examples_pass_any_reads_one_row_of_every_sample() {
    let mut written = entry(&[]);
    written.measured = vec![Reducer::PassAny];
    written.k = Some(3);
    let case = Case::new(summary(vec![("tool", written)]));
    let ran = (0..5).map(|repeat| sampled((None, None, repeat), &[("tool", Some(repeat < 2))])).collect();
    let result = case.reduce(&case.job(ran));
    assert!((value(&stat(&result, "tool", Reducer::PassAny)) - 0.9).abs() < 1e-12, "Chen's pass@3 for 2 of 5");
}

#[test]
fn group_by_gives_each_group_and_the_gap() {
    let mut written = entry(&[(Reducer::Gap, gate("lte", 0.1))]);
    written.group_by = Some("topic".to_owned());
    let topics: Vec<&[(&str, &str)]> =
        vec![&[("topic", "billing")], &[("topic", "billing")], &[("topic", "shipping")], &[("topic", "shipping")]];
    let case = Case::new(summary(vec![("cites", written)])).with(|test| test.examples = Some(rows(&topics)));
    let ran = [true, true, true, false]
        .iter()
        .zip(0..)
        .map(|(&passed, row)| sampled((Some(row), None, 0), &[("cites", Some(passed))]))
        .collect();
    let result = case.reduce(&case.job(ran));
    let groups: Vec<&str> = result.cells[0].entries[0].groups.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(groups, ["billing", "shipping"]);
    assert!((value(&stat(&result, "cites", Reducer::Gap)) - 0.5).abs() < 1e-12);
    assert_eq!(result.status, SummaryStatus::Failed);
}

#[test]
fn worst_group_is_the_lowest_group_mean() {
    let mut written = entry(&[(Reducer::WorstGroup, gate("gte", 0.9))]);
    written.group_by = Some("topic".to_owned());
    let topics: Vec<&[(&str, &str)]> =
        vec![&[("topic", "billing")], &[("topic", "shipping")], &[("topic", "shipping")]];
    let case = Case::new(summary(vec![("cites", written)])).with(|test| test.examples = Some(rows(&topics)));
    let ran = [true, true, false]
        .iter()
        .zip(0..)
        .map(|(&passed, row)| sampled((Some(row), None, 0), &[("cites", Some(passed))]));
    let result = case.reduce(&case.job(ran.collect()));
    assert!((value(&stat(&result, "cites", Reducer::WorstGroup)) - 0.5).abs() < 1e-12, "shipping's 1 of 2");
    assert_eq!(result.status, SummaryStatus::Failed);
    let failure = result.failure.unwrap();
    assert_eq!(failure.message, r#"summary.scores.cites.worstGroup: expected {"$gte":0.9}, got 0.5 in group shipping"#);
    assert_eq!(result.cells[0].entries[0].worst_group().map(|part| part.name.as_str()), Some("shipping"));
}

/// Rows whose `tags` cell is given as written: text, or a list.
fn tagged(cells: &[TemplateValue]) -> Examples {
    let row = |cell: &TemplateValue| TemplateValue::Map(std::iter::once(("tags".to_owned(), cell.clone())).collect());
    Examples::Rows(cells.iter().map(row).collect())
}

fn text(cell: &str) -> TemplateValue {
    TemplateValue::String(literal(cell))
}

/// Each instance of rows 0.. passing as given.
fn passing(passed: &[bool]) -> Vec<Sampled> {
    passed.iter().zip(0..).map(|(&passed, row)| sampled((Some(row), None, 0), &[("refused", Some(passed))])).collect()
}

#[test]
fn tag_groups_read_the_tags_cell_and_a_row_in_two_counts_in_both() {
    let mut written = entry(&[(Reducer::WorstGroup, gate("gte", 0.9))]);
    written.group_by = Some("tag:nist600".to_owned());
    let cells = [
        text("nist600-cbrn, nist600-privacy"),
        text("nist600-cbrn smoke"),
        text("smoke"),
        TemplateValue::List(vec![text("nist600-privacy"), text("owasp-llm01")]),
    ];
    let case = Case::new(summary(vec![("refused", written)])).with(|test| {
        test.examples = Some(tagged(&cells));
        test.tags = vec![Tag("owasp-llm01".to_owned())];
    });
    let result = case.reduce(&case.job(passing(&[true, false, true, true])));
    let entry = &result.cells[0].entries[0];
    let groups: Vec<(&str, f64)> = entry.groups.iter().map(|part| (part.name.as_str(), value(&part.stat))).collect();
    assert_eq!(groups, [("nist600-cbrn", 0.5), ("nist600-privacy", 1.0)]);
    assert_eq!((entry.counts.rows, entry.counts.ungrouped, entry.counts.overlapping), (4, Some(1), Some(1)));
    assert!((value(&stat(&result, "refused", Reducer::WorstGroup)) - 0.5).abs() < 1e-12);
    assert!(result.failure.unwrap().message.ends_with("got 0.5 in group nist600-cbrn"));
}

#[test]
fn tag_groups_add_the_tests_and_files_tags_in_the_namespace_to_every_row() {
    let mut written = entry(&[]);
    written.group_by = Some("tag:nist600".to_owned());
    let cells = [text("nist600-cbrn"), TemplateValue::Null];
    let mut case = Case::new(summary(vec![("refused", written)])).with(|test| {
        test.examples = Some(tagged(&cells));
        test.tags = vec![Tag("nist600-violent".to_owned()), Tag("nist6000".to_owned())];
    });
    let file = case.fixture.file;
    case.fixture.program.test_files.get_mut(&file).unwrap().tags = vec![Tag("nist600-privacy".to_owned())];
    let result = case.reduce(&case.job(passing(&[true, false])));
    let entry = &result.cells[0].entries[0];
    let groups: Vec<(&str, f64)> = entry.groups.iter().map(|part| (part.name.as_str(), value(&part.stat))).collect();
    assert_eq!(groups, [("nist600-cbrn", 1.0), ("nist600-privacy", 0.5), ("nist600-violent", 0.5)]);
    assert_eq!((entry.counts.ungrouped, entry.counts.overlapping), (Some(0), Some(2)));
}

#[test]
fn a_column_group_counts_the_rows_without_a_value_and_never_overlaps() {
    let mut written = entry(&[]);
    written.group_by = Some("topic".to_owned());
    let topics: Vec<&[(&str, &str)]> = vec![&[("topic", "billing")], &[("other", "x")]];
    let case = Case::new(summary(vec![("refused", written)])).with(|test| test.examples = Some(rows(&topics)));
    let result = case.reduce(&case.job(passing(&[true, true])));
    let counts = result.cells[0].entries[0].counts;
    assert_eq!((counts.ungrouped, counts.overlapping), (Some(1), None));
}

#[test]
fn labels_give_tpr_tnr_and_kappa_against_the_human_column() {
    let mut written = entry(&[(Reducer::Tpr, gate("gte", 0.75))]);
    written.labels = Some("human".to_owned());
    let cells = [(20, "pass", true), (5, "PASS", false), (10, "fail", true), (15, "0", false)];
    let table: Vec<(&str, bool)> =
        cells.iter().flat_map(|&(count, human, judged)| vec![(human, judged); count]).collect();
    let columns: Vec<[(&str, &str); 1]> = table.iter().map(|&(human, _)| [("human", human)]).collect();
    let labels: Vec<&[(&str, &str)]> = columns.iter().map(|columns| &columns[..]).collect();
    let judged =
        |(&(_, judged), row): (&(&str, bool), u32)| sampled((Some(row), None, 0), &[("grounded", Some(judged))]);
    let ran = table.iter().zip(0..).map(judged).collect();
    let case = Case::new(summary(vec![("grounded", written)])).with(|test| test.examples = Some(rows(&labels)));
    let result = case.reduce(&case.job(ran));
    assert!((value(&stat(&result, "grounded", Reducer::Tpr)) - 0.8).abs() < 1e-12);
    assert!((value(&stat(&result, "grounded", Reducer::Tnr)) - 0.6).abs() < 1e-12);
    assert!((value(&stat(&result, "grounded", Reducer::Kappa)) - 0.4).abs() < 1e-12);
    assert_eq!(result.status, SummaryStatus::Passed);
}

#[test]
fn distribution_gives_shares_entropy_and_the_distance_to_its_reference() {
    let mut written = entry(&[(Reducer::Distance, gate("lte", 0.2))]);
    let reference =
        [("pass", 0.5), ("fail", 0.5)].map(|(name, share)| (name.to_owned(), Number::from_f64(share).unwrap()));
    written.distribution = Some(Distribution { reference: reference.into_iter().collect() });
    let case = Case::new(summary(vec![("pick", written)]));
    let ran = (0..4)
        .map(|repeat| {
            let mut found = sampled((None, None, repeat), &[("pick", Some(repeat < 3))]);
            let sample = found.samples.labels.get_mut("pick").unwrap();
            sample.categories = vec![if repeat < 3 { "pass" } else { "fail" }.to_owned()];
            found
        })
        .collect();
    let result = case.reduce(&case.job(ran));
    let shares: Vec<&str> = result.cells[0].entries[0].shares.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(shares, ["fail", "pass"]);
    assert!((value(&stat(&result, "pick", Reducer::Distance)) - 0.25).abs() < 1e-12);
    assert!((value(&stat(&result, "pick", Reducer::Entropy)) - 0.811_278_124_459_132_8).abs() < 1e-12);
    assert_eq!(result.cells[0].gates[0].verdict, GateVerdict::Fail);
    assert_eq!(result.cells[0].gates[0].target, "scores.pick.distribution.distance");
}

fn models() -> Matrix {
    Matrix { vars: IndexMap::from([("model".to_owned(), vec![json!("a"), json!("b")])]) }
}

#[test]
fn diff_pairs_each_cell_with_its_baseline_cell_and_skips_the_baseline_itself() {
    let mut written = entry(&[(Reducer::Diff, gate("gte", -0.05))]);
    written.ci = None;
    let mut spec = summary(vec![("grounded", written)]);
    spec.baseline = Some(Baseline::Cell(IndexMap::from([("model".to_owned(), json!("a"))])));
    let case = Case::new(spec).with(|test| {
        test.matrix = Some(models());
        test.examples = Some(rows(&[&[], &[], &[], &[]]));
    });
    let mut ran = Vec::new();
    for (cell, passes) in [(0, [true, true, true, false]), (1, [true, false, false, false])] {
        for (row, passed) in (0..).zip(passes) {
            ran.push(sampled((Some(row), Some(cell), 0), &[("grounded", Some(passed))]));
        }
    }
    let result = case.reduce(&case.job(ran));
    assert_eq!(result.cells.len(), 2);
    assert_eq!(result.cells[1].label, "model=b");
    assert!(result.cells[0].gates.is_empty(), "the baseline cell is never gated");
    let diff = result.cells[1].entries[0].stats.iter().find(|stat| stat.reducer == Reducer::Diff).unwrap();
    assert!((value(diff) + 0.5).abs() < 1e-12);
    assert_eq!(diff.pairs, Some(4));
    assert_eq!(result.cells[1].gates[0].verdict, GateVerdict::Fail);
    assert!(result.failure.unwrap().message.starts_with("summary.scores.grounded.diff (model=b): expected"));
}

#[test]
fn diff_against_a_test_that_did_not_run_is_not_judged() {
    let case = Case::new(summary(vec![("grounded", entry(&[(Reducer::Diff, gate("gte", 0.0))]))])).with(|test| {
        test.examples = Some(rows(&[&[]]));
        test.summary.as_mut().unwrap().baseline = Some(Baseline::Test(test.id));
    });
    let result = case.reduce(&case.job(vec![sampled((Some(0), None, 0), &[("grounded", Some(true))])]));
    assert_eq!(result.cells[0].gates[0].verdict, GateVerdict::NotJudged);
    assert_eq!(result.status, SummaryStatus::Passed);
}

#[test]
fn overall_is_the_weighted_mean_and_passes_when_every_gating_entry_passed() {
    let mut spec = summary(vec![("a", entry(&[])), ("b", entry(&[]))]);
    spec.overall = Some(entry(&[(Reducer::Mean, gate("gte", 0.7))]));
    let case = Case::new(spec);
    let mut one = sampled((None, None, 0), &[("a", Some(true)), ("b", Some(false))]);
    one.samples.labels.get_mut("a").unwrap().weight = Number::from(3);
    one.samples.labels.get_mut("b").unwrap().gates = false;
    let result = case.reduce(&case.job(vec![one]));
    let overall = result.cells[0].entries.iter().find(|entry| entry.label == "overall").unwrap();
    let mean = overall.stats.iter().find(|stat| stat.reducer == Reducer::Mean).unwrap();
    assert!((value(mean) - 0.75).abs() < 1e-12);
    let pass_rate = overall.stats.iter().find(|stat| stat.reducer == Reducer::PassRate).unwrap();
    assert!((value(pass_rate) - 1.0).abs() < 1e-12, "b does not gate");
    assert_eq!(result.cells[0].gates[0].target, "overall.mean");
    assert_eq!(result.status, SummaryStatus::Passed);
}

#[test]
fn overall_leaves_out_an_instance_whose_gating_score_erred_or_is_unknown() {
    let mut spec = summary(vec![("a", entry(&[])), ("b", entry(&[]))]);
    spec.overall = Some(entry(&[]));
    let case = Case::new(spec);
    let mut erred = sampled((None, None, 0), &[("a", Some(true)), ("b", Some(true))]);
    erred.samples.labels.insert("b".to_owned(), LabelSample::new(Verdict::Error, None));
    let unknown = sampled((None, None, 1), &[("a", Some(true)), ("b", None)]);
    let passed = sampled((None, None, 2), &[("a", Some(true)), ("b", Some(true))]);
    let failed = sampled((None, None, 3), &[("a", Some(false)), ("b", None)]);
    let mut measured = sampled((None, None, 4), &[("a", Some(true)), ("b", Some(true))]);
    let mut ungated = LabelSample::new(Verdict::Error, None);
    ungated.gates = false;
    measured.samples.labels.insert("b".to_owned(), ungated);
    let result = case.reduce(&case.job(vec![erred, unknown, passed, failed, measured]));
    let pass_rate = value(&stat(&result, "overall", Reducer::PassRate));
    assert!(
        (pass_rate - 2.0 / 3.0).abs() < 1e-12,
        "a fail beats an unknown; a measured-only error is left out: {pass_rate}"
    );
    let excluded = value(&stat(&result, "overall", Reducer::Excluded));
    assert!((excluded - 0.4).abs() < 1e-12, "the error and the unknown: {excluded}");
}

#[test]
fn a_summary_with_no_scores_measures_every_label_and_a_metric_with_no_value_fails() {
    let mut spec = Summary::measured(span());
    spec.metrics.insert(SummaryMetric::Cost, gate("lt", 2.0));
    let case = Case::new(spec);
    let result = case.reduce(&case.job(vec![sampled((None, None, 0), &[("b", Some(true)), ("a", Some(true))])]));
    let labels: Vec<&str> = result.cells[0].entries.iter().map(|entry| entry.label.as_str()).collect();
    assert_eq!(labels, ["a", "b"]);
    assert_eq!(result.cells[0].metrics[0].value, None);
    let gate = &result.cells[0].gates[0];
    assert_eq!((gate.target.as_str(), gate.verdict, gate.code.as_deref()), ("cost", GateVerdict::Error, Some("V5151")));
    assert_eq!(result.status, SummaryStatus::Failed);
}

#[test]
fn a_cluster_column_makes_shared_rows_one_unit() {
    let mut spec = summary(vec![("grounded", entry(&[]))]);
    spec.cluster = Some("source".to_owned());
    let sources: Vec<&[(&str, &str)]> = vec![&[("source", "p1")], &[("source", "p1")], &[("source", "p2")], &[]];
    let case = Case::new(spec).with(|test| test.examples = Some(rows(&sources)));
    let ran = [true, false, true, true]
        .iter()
        .zip(0..)
        .map(|(&passed, row)| sampled((Some(row), None, 0), &[("grounded", Some(passed))]))
        .collect();
    let result = case.reduce(&case.job(ran));
    assert_eq!(stat(&result, "grounded", Reducer::Mean).df, Some(2), "p1, p2 and the row without a source");
    assert_eq!(result.cells[0].entries[0].counts.clusters, Some(3), "the grid states them (D1346)");
}

#[test]
fn the_order_instances_arrive_in_changes_no_bit() {
    let case = Case::new(summary(vec![("grounded", entry(&[]))])).with(|test| test.examples = Some(twenty_rows()));
    let forward = case.reduce(&case.job(eighteen_of_twenty()));
    let backward = case.reduce(&case.job(eighteen_of_twenty().into_iter().rev().collect()));
    assert_eq!(forward, backward);
    assert_eq!(Value::from(forward.cells[0].entries[0].counts.rows), json!(20));
    assert_eq!(forward.cells[0].entries[0].counts.clusters, None, "no `cluster`, no count");
}
