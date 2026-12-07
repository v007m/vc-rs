//! `vc plan --explain`: for each planned test, the merged expectations of each request its body
//! makes, with where each check came from (D123).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use vc_model::{Check, Expect, Origin, Path, Plan, Program, Segment, TemplateValue};

use super::matcher::{self, Show};
use crate::visit;

/// Each planned test once, in plan order, with its checks.
#[must_use]
pub fn explain(program: &Program, plan: &Plan) -> String {
    let mut out = String::new();
    let mut seen = BTreeSet::new();
    let tests = plan.files.iter().flat_map(|file| &file.instances).map(|instance| instance.test);
    for test in tests.filter(|test| seen.insert(*test)).filter_map(|test| program.tests.get(&test)) {
        let _ = writeln!(out, "{}", super::name(program, test.id.sym()));
        for action in visit::body_actions(&test.body) {
            let _ = writeln!(out, "  {}", super::action_label(program, action));
            let checks = usize::try_from(action.index()).ok().and_then(|at| program.actions.get(at));
            for line in checks.iter().flat_map(|action| check_lines(program, &action.expect)) {
                let _ = writeln!(out, "    {line}");
            }
        }
    }
    out
}

/// Each check of `expect` on a line, with where it came from: `expect.status: 201  (api users#create)`.
#[must_use]
pub fn check_lines(program: &Program, expect: &Expect) -> Vec<String> {
    lines(program, expect, None)
}

/// [`check_lines`] with the value each matcher expects, shown by `show`:
/// `expect.body.equals: {id: 1}  (api users#get)`, `expect.timing.total: lt 500ms  (test …)`.
#[must_use]
pub fn shown_check_lines(program: &Program, expect: &Expect, show: &dyn Fn(&TemplateValue) -> String) -> Vec<String> {
    lines(program, expect, Some(show))
}

fn lines(program: &Program, expect: &Expect, show: Show<'_>) -> Vec<String> {
    let line = |check: &Check| format!("{}  ({})", check_text(check, show), origin(program, check.origin));
    expect.checks.iter().map(line).collect()
}

/// `expect.header.content-type: contains` or `expect.status: 200, 2xx`: the check as the run
/// labels it (D977).
fn check_text(check: &Check, show: Show<'_>) -> String {
    format!("expect.{}: {}", vc_model::check_label_of(check.kind, check.target.as_ref()), matcher::text(check, show))
}

/// A path as written: `items[*].id`.
pub(super) fn path(path: &Path) -> String {
    let mut text = String::new();
    for segment in &path.segments {
        match segment {
            Segment::Key(key) if text.is_empty() => text.push_str(key),
            Segment::Key(key) => {
                text.push('.');
                text.push_str(key);
            }
            Segment::Index(index) => {
                let _ = write!(text, "[{index}]");
            }
            Segment::All => text.push_str("[*]"),
        }
    }
    text
}

fn origin(program: &Program, origin: Origin) -> String {
    match origin {
        Origin::Api(api) => format!("api {}", super::name(program, api.sym())),
        Origin::Test(test) => format!("test {}", super::name(program, test.sym())),
        Origin::Action(action) => format!("step {}", super::action_label(program, action)),
    }
}
