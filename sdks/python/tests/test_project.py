"""A project: overlays, diagnostics mapped to builder calls, runs and their events, pins, callbacks."""

from __future__ import annotations

import json
import re
import time
from pathlib import Path
from typing import Any

import pytest
from conftest import alive, broken, echoed, line_of, logged, ok_file, wait_for

from vibranium import (
    Abort,
    Cancelled,
    CompileError,
    ConnectionLost,
    EngineError,
    ExportResult,
    Location,
    OptionError,
    Project,
    SavedValue,
    api,
    api_file,
    call,
    custom,
    fn,
    project,
    summary_stat,
    test,
    test_file,
    tool_names,
    transcript_of,
)
from vibranium import _sidecar as sidecar

HERE = str(Path(__file__).resolve())
CONFTEST = str(Path(__file__).with_name("conftest.py").resolve())
OK = "services/users/ok.py"
ORDERS = "services/orders/inline.py"
INLINE = ".vibranium/build/py/services/orders/inline.test.yaml"


def events_of(p: Project, **options: Any) -> list[Any]:
    return list(p.run(**options).events())


def answers(p: Project, select: str | None = None) -> list[Any]:
    """The answers the fake warns once it has invoked every callback of the run's program."""
    events = events_of(p, **({"select": select} if select else {}))
    return json.loads(echoed(events[0]))


def sent(p: Project, **options: Any) -> dict[str, Any]:
    """The run request the fake echoes in its first event."""
    return json.loads(echoed(events_of(p, **options)[0]))


class TestCallbacks:
    def test_writes_each_function_as_a_callback_and_answers_with_its_value(self, fake):
        p = fake("callback")

        def seed(given):
            return {"seeded": given["vars"].get("n")}

        p.add(
            test_file("Inline").tests(
                test("seeds").steps(
                    fn(seed),
                    call("orders#create").expect(custom(lambda _: True)),
                    fn(seed),
                    fn(lambda _: None),
                )
            ),
            ORDERS,
        )
        assert re.findall(r"callback:cb\d", p.files()[INLINE]) == [
            "callback:cb1",
            "callback:cb2",
            "callback:cb1",
            "callback:cb3",
        ]
        assert answers(p) == [
            {"result": {"seeded": 0}},
            {"result": True},
            {"result": None},
        ]

    def test_takes_inline_hooks_on_an_api_file_and_an_api(self, fake):
        p = fake("callback")

        def sign(given):
            request = given["request"]
            return {**request, "headers": {**request["headers"], "x-sig": "abc"}}

        p.add(
            api_file("Orders")
            .before_request(sign)
            .apis(api("create").post("/orders").after_response(lambda _: None)),
            "services/orders/orders.py",
        )
        text = next(iter(p.files().values()))
        assert "beforeRequest:\n  - script: callback:cb1\n" in text
        assert "afterResponse:\n      - script: callback:cb2\n" in text

    def test_answers_a_raise_with_its_message_and_tells_on_callback_error(self, fake):
        seen: list[tuple[BaseException, int]] = []
        p = fake("callback", on_callback_error=lambda e, entry: seen.append((e, entry.site.line)))

        def throws(_):
            raise ValueError("total is wrong")

        p.add(
            test_file("Inline").tests(
                test("checks").steps(
                    call("orders#create").expect(custom(throws)),  # SITE:throws
                )
            ),
            ORDERS,
        )
        [answer] = answers(p)
        assert answer["error"]["code"] == -32000
        assert answer["error"]["message"] == "total is wrong"
        assert HERE in answer["error"]["data"]["stack"]
        assert len(seen) == 1
        assert str(seen[0][0]) == "total is wrong"
        assert seen[0][1] == line_of(HERE, "SITE:" + "throws")

    def test_refuses_a_value_that_is_not_json_and_a_callback_the_project_lacks(self, fake):
        p = fake("callback")
        p.add(test_file("Inline").tests(test("big").steps(fn(lambda _: {"n": {1, 2}}))), ORDERS)
        [answer] = answers(p)
        assert answer["error"]["code"] == -32000
        assert re.search(r"a set at n, which is not JSON", answer["error"]["message"])
        [missing] = answers(fake("callback"))
        assert missing["error"]["message"] == "this project has no inline callback missing"

    def test_answers_an_async_function_with_its_awaited_value(self, fake):
        p = fake("callback")

        async def later(given):
            return {"n": given["vars"]["n"]}

        p.add(test_file("Inline").tests(test("async").steps(fn(later))), ORDERS)
        assert answers(p) == [{"result": {"n": 0}}]

    def test_cancels_a_callback_vc_gives_up_on_and_never_answers_it_late(
        self, fake, tmp_path: Path
    ):
        log = tmp_path / "log"
        p = fake("callback", env={"FAKE_VC_LOG_FILE": str(log)})
        told: list[bool] = []

        def hangs(_, context):
            told.append(context.cancelled.wait(5))
            time.sleep(0.03)
            return {}

        p.add(test_file("Inline").tests(test("hangs").steps(fn(hangs))), ORDERS)
        assert answers(p, "timeout") == [{"cancelled": "cb1"}]
        assert told == [True]
        time.sleep(0.1)
        assert [entry for entry in logged(log) if "late" in entry] == []

    def test_numbers_callbacks_per_project_the_same_function_keeping_its_id(self):
        def shared(_):
            return {}

        file = test_file("Inline").tests(test("a").steps(fn(lambda _: {}), fn(shared)))
        one = project(".").add(file, ORDERS)
        two = (
            project(".")
            .add(test_file("Other").tests(test("b").steps(fn(shared))), "services/orders/other.py")
            .add(file, ORDERS)
        )

        def ids(p: Project, path: str) -> list[str]:
            return re.findall(r"callback:cb\d", p.files()[path])

        assert ids(one, INLINE) == ["callback:cb1", "callback:cb2"]
        other = ".vibranium/build/py/services/orders/other.test.yaml"
        assert ids(two, other) == ["callback:cb1"]
        assert ids(two, INLINE) == ["callback:cb2", "callback:cb1"]


class TestDiagnostics:
    def test_maps_a_diagnostic_back_to_the_builder_call_with_its_help_and_fix(self, fake):
        p = fake()
        p.add(broken(), "services/users/broken.py")
        [error] = p.check()
        assert (error.code, error.severity, error.message) == (
            "V2001",
            "error",
            "unknown api BROKEN",
        )
        assert error.text == "no api has this ID"
        assert error.at is not None
        assert error.at.file == ".vibranium/build/py/services/users/broken.test.yaml"
        assert error.site is not None
        assert (error.site.file, error.site.line) == (CONFTEST, line_of(CONFTEST, "SITE:broken"))
        assert error.notes == ("IDs are case-sensitive",)
        assert error.help == ("call an api that exists",)
        assert [(f.title, f.certain) for f in error.fixes] == [("use users#get", True)]
        assert error.fixes[0].edits[0].new_text == "users#get"
        [label] = error.secondary
        assert label.at == Location("services/users/users.api.yaml", 4, 3)
        assert label.text == "apis are here"
        assert label.site is None

    def test_raises_a_compile_error_before_running_a_project_with_errors(self, fake):
        p = fake()
        p.add(broken(), "services/users/broken.py")
        with pytest.raises(CompileError) as raised:
            p.run().result(10)
        assert len(raised.value.diagnostics) == 1
        line = line_of(CONFTEST, "SITE:broken")
        lines = str(raised.value).split("\n")
        assert lines[:2] == ["the project has 1 error:", "error[V2001]: unknown api BROKEN"]
        assert re.fullmatch(rf"  --> tests/conftest\.py:{line}:\d+", lines[2])
        assert lines[3:] == [
            "  (in .vibranium/build/py/services/users/broken.test.yaml:5:11)",
            "   = no api has this ID",
            "   = services/users/users.api.yaml:4:3: apis are here",
            "   = note: IDs are case-sensitive",
            "   = help: call an api that exists",
            "   = fix: use users#get",
        ]
        with pytest.raises(CompileError):
            p.export()
        with pytest.raises(CompileError):
            p.plan()

    def test_runs_and_exports_when_only_a_check_finding_is_an_error(self, fake):
        p = fake()
        file = test_file("CHECKONLY")  # SITE:checkonly
        p.add(file.tests(test("ok").call("users#get")), "services/users/checkonly.py")
        line = line_of(HERE, "SITE:" + "checkonly")
        result = p.run().result(10)
        assert result.status == "passed"
        [finding] = result.diagnostics
        assert (finding.code, finding.severity) == ("V2003", "error")
        assert finding.site is not None
        assert (finding.site.file, finding.site.line) == (HERE, line)
        exported = p.export()
        assert exported.files == {"services/x.test.yaml": "program p2\n"}
        assert [d.code for d in exported.diagnostics] == ["V2003"]
        assert [d.code for d in p.check()] == ["V2003"]

    def test_keeps_warnings_and_still_runs(self, fake):
        p = fake()
        p.add(test_file("WARN").tests(test("ok").call("users#get")), "services/users/warn.py")
        result = p.run().result(10)
        assert result.status == "passed"
        assert [(d.code, d.severity) for d in result.diagnostics] == [("V4001", "warning")]


class TestRuns:
    def test_runs_with_the_request_the_options_describe_and_streams_events(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        handle = p.run(
            select=["users.ok#ok", "fails"],
            tags=["smoke"],
            seed=7,
            record=False,
            repeat=2,
            profile="ci",
            sets={"a": 1},
        )
        events = list(handle.events())
        result = handle.result(10)
        assert [(e.type, e.seq) for e in events] == [
            ("warned", 1),
            ("runFinished", 3),
            ("report", 4),
        ]
        assert json.loads(echoed(events[0])) == {
            "handle": "sdk-1",
            "selection": {
                "ids": ["users.ok#ok", "fails"],
                "tags": ["smoke"],
                "paths": [],
                "includeSkipped": False,
            },
            "profiles": ["ci"],
            "sets": ["a=1"],
            "repeat": 2,
            "seed": "7",
            "bail": False,
            "failed": False,
            "noCache": False,
            "record": False,
            "strict": False,
            "reports": [],
            "program": "p1",
        }
        assert (result.status, result.ok, result.totals.passed, result.totals.failed) == (
            "failed",
            False,
            2,
            0,
        )
        assert list(handle.events()) == events

    def test_keeps_each_summary_a_run_reduced_and_counts_the_failed_ones(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        result = p.run(select="summarised").result(10)
        assert (result.ok, result.totals.passed, result.totals.summaries_failed) == (False, 2, 1)
        assert [summary.test for summary in result.summaries] == ["a.b#summarised"]
        stat = summary_stat(result.summaries[0], "fits", "passRate")
        assert stat is not None
        assert stat.value == 0.5

    def test_keeps_each_conversation_a_run_reported_read_by_its_action(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        result = p.run(select="looped").result(10)
        assert [talk.owner.label for talk in result.conversations] == ["a.b#asks"]
        transcript = transcript_of(result.conversations, "chat")
        assert transcript is not None
        assert (transcript.stopped, tool_names(transcript)) == ("answered", ["lookupOrder"])
        assert transcript_of(result.conversations, "chat", owner="a.b#other") is None

    def test_gives_each_run_a_handle_of_its_own(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        handles = [p.run() for _ in range(3)]
        assert [h.handle for h in handles] == ["sdk-1", "sdk-2", "sdk-3"]
        echoes = [json.loads(echoed(next(iter(h.events()))))["handle"] for h in handles]
        assert echoes == ["sdk-1", "sdk-2", "sdk-3"]

    @pytest.mark.parametrize("how", ["abort", "cancel"])
    def test_cancels_a_run_and_events_end_with_the_same_error(self, fake, tmp_path: Path, how):
        log = tmp_path / "log"
        p = fake("", env={"FAKE_VC_LOG_FILE": str(log)})
        p.add(ok_file(), OK)
        abort = Abort()
        handle = p.run(select="hang", abort=abort)
        events = iter(handle.events())
        assert next(events).type == "warned"
        if how == "abort":
            abort.abort()
        else:
            handle.cancel()
        with pytest.raises(Cancelled) as raised:
            handle.result(10)
        with pytest.raises(Cancelled) as again:
            next(events)
        assert again.value is raised.value
        wait_for(lambda: {"finished": "sdk-1"} in logged(log))
        assert logged(log)[:2] == [
            {"ran": "sdk-1"},
            {"cancel": {"run": "sdk-1", "level": "CANCEL_LEVEL_STOP"}},
        ]
        assert p.run().result(10).ok

    def test_cancels_a_run_whose_event_it_cannot_read_and_releases_its_program(
        self, fake, tmp_path: Path
    ):
        log = tmp_path / "log"
        p = fake("", env={"FAKE_VC_LOG_FILE": str(log)})
        p.add(ok_file(), OK)
        with pytest.raises(ConnectionLost, match="RunResponse"):
            p.run(select=["malformed", "hang"]).result(10)
        entries = logged(log)
        assert entries[:3] == [
            {"ran": "sdk-1"},
            {"cancel": {"run": "sdk-1", "level": "CANCEL_LEVEL_STOP"}},
            {"finished": "sdk-1"},
        ]
        assert len(entries) == 4
        assert isinstance(entries[3]["released"], str)

    @pytest.mark.parametrize("case", [("not_found", 0), ("internal", 1)])
    def test_warns_of_a_refused_cancel_only_when_the_run_may_still_be_going(
        self, fake, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, case: tuple[str, int]
    ):
        code, warned = case
        told: list[str] = []
        monkeypatch.setattr(
            sidecar.warnings, "warn", lambda message, *_, **__: told.append(message)
        )
        log = tmp_path / "log"
        p = fake("", env={"FAKE_VC_CANCEL_ERROR": code, "FAKE_VC_LOG_FILE": str(log)})
        handle = p.run(select="hang")
        next(iter(handle.events()))
        handle.cancel()
        with pytest.raises(Cancelled):
            handle.result(10)
        wait_for(lambda: {"finished": "sdk-1"} in logged(log))
        p.list_runs()
        time.sleep(0.05)
        assert len(told) == warned
        if warned:
            assert re.search(r"sdk-1.*cancel refused: internal", told[0])

    def test_never_sends_a_run_that_aborts_while_it_waits_for_a_call_slot(
        self, fake, tmp_path: Path
    ):
        log = tmp_path / "log"
        p = fake("", env={"FAKE_VC_LOG_FILE": str(log)})
        aborts = [Abort() for _ in range(64)]
        holding = [p.run(select="hang", abort=abort) for abort in aborts]
        wait_for(lambda: {"ran": "sdk-64"} in logged(log))
        queued = Abort()
        late = p.run(select="hang", abort=queued)
        time.sleep(0.02)
        queued.abort()
        with pytest.raises(Cancelled):
            late.result(10)
        aborts[0].abort()
        wait_for(lambda: {"finished": "sdk-1"} in logged(log))
        time.sleep(0.05)
        entries = logged(log)
        assert {"ran": "sdk-65"} not in entries
        assert {"cancel": {"run": "sdk-65", "level": "CANCEL_LEVEL_STOP"}} not in entries
        for abort in aborts:
            abort.abort()
        for handle in holding:
            with pytest.raises(Cancelled):
                handle.result(10)

    def test_raises_the_reason_the_run_was_aborted_with(self, fake):
        p = fake()
        abort = Abort()
        handle = p.run(select="hang", abort=abort)
        next(iter(handle.events()))
        reason = RuntimeError("the user pressed stop")
        abort.abort(reason)
        with pytest.raises(RuntimeError) as raised:
            handle.result(10)
        assert raised.value is reason

    def test_refuses_a_run_whose_abort_has_already_fired_before_the_sidecar_starts(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        abort = Abort()
        abort.abort()
        handle = p.run(abort=abort)
        with pytest.raises(Cancelled) as raised:
            handle.result(10)
        with pytest.raises(Cancelled) as again:
            list(handle.events())
        assert again.value is raised.value
        assert p.vc_version is None

    def test_checks_the_files_on_disk_unpinned_with_no_release(self, fake, tmp_path: Path):
        pid_file = tmp_path / "pid"
        p = fake("norelease", env={"FAKE_VC_PID_FILE": str(pid_file)})
        assert p.check() == []
        pid = pid_file.read_text()
        assert p.check() == []
        assert list(p.list_runs().runs) == []
        assert pid_file.read_text() == pid

    def test_refuses_failed_once_builder_files_are_added_before_the_sidecar_starts(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        with pytest.raises(OptionError, match="rerun failures with `select`") as raised:
            p.run(failed=True)
        assert raised.value.option == "failed"
        assert p.vc_version is None

    def test_runs_failed_on_the_files_on_disk_when_no_builder_file_is_added(self, fake):
        p = fake()
        request = sent(p, failed=True)
        assert request["failed"] is True
        assert "program" not in request

    def test_skips_a_run_notification_with_no_event(self, fake):
        handle = fake().run(select="empty")
        result = handle.result(10)
        assert (result.status, result.ok) == ("passed", True)
        assert [e.type for e in handle.events()] == ["warned", "runFinished", "report"]

    def test_fails_the_run_on_a_malformed_event(self, fake):
        with pytest.raises(ConnectionLost, match=r"malformed vibranium\.engine\.v1\.RunResponse"):
            fake().run(select="malformed").result(10)

    def test_runs_the_files_on_disk_with_no_program_when_nothing_is_added(self, fake):
        p = fake()
        result = p.run(tags=["smoke"]).result(10)
        assert (result.status, result.ok, result.diagnostics) == ("passed", True, ())
        assert "program" not in sent(p)

    def test_runs_at_once_on_programs_of_their_own(self, fake):
        p = fake("", env={"FAKE_VC_RUN_DELAY_MS": "20"})
        p.add(ok_file(), OK)
        a, b = p.run(tags=["a"]), p.run(tags=["b"])
        assert [a.result(10).status, b.result(10).status] == ["passed", "passed"]

    def test_waits_for_a_free_pin_past_the_64_programs_a_session_may_pin(self, fake):
        p = fake("", env={"FAKE_VC_RUN_DELAY_MS": "20"})
        p.add(ok_file(), OK)
        runs = [p.run() for _ in range(70)]
        assert all(run.result(20).ok for run in runs)

    def test_releases_its_program_on_every_path_failures_included(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        for _ in range(70):
            with pytest.raises(EngineError):
                p.run(select="rejects").result(10)
            p.check()
            p.export()
        assert p.run().result(10).ok


class TestOperations:
    def test_exports_the_compiled_files(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        assert p.export() == ExportResult({"services/x.test.yaml": "program p1\n"}, (), ())

    def test_lists_runner_only_work_with_the_callbacks_it_needs(self, fake):
        p = fake("", env={"FAKE_VC_EXPORT": "echo"})

        def seed(_):
            return {}

        p.add(
            test_file("Inline").tests(
                test("plain").call("users#get"), test("inline").steps(fn(seed))
            ),
            ORDERS,
        )
        exported = p.export()
        assert list(exported.files) == [INLINE]
        assert "callback:" not in exported.files[INLINE]
        [cut] = exported.runner_only
        assert (cut.path, cut.test) == (INLINE, "orders.inline#inline")
        assert [(c.id, c.function) for c in cut.callbacks] == [("cb1", seed)]

    def test_plans_the_instances_a_run_would_run(self, fake):
        p = fake()
        p.add(ok_file(), OK)
        plan = p.plan(select="users.ok#ok", repeat=2)
        assert json.loads(plan.line) == {
            "selection": {
                "ids": ["users.ok#ok"],
                "tags": [],
                "paths": [],
                "includeSkipped": False,
            },
            "repeat": 2,
            "program": "p1",
        }
        assert (plan.instances, plan.tree, plan.notices) == (2, "ok\nrows [1]\n", ("a notice",))
        assert [(i.test, i.label, i.repeat_index) for i in plan.planned] == [
            ("users.ok#ok", "ok", 0),
            ("users.ok#rows", "rows [1]", 1),
        ]
        assert plan.planned[1].HasField("example_row")
        assert not plan.planned[0].HasField("example_row")
        assert "program" not in json.loads(fake().plan(tags=["smoke"]).line)

    def test_calls_an_api_and_takes_the_status_and_body_from_its_response(self, fake):
        p = fake()
        result = p.call("users#create", {"name": "Ada", "age": 36}, keep=True, profile=["ci"])
        assert (result.exit, result.ok, result.status, result.body) == (0, True, 201, {"id": "u1"})
        assert result.saved == (SavedValue("userId", "users#create", "u1"),)
        assert result.notices == ("a notice",)
        assert '"vars":["name=Ada","age=36"],"keep":true,"profiles":["ci"]' in result.text
        failed = p.call("users#fails")
        assert (failed.ok, failed.status, failed.body) == (False, None, None)

    def test_asks_for_a_source_path_when_it_cannot_tell_which_module_built_a_file(self, fake):
        p = fake()
        scope: dict[str, Any] = {"test_file": test_file}
        exec(compile("built = test_file('Repl')", "<stdin>", "exec"), scope)
        with pytest.raises(ValueError, match="could not tell which module built this file"):
            p.add(scope["built"])
        p.add(scope["built"], "services/repl.py")
        assert list(p.files()) == [".vibranium/build/py/services/repl.test.yaml"]

    def test_refuses_two_files_from_one_source_path_and_keeps_paths_in_the_project(self, fake):
        p = fake()
        p.add(broken(), "services/a.py")
        target = r"\.vibranium/build/py/services/a\.test\.yaml"
        with pytest.raises(ValueError, match=rf"two test files map to {target}: services/a\.py"):
            p.add(broken(), "services/a.py")
        with pytest.raises(ValueError, match="two test files"):
            p.add(broken(), "services/a.vc.py")
        with pytest.raises(ValueError, match="two test files"):
            p.add(broken(), "./services/../services/a.py")
        with pytest.raises(ValueError, match="two test files"):
            p.add(broken(), ".\\services\\a.py")
        with pytest.raises(ValueError, match="not inside the project"):
            p.add(broken())
        assert list(p.files()) == [".vibranium/build/py/services/a.test.yaml"]
        assert p.added[".vibranium/build/py/services/a.test.yaml"].id == "a"

    def test_closes_its_sidecar_when_the_with_block_ends(self, fake_env, tmp_path: Path):
        pid_file = tmp_path / "pid"
        with project(tmp_path, env=fake_env("", FAKE_VC_PID_FILE=str(pid_file))) as p:
            p.list_runs()
        wait_for(pid_file.exists)
        assert not alive(int(pid_file.read_text()))
