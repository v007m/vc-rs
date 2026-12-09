"""`*.test.yaml` files as pytest items: one item per instance, one vc run per file (D338)."""

from __future__ import annotations

import pytest

from .conftest import Write, line_in, logged

CRUD = """tests:
  - id: getsUser
    call: users#get
  - id: rejectsFails
    call: users#get
  - id: waitsBlocked
    call: users#get
  - id: notYetSkips
    call: users#get
  - id: retriesFlaky
    call: users#get
  - id: knownAllowed
    call: users#get
"""

ROWS = """tests:
  - id: rejectsBadEmail
    call: users#create
    examples:
      - {email: a}
      - {email: b}
"""


def test_each_test_is_an_item_whose_status_is_vcs(
    project: Write, pytester: pytest.Pytester
) -> None:
    project({"services/users/crud.test.yaml": CRUD})
    result = pytester.runpytest_inprocess("-v", "-rs")
    result.assert_outcomes(passed=3, failed=2, skipped=1)
    result.stdout.fnmatch_lines(
        [
            "*services/users/crud.test.yaml::users.crud::getsUser PASSED*",
            "*::users.crud::rejectsFails FAILED*",
            "*::users.crud::waitsBlocked FAILED*",
            "*::users.crud::notYetSkips SKIPPED*",
            "*::users.crud::retriesFlaky PASSED*",
            "*::users.crud::knownAllowed PASSED*",
            f"SKIPPED [[]1[]] services/users/crud.test.yaml:{line_in(CRUD, 'notYetSkips')}: not today",
        ]
    )


def test_a_file_runs_once_for_all_its_items(project: Write, pytester: pytest.Pytester) -> None:
    root = project({"services/users/crud.test.yaml": CRUD, "services/users/rows.test.yaml": ROWS})
    pytester.runpytest_inprocess()
    assert sorted(logged(root, "selected")) == [["users.crud"], ["users.rows"]]
    assert len(logged(root, "planned")) == 1, "the project is planned once per session"


def test_k_runs_only_the_chosen_tests(project: Write, pytester: pytest.Pytester) -> None:
    root = project({"services/users/crud.test.yaml": CRUD})
    result = pytester.runpytest_inprocess("-k", "getsUser or Flaky")
    result.assert_outcomes(passed=2, deselected=4)
    assert logged(root, "selected") == [["users.crud#getsUser", "users.crud#retriesFlaky"]]


def test_an_example_row_is_its_own_item(project: Write, pytester: pytest.Pytester) -> None:
    root = project({"services/users/rows.test.yaml": ROWS})
    node = "services/users/rows.test.yaml::users.rows::rejectsBadEmail [row 2]"
    result = pytester.runpytest_inprocess("-v", node)
    result.assert_outcomes(passed=1)
    assert logged(root, "selected") == [["users.rows#rejectsBadEmail:2"]]


def test_a_failure_shows_the_check_the_place_and_the_redacted_exchange(
    project: Write, pytester: pytest.Pytester
) -> None:
    project({"services/users/crud.test.yaml": CRUD})
    result = pytester.runpytest_inprocess("-k", "rejectsFails")
    line = line_in(CRUD, "id: rejectsFails")
    result.stdout.fnmatch_lines(
        [
            "users.crud#rejectsFails: 1 check failed [V5101] (in call)",
            "  ✗ status: expected 200, got 500",
            "      - 200",
            "      + 500",
            f"    --> services/users/crud.test.yaml:{line}:5",
            "exchanges (redacted):",
            "  GET http://api.test/users/1 → 500",
            "    > authorization: [redacted]",
            "    < content-type: application/json",
            '    < {"error":"boom"}',
        ]
    )
    assert "runtest" not in result.stdout.str(), "pytest shows no Python traceback for vc"
    assert "etag" not in result.stdout.str(), "a check that passed is left out"


def test_a_blocked_test_names_what_blocked_it(project: Write, pytester: pytest.Pytester) -> None:
    project({"services/users/crud.test.yaml": CRUD})
    result = pytester.runpytest_inprocess("-k", "waitsBlocked")
    result.stdout.fnmatch_lines(["users.crud#waitsBlocked: blocked by users.ok#ok"])


def test_a_test_vc_gave_no_result_for_fails_with_why(
    project: Write, pytester: pytest.Pytester
) -> None:
    project({"services/users/lost.test.yaml": "tests:\n  - id: goesLost\n    call: users#get\n"})
    result = pytester.runpytest_inprocess()
    result.assert_outcomes(failed=1)
    result.stdout.fnmatch_lines(["vc ended the run (failed) before this test finished"])


def test_the_report_names_the_tests_line(project: Write, pytester: pytest.Pytester) -> None:
    project({"services/users/crud.test.yaml": CRUD})
    result = pytester.runpytest_inprocess("-k", "rejectsFails", "-rf")
    line = line_in(CRUD, "id: rejectsFails")
    items = pytester.getitems(pytester.path / "services/users/crud.test.yaml")
    found = {item.name: item.reportinfo() for item in items}
    assert found["rejectsFails"][1] == line - 1
    assert found["rejectsFails"][2] == "users.crud#rejectsFails"
    result.stdout.fnmatch_lines(
        ["*_ users.crud#rejectsFails _*", "FAILED *::users.crud::rejectsFails*"]
    )


def test_hidden_folders_and_projects_without_a_config_are_not_collected(
    project: Write, pytester: pytest.Pytester
) -> None:
    root = project({".vibranium/build/py/users.test.yaml": CRUD})
    result = pytester.runpytest_inprocess()
    assert result.ret == pytest.ExitCode.NO_TESTS_COLLECTED
    (root / "vibranium.config.yaml").unlink()
    (root / "services/users").mkdir(parents=True)
    (root / "services/users/crud.test.yaml").write_text(CRUD)
    result = pytester.runpytest_inprocess()
    assert result.ret == pytest.ExitCode.NO_TESTS_COLLECTED
    assert logged(root, "planned") == [], "vc never started"


def test_profiles_and_sets_reach_vc(project: Write, pytester: pytest.Pytester) -> None:
    root = project({"services/users/crud.test.yaml": CRUD})
    pytester.makeini("[pytest]\nvibranium_profile = dev\n")
    pytester.runpytest_inprocess("--vc-profile", "eu", "--vc-set", "region=eu-1", "-k", "gets")
    assert logged(root, "argv") == [["sdk", "serve", "--profile", "dev,eu", "--set", "region=eu-1"]]


def test_a_set_with_no_value_is_a_usage_error(project: Write, pytester: pytest.Pytester) -> None:
    project({"services/users/crud.test.yaml": CRUD})
    result = pytester.runpytest_inprocess("--vc-set", "region")
    assert result.ret == pytest.ExitCode.USAGE_ERROR
    result.stderr.fnmatch_lines(["*--vc-set region: give it as NAME=VALUE*"])


def test_xdist_workers_run_each_item_alone(project: Write, pytester: pytest.Pytester) -> None:
    root = project({"services/users/crud.test.yaml": CRUD})
    result = pytester.runpytest_subprocess("-n", "2", "-p", "xdist")
    result.assert_outcomes(passed=3, failed=2, skipped=1)
    selected = sorted(ids for [ids] in logged(root, "selected"))
    assert selected == [f"users.crud#{name}:1" for name in sorted(_ids(CRUD))]
    assert len(logged(root, "planned")) == 2, "one sidecar and plan per worker"


def _ids(text: str) -> list[str]:
    return [line.split("id: ")[1] for line in text.splitlines() if "id: " in line]
