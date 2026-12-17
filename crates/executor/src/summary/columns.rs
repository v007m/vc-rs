//! The example columns a summary reads (D1306, D1308, D1312): a row's `cluster`, `groupBy` and
//! `labels` values, as text, from the rows written in the test, a dataset's, or the rows an
//! `examples: ${…}` template gave before the run.

use std::collections::BTreeMap;

use vc_model::{Examples, Program, TemplateValue, Test, scalar_text};

use crate::{Arguments, ExampleRows, LiteralArgs};

/// What a reduction reads besides the job: the program, and the rows templates gave.
#[derive(Clone, Copy)]
pub struct ReduceCx<'a> {
    /// The compiled program.
    pub program: &'a Program,
    /// The rows each `examples: ${…}` template gave before the run.
    pub rows: &'a ExampleRows,
}

/// A test's example columns.
#[derive(Clone, Copy)]
pub struct Columns<'a> {
    cx: ReduceCx<'a>,
    test: &'a Test,
}

impl<'a> Columns<'a> {
    pub const fn new(cx: ReduceCx<'a>, test: &'a Test) -> Self {
        Self { cx, test }
    }

    /// Whether the test has example rows.
    pub const fn examples(&self) -> bool {
        self.test.examples.is_some()
    }

    /// How many example rows the test has.
    fn count(&self) -> u32 {
        let count = match &self.test.examples {
            Some(Examples::Rows(rows) | Examples::Data(rows)) => rows.len(),
            Some(Examples::Template(_)) => self.cx.rows.get(&self.test.id).map_or(0, Vec::len),
            Some(Examples::File(_)) | None => 0,
        };
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// Row `row`'s value of `column` as text; `None` when absent, null or not literal.
    pub fn text(&self, row: u32, column: &str) -> Option<String> {
        let at = usize::try_from(row).ok()?;
        let value = match self.test.examples.as_ref()? {
            Examples::Rows(rows) | Examples::Data(rows) => {
                let TemplateValue::Map(fields) = rows.get(at)? else { return None };
                LiteralArgs.render(fields.get(column)?).ok()?
            }
            Examples::Template(_) => self.cx.rows.get(&self.test.id)?.get(at)?.get(column)?.clone(),
            Examples::File(_) => return None,
        };
        (!value.is_null()).then(|| scalar_text(&value))
    }

    /// Each row's cluster under `column` (D1306): rows with equal text share one; a row without a
    /// value is a cluster of its own. Numbered in row order.
    pub fn clusters(&self, column: &str) -> BTreeMap<u32, u32> {
        let mut named: BTreeMap<String, u32> = BTreeMap::new();
        let mut next = 0;
        let mut clusters = BTreeMap::new();
        for row in 0..self.count() {
            let cluster = match self.text(row, column) {
                Some(text) => *named.entry(text).or_insert_with(|| fresh(&mut next)),
                None => fresh(&mut next),
            };
            clusters.insert(row, cluster);
        }
        clusters
    }
}

/// The next number from `next`.
const fn fresh(next: &mut u32) -> u32 {
    let number = *next;
    *next = next.saturating_add(1);
    number
}

/// A column value read as a human label (D1312): `pass`, `true` or `1` is a pass; `fail`, `false`
/// or `0` a fail, in any case.
pub fn human(text: &str) -> Option<bool> {
    const WORDS: [(&str, bool); 6] =
        [("pass", true), ("true", true), ("1", true), ("fail", false), ("false", false), ("0", false)];
    WORDS.iter().find(|(word, _)| word.eq_ignore_ascii_case(text)).map(|&(_, pass)| pass)
}
