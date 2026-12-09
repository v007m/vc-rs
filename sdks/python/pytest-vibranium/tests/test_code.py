"""Python code tests as pytest items, the `vc` and `vc_project` fixtures, and collection errors (D338)."""

from __future__ import annotations

import pytest
from pytest_vibranium._runs import FileRun, selectors
from pytest_vibranium._session import Instance, Options, VcSession

from vibranium.results.v1 import results_pb2 as results_pb

from .conftest import Write, line_in, logged

USERS = """from vibranium import fn, status, test, test_file

users = test_file("Users").tests(
    test("listsUsers").call("users#list").expect(status(200)),
    test("listsFails").call("users#list"),  # SITE:fails
    test("checksBody").before(fn(lambda _: 1 / 0)).call("users#list"),  # SITE:raises
)


def test_calls_an_api(vc, vc_project):
    result = vc("users#get", {"userId": 1})
    assert result.ok
    assert result.status == 201
    assert str(vc_project.root).endswith("{root}")
"""

MORE = """from test_users import users

again = users
"""

CRUD = (
    "tests:\n  - id: getsUser\n    call: users#get\n  - id: deletesUser\n    call: users#delete\n"
)


def users(root_name: str) -> str:
    return USERS.replace("{root}", root_name)


def test_a_builder_is_collected_in_the_module_that_made_it(
    project: Write, pytester: pytest.Pytester
) -> None:
    root = project(
        {
            "services/users/test_users.py": users(pytester.path.name),
            "services/users/test_more.py": MORE,
        }
    )
    result = pytester.runpytest_inprocess("-v")
    result.assert_outcomes(passed=2, failed=2)
    result.stdout.fnmatch_lines(
        [
            "*services/users/test_users.py::users.users::listsUsers PASSED*",
            "*services/users/test_users.py::users.users::listsFails FAILED*",
            "*services/users/test_users.py::users.users::checksBody FAILED*",
            "*services/users/test_users.py::test_calls_an_api PASSED*",
        ]
    )
    assert "test_more.py::" not in result.stdout.str(), "an imported builder is not run twice"
    assert logged(root, "selected") == [["users.users"]]


def test_a_failure_points_at_the_python_line(project: Write, pytester: pytest.Pytester) -> None:
    text = users(pytester.path.name)
    project({"services/users/test_users.py": text})
    result = pytester.runpytest_inprocess("-k", "listsFails")
    line = line_in(text, "SITE:fails")
    result.stdout.fnmatch_lines(
        [
            "users.users#listsFails: 1 check failed [V5101] (in call)",
            "  ✕ status: expected 200, got 500",
            f"    --> services/users/test_users.py:{line}:*",
        ]
    )


def test_an_inline_function_that_raises_shows_its_traceback(
    project: Write, pytester: pytest.Pytester
) -> None:
    text = users(pytester.path.name)
    project({"services/users/test_users.py": text})
    result = pytester.runpytest_inprocess("-k", "checksBody")
    line = line_in(text, "SITE:raises")
    result.stdout.fnmatch_lines(
        [
            "users.users#checksBody: division by zero",
            f"the inline function at services/users/test_users.py:{line}:* raised:",
            "Traceback (most recent call last):",
            f'*services/users/test_users.py", line {line}, in <lambda>',
            "ZeroDivisionError: division by zero",
        ]
    )
    assert "_callback.py" not in result.stdout.str(), "the SDK's own frames are left out"


def test_tests_that_do_not_compile_fail_collection_with_the_diagnostics(
    project: Write, pytester: pytest.Pytester
) -> None:
    broken = 'from vibranium import test, test_file\n\nusers = test_file().tests(test("callsIt").call("BROKEN"))\n'
    project({"services/users/test_users.py": broken, "services/users/crud.test.yaml": CRUD})
    result = pytester.runpytest_inprocess()
    result.assert_outcomes(errors=2)
    result.stdout.fnmatch_lines(
        [
            "*error*V2001*unknown api BROKEN*",
            "error: the tests do not compile",
        ]
    )


def test_a_module_that_cannot_load_fails_every_vc_file(
    project: Write, pytester: pytest.Pytester
) -> None:
    project(
        {
            "services/users/test_users.py": users(pytester.path.name),
            "services/orders/test_orders.py": 'raise RuntimeError("no orders here")\n',
            "services/users/crud.test.yaml": CRUD,
        }
    )
    result = pytester.runpytest_inprocess()
    result.assert_outcomes(errors=3)
    result.stdout.fnmatch_lines(
        [
            "could not load the code tests:",
            "RuntimeError: no orders here",
            "vc cannot run these tests: the first vc collection error says why",
        ]
    )
    assert result.stdout.str().count("could not load the code tests") == 1, "told once in full"


def test_an_item_that_takes_too_long_fails_with_the_timeout(
    project: Write, pytester: pytest.Pytester
) -> None:
    project({"services/users/slow.test.yaml": "tests:\n  - id: slowHangs\n    call: users#get\n"})
    pytester.makeini("[pytest]\nvibranium_timeout = 0.5\n")
    result = pytester.runpytest_inprocess()
    result.assert_outcomes(failed=1)
    result.stdout.fnmatch_lines(["vc gave no result for users.slow#slowHangs within 0.5s"])


def test_a_bad_timeout_is_a_usage_error(project: Write, pytester: pytest.Pytester) -> None:
    project({"services/users/crud.test.yaml": CRUD})
    pytester.makeini("[pytest]\nvibranium_timeout = soon\n")
    result = pytester.runpytest_inprocess()
    assert result.ret == pytest.ExitCode.USAGE_ERROR


def test_a_rerun_runs_its_instance_again_alone(project: Write, pytester: pytest.Pytester) -> None:
    root = project({"services/users/crud.test.yaml": CRUD})
    session = VcSession(Options(root))
    try:
        instances = session.planned()["users.crud"]
        run = FileRun(session, "users.crud", instances)
        run.start(instances)
        first, again = run.settle(instances[0]), run.settle(instances[0])
    finally:
        session.close()
    assert isinstance(first, results_pb.Test)
    assert isinstance(again, results_pb.Test)
    assert again.id == "users.crud#getsUser"
    assert logged(root, "selected") == [["users.crud"], ["users.crud#getsUser:1"]]


def _instance(test: str, ordinal: int) -> Instance:
    return Instance(f"{test} {ordinal}", f"users.crud#{test}", ordinal, ordinal - 1, 0)


def test_selectors_name_the_file_whole_tests_or_single_instances() -> None:
    every = [_instance("a", 1), _instance("a", 2), _instance("b", 1)]
    assert selectors("users.crud", every, every) == ["users.crud"]
    assert selectors("users.crud", every, every[:2]) == ["users.crud#a"]
    assert selectors("users.crud", every, every[1:]) == ["users.crud#a:2", "users.crud#b"]
