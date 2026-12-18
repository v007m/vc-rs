//! A test's `summary` and `matrix` as model types (D1300, D1314). A test with a `matrix` and no
//! `summary` gets a measured-only summary (D1317). Values link has not checked are left out:
//! a template, a value of the wrong kind or an unknown word is reported there.

use indexmap::IndexMap;
use serde_json::{Number, Value};
use vc_model::{
    Baseline, CiLevel, Distribution, Matcher, Matrix, Reducer, Summary, SummaryEntry, SummaryMetric, TestId,
};
use vc_parser::{Entry, Node};

use super::{Build, Built, read};
use crate::link::project::{self, Source};
use crate::parts::Piece;

/// The reducers written as a whole number k: measured with that k.
const PASS_K: [Reducer; 2] = [Reducer::PassAny, Reducer::PassAll];

/// `test`'s `matrix`, each var's values as JSON.
pub fn matrix(test: &Node) -> Option<Matrix> {
    let vars = test.get("matrix")?.entries().iter().map(|entry| (entry.key.clone(), values(&entry.value)));
    Some(Matrix { vars: vars.collect() })
}

fn values(node: &Node) -> Vec<Value> {
    let Value::Array(items) = crate::to_json(node) else { return Vec::new() };
    items
}

impl<'a> Build<'_, 'a> {
    /// `test`'s `summary`, or the measured-only one its `matrix` implies.
    pub fn summary(&mut self, source: &Source<'a>, test: &Node) -> Built<Option<Box<Summary>>> {
        let Some(node) = test.get("summary") else {
            return Ok(test.get("matrix").map(|matrix| Box::new(Summary::measured(matrix.span))));
        };
        let baseline = match node.get("baseline") {
            Some(baseline) => self.baseline(source, baseline)?,
            None => None,
        };
        let entries = node.get("scores").map(Node::entries).unwrap_or_default();
        let metric = |entry: &Entry| Some((SummaryMetric::from_key(&entry.key)?, matcher(source, &entry.value)?));
        Ok(Some(Box::new(Summary {
            scores: entries.iter().map(|entry| (entry.key.clone(), self::entry(source, &entry.value))).collect(),
            overall: node.get("overall").map(|overall| self::entry(source, overall)),
            metrics: node.entries().iter().filter_map(metric).collect(),
            cluster: read::owned(node, "cluster"),
            baseline,
            span: node.span,
        })))
    }

    /// `baseline`: a partial cell, or another test by its full ID.
    fn baseline(&mut self, source: &Source<'a>, node: &Node) -> Built<Option<Baseline>> {
        if let Some(cell) = node.get("cell") {
            let values = cell.entries().iter().map(|entry| (entry.key.clone(), crate::to_json(&entry.value)));
            return Ok(Some(Baseline::Cell(values.collect())));
        }
        let Some(test) = project::text(node, "test") else { return Ok(None) };
        Ok(Some(Baseline::Test(TestId::new(self.sym(&source.resolve(test))?))))
    }
}

/// One entry under `summary.scores`, or `summary.overall`.
fn entry(source: &Source<'_>, node: &Node) -> SummaryEntry {
    let mut entry = SummaryEntry::measured(node.span);
    let gate = |entry: &Entry| Some((Reducer::from_key(&entry.key)?, matcher(source, &entry.value)?));
    entry.gates = node.entries().iter().filter_map(gate).collect();
    let distribution = node.get("distribution");
    if let Some(distance) = distribution.and_then(|node| matcher(source, node.get("distance")?)) {
        entry.gates.insert(Reducer::Distance, distance);
    }
    entry.measured = PASS_K.into_iter().filter(|reducer| read::number(node, reducer.key()).is_some()).collect();
    let written_k = PASS_K.iter().find_map(|reducer| read::number(node, reducer.key()));
    entry.k = read::number(node, "k").or(written_k);
    entry.ci = read::number(node, "ci").and_then(CiLevel::from_percent);
    entry.group_by = read::owned(node, "groupBy");
    entry.group_baseline = node.get("groupBaseline").map(crate::to_json);
    entry.distribution = distribution.map(|node| Distribution { reference: reference(node) });
    entry.labels = read::owned(node, "labels");
    entry
}

/// `distribution.reference`: each category's share, as written.
fn reference(node: &Node) -> IndexMap<String, Number> {
    let entries = node.get("reference").map(Node::entries).unwrap_or_default();
    let share = |entry: &Entry| match crate::to_json(&entry.value) {
        Value::Number(number) => Some((entry.key.clone(), number)),
        _ => None,
    };
    entries.iter().filter_map(share).collect()
}

/// The ordering matcher the compiler lowered at `node`.
fn matcher(source: &Source<'_>, node: &Node) -> Option<Matcher> {
    match source.piece(node)? {
        Piece::Matcher(matcher) => Some(matcher.clone()),
        _ => None,
    }
}
