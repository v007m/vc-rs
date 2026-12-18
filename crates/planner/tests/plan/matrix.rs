use vc_model::{Plan, PlannedSummary, Program, SummaryScope};
use vc_planner::{PlanError, PlanOptions};

use crate::common;

const MATRIX: &str = "name: Matrix
tests:
  - id: comparesModels
    call: users#list
    repeat: 2
    matrix:
      model: [o3, gpt-6]
    examples:
      - {page: 1}
      - {page: 2}
  - id: crossesTwoVars
    call: users#list
    matrix:
      model: [o3, gpt-6]
      temperature: [0, 0.5]
  - id: gatesAgainstBaseline
    call: users#list
    vars: {model: o3}
    examples:
      - {page: 1}
    summary:
      baseline: {test: comparesPlain}
  - id: comparesPlain
    call: users#list
    vars: {model: o3}
    examples:
      - {page: 1}
";

fn program() -> Program {
    common::project_with(&[("services/users/matrix.test.yaml", MATRIX)])
}

fn plan_of(program: &Program, ids: &[&str], cells: &[(&str, &str)]) -> Result<Plan, PlanError> {
    let mut options: PlanOptions = common::today();
    options.cells = cells.iter().map(|(var, value)| ((*var).to_owned(), (*value).to_owned())).collect();
    vc_planner::plan(program, &common::ids(ids), &options)
}

/// An instance's example row, cell and repeat index.
type Slot = (Option<u32>, Option<u32>, u32);

/// Each instance of `full_id` as a [`Slot`].
fn slots(program: &Program, plan: &Plan, full_id: &str) -> Vec<Slot> {
    let test = common::test_id(program, full_id);
    let instances = plan.files.iter().flat_map(|file| &file.instances).filter(|instance| instance.test == test);
    instances.map(|instance| (instance.example_row, instance.cell, instance.repeat_index)).collect()
}

fn summary(program: &Program, plan: &Plan, full_id: &str) -> Option<PlannedSummary> {
    plan.summaries.get(&common::test_id(program, full_id)).copied()
}

#[test]
fn instances_go_rows_then_cells_then_repeats() {
    let program = program();
    let plan = plan_of(&program, &["users.matrix#comparesModels"], &[]).unwrap();
    let rows = [(0, 0, 0), (0, 0, 1), (0, 1, 0), (0, 1, 1), (1, 0, 0), (1, 0, 1), (1, 1, 0), (1, 1, 1)];
    let expected: Vec<_> = rows.iter().map(|(row, cell, repeat)| (Some(*row), Some(*cell), *repeat)).collect();
    assert_eq!(slots(&program, &plan, "users.matrix#comparesModels"), expected);
    let test = common::test_id(&program, "users.matrix#comparesModels");
    assert_eq!(plan.cell_names.get(&(test, 1)).map(String::as_str), Some("model=gpt-6"));
    let complete = PlannedSummary { baseline: None, scope: SummaryScope { total: 8, ..SummaryScope::default() } };
    assert_eq!(summary(&program, &plan, "users.matrix#comparesModels"), Some(complete), "a matrix implies one (D1317)");
}

#[test]
fn the_first_var_is_outermost_and_a_test_without_a_matrix_has_no_cell() {
    let program = program();
    let plan = plan_of(&program, &["users.matrix#crossesTwoVars", "users.crud#listsUsers"], &[]).unwrap();
    let test = common::test_id(&program, "users.matrix#crossesTwoVars");
    let names: Vec<&str> = (0..4).filter_map(|cell| plan.cell_names.get(&(test, cell))).map(String::as_str).collect();
    let crossed = ["model=o3 · temperature=0", "model=o3 · temperature=0.5", "model=gpt-6 · temperature=0"];
    assert_eq!(names[..3], crossed);
    assert_eq!(slots(&program, &plan, "users.crud#listsUsers"), [(None, None, 0), (None, None, 1)]);
    assert_eq!(summary(&program, &plan, "users.crud#listsUsers"), None);
}

#[test]
fn n_counts_rows_then_cells_then_repeats_and_makes_the_summary_partial() {
    let program = program();
    let plan = plan_of(&program, &["users.matrix#comparesModels:7"], &[]).unwrap();
    assert_eq!(slots(&program, &plan, "users.matrix#comparesModels"), [(Some(1), Some(1), 0)]);
    let partial = summary(&program, &plan, "users.matrix#comparesModels").unwrap();
    assert_eq!(partial.scope, SummaryScope { picked: true, narrowed: false, total: 8 }, "out of all 8 (D1347)");
}

#[test]
fn a_var_on_a_matrix_var_narrows_the_cells_and_makes_the_summary_partial() {
    let program = program();
    let plan = plan_of(&program, &["users.matrix#crossesTwoVars"], &[("temperature", "0.5")]).unwrap();
    let cells: Vec<Option<u32>> =
        slots(&program, &plan, "users.matrix#crossesTwoVars").iter().map(|slot| slot.1).collect();
    assert_eq!(cells, [Some(1), Some(3)]);
    let scope = summary(&program, &plan, "users.matrix#crossesTwoVars").unwrap().scope;
    assert_eq!(scope, SummaryScope { picked: false, narrowed: true, total: 4 }, "out of all 4 cells (D1347)");
    let other = plan_of(&program, &["users.crud#listsUsers"], &[("model", "claude")]).unwrap();
    assert_eq!(slots(&program, &other, "users.crud#listsUsers").len(), 2, "a test without the var is not narrowed");
}

#[test]
fn a_var_no_cell_has_is_refused_naming_the_cells() {
    let program = program();
    let error = plan_of(&program, &["users.matrix#comparesModels"], &[("model", "claude")]).unwrap_err();
    assert_eq!(error.to_string(), "no cell of `users.matrix#comparesModels` has model=claude");
    assert_eq!(error.help().as_deref(), Some("the cells are model=o3, model=gpt-6"));
}

#[test]
fn a_summary_names_its_baseline_test_when_that_is_planned_too() {
    let program = program();
    let both = ["users.matrix#gatesAgainstBaseline", "users.matrix#comparesPlain"];
    let plan = plan_of(&program, &both, &[]).unwrap();
    let baseline = common::test_id(&program, "users.matrix#comparesPlain");
    let planned = summary(&program, &plan, "users.matrix#gatesAgainstBaseline").unwrap();
    assert_eq!((planned.baseline, planned.scope.picks_some()), (Some(baseline), false));
    let alone = plan_of(&program, &both[..1], &[]).unwrap();
    assert_eq!(summary(&program, &alone, "users.matrix#gatesAgainstBaseline").unwrap().baseline, None);
}

#[test]
fn a_baseline_test_picked_by_n_is_partial_so_the_summary_pairs_with_none() {
    let program = program();
    let picked = ["users.matrix#gatesAgainstBaseline", "users.matrix#comparesPlain:1"];
    let plan = plan_of(&program, &picked, &[]).unwrap();
    assert_eq!(slots(&program, &plan, "users.matrix#comparesPlain").len(), 1, "the pick still runs");
    let planned = summary(&program, &plan, "users.matrix#gatesAgainstBaseline").unwrap();
    assert_eq!((planned.baseline, planned.scope.picks_some()), (None, false), "its diff is not judged (D1320)");
}

#[test]
fn the_plan_shows_each_instance_s_cell() {
    let program = program();
    let plan = plan_of(&program, &["users.matrix#comparesModels"], &[]).unwrap();
    let tree = vc_planner::tree(&program, &plan);
    assert!(tree.contains("users.matrix#comparesModels [model=gpt-6, row 2, repeat 1]"), "{tree}");
    let json = vc_planner::json(&program, &plan);
    let cells: Vec<&serde_json::Value> =
        json["files"][0]["instances"].as_array().unwrap().iter().map(|one| &one["cell"]).collect();
    assert_eq!(cells[..3], [&serde_json::json!(0), &serde_json::json!(0), &serde_json::json!(1)]);
}
