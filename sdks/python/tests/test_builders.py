"""Builders: immutability, call sites, merging, callbacks, and the YAML and path rules they rely on."""

from __future__ import annotations

import json
import threading
from pathlib import Path

import pytest
import yaml

from vibranium import (
    UNSET,
    api,
    api_file,
    body,
    call,
    conversed_of,
    custom,
    embedding,
    emit_yaml,
    file_id,
    fn,
    from_yaml,
    is_,
    judge,
    overlay_path,
    plugin_format,
    plugin_score,
    response,
    score,
    status,
    summary_gate,
    summary_of,
    summary_stat,
    test,
    test_file,
    tool,
    tool_call,
    tool_error,
    tool_result,
    tool_results,
    v,
)
from vibranium._callback import CallbackRegistry, check_json
from vibranium._events import RunEvent
from vibranium._node import BuildContext, SiteMap, build_value
from vibranium._paths import project_path
from vibranium._results import run_result
from vibranium._sourcemap import SourceMap, line_index, map_json, map_lines
from vibranium._yamlload import load_yaml
from vibranium.engine.v1 import events_pb2 as events_pb
from vibranium.generated import api_call, hooks
from vibranium.results.v1 import results_pb2 as results_pb

FIXTURES = Path(__file__).parent / "fixtures"
HERE = str(Path(__file__).resolve())


def load_corpus() -> list[dict[str, object]]:
    with (FIXTURES / "emit_corpus.json").open(encoding="utf-8", newline="") as handle:
        return json.load(handle)  # type: ignore[no-any-return]


def test_emits_every_corpus_tree_as_the_typescript_emitter_does() -> None:
    corpus = load_corpus()
    misses = [case for case in corpus if emit_yaml(case["tree"]) != case["yaml"]]  # type: ignore[arg-type]
    assert len(corpus) > 1000
    assert misses == []


def test_writes_numbers_as_the_yaml_library_does() -> None:
    assert (
        emit_yaml({"a": -0.0, "b": 1e21, "c": 1.5, "d": 2.0}) == "a: -0\nb: 1e+21\nc: 1.5\nd: 2\n"
    )


def test_builders_are_immutable() -> None:
    base = test("t").call("a")
    with_status = base.expect(status(200))
    assert "expect" not in emit_yaml(test_file().tests(base).build().tree)
    assert "status: 200" in emit_yaml(test_file().tests(with_status).build().tree)


def test_records_the_call_site_of_each_node() -> None:
    built = test_file("Sites").tests(test("t").call("a")).build()
    site = built.sites.nearest(("tests", 0, "call"))
    assert site is not None
    assert site.file == HERE
    assert site.line > 0


def test_merges_vars_and_appends_tags() -> None:
    tree = test_file().vars(a=1).vars({"b": 2}).tags("x").tags("y").build().tree
    assert tree == {"vars": {"a": 1, "b": 2}, "tags": ["x", "y"]}


def test_merges_checks_on_the_same_subject() -> None:
    tree = test_file().tests(test("t").call("a").expect(status(200)).expect(body("id").exists()))
    assert emit_yaml(tree.build().tree) == (
        "tests:\n  - id: t\n    call: a\n    expect:\n      status: 200\n"
        "      body:\n        match:\n          id:\n            $exists: true\n"
    )


def test_combines_matchers_on_one_subject() -> None:
    tree = test_file().tests(
        test("t").call("a").expect(body("n").matches(is_.gt(1).and_(is_.lt(5))))
    )
    assert load_yaml(emit_yaml(tree.build().tree)) == {
        "tests": [
            {"id": "t", "call": "a", "expect": {"body": {"match": {"n": {"$gt": 1, "$lt": 5}}}}}
        ]
    }


def test_writes_scores_by_label_and_a_later_label_replaces_the_earlier_one() -> None:
    checks = (
        test("t")
        .call("a")
        .expect(
            score("cites", "match", value="refund"),
            score(
                "usesOrderTool", "toolCalls", expected=[{"name": "lookupOrder"}], allowExtra=True
            ),
            score("cites", "match", mode="contains", value="refund", threshold=1),
        )
    )
    assert load_yaml(emit_yaml(test_file().tests(checks).build().tree))["tests"][0]["expect"] == {
        "scores": {
            "cites": {"scorer": "match", "mode": "contains", "value": "refund", "threshold": 1},
            "usesOrderTool": {
                "scorer": "toolCalls",
                "expected": [{"name": "lookupOrder"}],
                "allowExtra": True,
            },
        }
    }


def test_writes_judge_and_embedding_scores_with_every_key_and_only_the_keys_given() -> None:
    checks = (
        test("t")
        .call("a")
        .expect(
            judge(
                "onPolicy",
                judge="judges#claude",
                rubric="correctness",
                mode="reference",
                reference="Refunds take 5 to 7 working days.",
                question="${var.question}",
                contexts="${response.body.sources[*].text}",
                criteria="Names the card.",
                samples=3,
                logprobs=False,
                threshold=0.66,
            ),
            judge(
                "beatsBaseline",
                judge="judges#strict",
                rubric="preference",
                mode="pairwise",
                against="${step.baseline.ai.text}",
                weight=0,
            ),
            embedding(
                "closeToGolden",
                api="embeddings#small",
                expected="Refunds take 5 to 7 working days.",
                threshold=0.85,
            ),
        )
    )
    assert load_yaml(emit_yaml(test_file().tests(checks).build().tree))["tests"][0]["expect"] == {
        "scores": {
            "onPolicy": {
                "scorer": "judge",
                "judge": "judges#claude",
                "rubric": "correctness",
                "mode": "reference",
                "question": "${var.question}",
                "contexts": "${response.body.sources[*].text}",
                "reference": "Refunds take 5 to 7 working days.",
                "criteria": "Names the card.",
                "samples": 3,
                "logprobs": False,
                "threshold": 0.66,
            },
            "beatsBaseline": {
                "scorer": "judge",
                "judge": "judges#strict",
                "rubric": "preference",
                "mode": "pairwise",
                "against": "${step.baseline.ai.text}",
                "weight": 0,
            },
            "closeToGolden": {
                "scorer": "embedding",
                "api": "embeddings#small",
                "expected": "Refunds take 5 to 7 working days.",
                "threshold": 0.85,
            },
        }
    }


def test_writes_a_plugin_score_with_its_scorer_and_the_keys_its_schema_asks_for() -> None:
    checks = (
        test("t")
        .call("a")
        .expect(
            plugin_score("civil", "toxicity", attributes=["toxicity", "insult"], threshold=0.5),
            plugin_score("guarded", "llamaGuard", of="${var.prompt}", weight=0),
        )
    )
    assert load_yaml(emit_yaml(test_file().tests(checks).build().tree))["tests"][0]["expect"] == {
        "scores": {
            "civil": {"scorer": "toxicity", "attributes": ["toxicity", "insult"], "threshold": 0.5},
            "guarded": {"scorer": "llamaGuard", "of": "${var.prompt}", "weight": 0},
        }
    }


def test_writes_a_format_plugin_s_format_in_an_api_and_a_file_block() -> None:
    built = (
        api_file()
        .ai(plugin_format("gemini-array"))
        .apis(api("ask").ai(plugin_format("ndjson"), price="gemini-2.5-flash"))
    )
    assert load_yaml(emit_yaml(built.build().tree)) == {
        "ai": {"format": "gemini-array"},
        "apis": [{"id": "ask", "ai": {"format": "ndjson", "price": "gemini-2.5-flash"}}],
    }


def test_writes_a_matrix_and_a_typed_summary_as_yaml_writes_them() -> None:
    built = (
        test("answersInMood")
        .call("assistant#ask")
        .matrix(mood=["calm", "angry"], temperature=[0, 0.5])
        .summary(
            cluster="source",
            baseline={"cell": {"mood": "calm"}},
            scores={
                "fits": {
                    "passRate": is_.gte("90%"),
                    "ci": 95,
                    "passAll": 3,
                    "groupBy": "topic",
                    "gap": {"$lte": 0.1},
                    "distribution": {"reference": {"pass": 1}, "distance": is_.lte(0.2)},
                    "labels": "human",
                    "kappa": is_.gte(0.6),
                }
            },
            overall={"mean": is_.gte(0.8)},
            cost=is_.lt(2),
            firstTokenP95=is_.lt("800ms"),
        )
    )
    written = load_yaml(emit_yaml(test_file().tests(built).build().tree))["tests"][0]
    assert written["matrix"] == {"mood": ["calm", "angry"], "temperature": [0, 0.5]}
    assert written["summary"] == {
        "cluster": "source",
        "baseline": {"cell": {"mood": "calm"}},
        "scores": {
            "fits": {
                "passRate": {"$gte": "90%"},
                "ci": 95,
                "passAll": 3,
                "groupBy": "topic",
                "gap": {"$lte": 0.1},
                "distribution": {"reference": {"pass": 1}, "distance": {"$lte": 0.2}},
                "labels": "human",
                "kappa": {"$gte": 0.6},
            }
        },
        "overall": {"mean": {"$gte": 0.8}},
        "cost": {"$lt": 2},
        "firstTokenP95": {"$lt": "800ms"},
    }


def test_reads_a_summary_finished_event_by_cell_label_and_reducer() -> None:
    summary = results_pb.Summary(test="support.answers#answersInMood")
    cell = summary.cells.add(cell=1, label="mood=angry")
    cell.entries.add(label="fits").stats.add(reducer="passRate", value=0.5)
    cell.gates.add(target="scores.fits.passRate", verdict=results_pb.GATE_VERDICT_FAIL)
    event = RunEvent("summaryFinished", 9, events_pb.SummaryFinished(summary=summary))
    read = summary_of(event)
    assert read is not None
    assert read.test == "support.answers#answersInMood"
    stat = summary_stat(read, "fits", "passRate", cell="mood=angry")
    assert stat is not None
    assert stat.value == 0.5
    assert summary_stat(read, "fits", "passRate") is None, "no cell without a matrix here"
    gate = summary_gate(read, "scores.fits.passRate", cell="mood=angry")
    assert gate is not None
    assert gate.verdict == results_pb.GATE_VERDICT_FAIL
    assert summary_of(RunEvent("runFinished", 10, events_pb.RunFinished())) is None


def test_a_run_result_counts_failed_summaries_and_keeps_each_summary() -> None:
    finished = events_pb.RunFinished(totals=results_pb.Totals(passed=16, summaries_failed=1))
    summary = results_pb.Summary(test="a.b#c", status=results_pb.SUMMARY_STATUS_FAILED)
    result = run_result(finished, (), (summary,))
    assert (result.totals.passed, result.totals.summaries_failed) == (16, 1)
    assert result.summaries == (summary,)


def test_retry_refuses_a_count_and_options_together() -> None:
    with pytest.raises(TypeError):
        call("a").retry(2, delay="1s")


def test_names_inline_functions_once_each_in_order() -> None:
    def first(_: object) -> bool:
        return True

    def second(_: object) -> None:
        return None

    registry = CallbackRegistry()
    built = (
        test_file()
        .tests(
            test("a").call("x").expect(custom(first)),
            test("b").steps(fn(second), fn(first)),
        )
        .build(registry)
    )
    assert at_tree(built.tree, "tests", 0, "expect", "custom", 0, "script") == "callback:cb1"
    assert at_tree(built.tree, "tests", 1, "steps", 0, "script") == "callback:cb2"
    assert at_tree(built.tree, "tests", 1, "steps", 1, "script") == "callback:cb1"
    assert len(registry) == 2


def at_tree(tree: object, *path: str | int) -> object:
    for key in path:
        tree = tree[key]  # type: ignore[index]
    return tree


def test_invokes_a_callback_with_its_input_and_context() -> None:
    seen: list[object] = []

    def check(payload: object, ctx: object) -> dict[str, object]:
        seen.append((payload, ctx))
        return {"pass": True}

    registry = CallbackRegistry()
    callback_id = registry.name(check, registry_site())
    result = registry.invoke({"id": callback_id, "input": {"vars": {}}}, threading.Event())
    assert result == {"pass": True}
    assert seen[0][0] == {"vars": {}}  # type: ignore[index]


def test_runs_an_async_callback() -> None:
    async def later(payload: object) -> object:
        return payload

    registry = CallbackRegistry()
    callback_id = registry.name(later, registry_site())
    assert registry.invoke({"id": callback_id, "input": 3}, threading.Event()) == 3


def test_refuses_an_unknown_callback_and_reports_errors() -> None:
    errors: list[str] = []
    registry = CallbackRegistry(lambda exc, entry: errors.append(f"{entry.id}: {exc}"))

    def boom(_: object) -> None:
        raise ValueError("bad input")

    callback_id = registry.name(boom, registry_site())
    with pytest.raises(LookupError):
        registry.invoke({"id": "cb9", "input": None}, threading.Event())
    with pytest.raises(ValueError, match="bad input"):
        registry.invoke({"id": callback_id, "input": None}, threading.Event())
    assert errors == ["cb1: bad input"]


@pytest.mark.parametrize("value", [float("nan"), {1: "a"}, {"a": {1, 2}}, b"x"])
def test_refuses_a_callback_result_that_is_not_json(value: object) -> None:
    with pytest.raises(TypeError, match="not JSON"):
        check_json(value)


def registry_site() -> object:
    from vibranium._site import capture_site  # noqa: PLC0415

    return capture_site()


def test_a_build_without_a_registry_still_names_callbacks() -> None:
    tree = api_file().apis(api("a").before_request(lambda request: request)).build().tree
    assert at_tree(tree, "apis", 0, "beforeRequest", 0, "script") == "callback:cb1"


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("a: yes", {"a": "yes"}),
        ("a: on", {"a": "on"}),
        ("a: 0x1F", {"a": 31}),
        ("a: 0o17", {"a": 15}),
        ("a: 010", {"a": 10}),
        ("a: .inf", {"a": float("inf")}),
        ("a: 2001-01-01", {"a": "2001-01-01"}),
        ("a: ~", {"a": None}),
        ("a: True", {"a": True}),
        ("a: 1e3", {"a": 1000.0}),
    ],
)
def test_reads_yaml_with_the_core_schema(text: str, expected: object) -> None:
    assert load_yaml(text) == expected


def test_refuses_duplicate_keys() -> None:
    with pytest.raises(yaml.YAMLError, match="appears twice"):
        load_yaml("a: 1\na: 2\n")


@pytest.mark.parametrize(
    ("source", "kind", "overlay", "file"),
    [
        (
            "services/users/test_crud.py",
            "test",
            ".vibranium/build/py/services/users/crud.test.yaml",
            "users.crud",
        ),
        (
            "services/users/crud_test.py",
            "test",
            ".vibranium/build/py/services/users/crud.test.yaml",
            "users.crud",
        ),
        (
            "services/users/crud_test.vc.py",
            "test",
            ".vibranium/build/py/services/users/crud.test.yaml",
            "users.crud",
        ),
        (
            "services/users/crud.vc_test.py",
            "test",
            ".vibranium/build/py/services/users/crud.test.yaml",
            "users.crud",
        ),
        (
            "services/users/test_crud.vc.py",
            "test",
            ".vibranium/build/py/services/users/crud.test.yaml",
            "users.crud",
        ),
        (
            "services/users/test_.py",
            "test",
            ".vibranium/build/py/services/users/test_.test.yaml",
            "users.test_",
        ),
        (
            "test_smoke.py",
            "test",
            ".vibranium/build/py/smoke.test.yaml",
            "smoke",
        ),
        (
            "services/users/users.py",
            "api",
            ".vibranium/build/py/services/users/users.api.yaml",
            "users",
        ),
        (
            "services/pay/refunds/partial.vc.py",
            "test",
            ".vibranium/build/py/services/pay/refunds/partial.test.yaml",
            "pay.refunds.partial",
        ),
        (
            "load/checkout/peak.py",
            "load",
            ".vibranium/build/py/load/checkout/peak.load.yaml",
            "checkout.peak",
        ),
    ],
)
def test_maps_a_module_to_its_overlay_and_file_id(
    source: str, kind: str, overlay: str, file: str
) -> None:
    assert overlay_path(source, kind) == overlay
    assert file_id(overlay, kind) == file


def test_refuses_paths_outside_the_project(tmp_path: Path) -> None:
    assert project_path(tmp_path, tmp_path / "a" / ".." / "b.py") == "b.py"
    assert project_path(tmp_path, "a\\b.py") == "a/b.py"
    for outside in ["../x.py", "/etc/passwd", "C:/x.py", str(tmp_path)]:
        with pytest.raises(ValueError, match="not inside the project"):
            project_path(tmp_path, outside)


def test_refuses_an_overlay_of_a_file_that_is_not_python() -> None:
    with pytest.raises(ValueError, match="not a Python module"):
        overlay_path("services/users/crud.ts", "test")


def test_starts_a_builder_from_a_yaml_file(tmp_path: Path) -> None:
    path = tmp_path / "crud.test.yaml"
    path.write_text("name: Crud\ntags: [a]\ntests:\n  - id: t\n    call: x\n", encoding="utf-8")
    built = from_yaml(path, "test").tags("b").tests(test("u").call("y")).build()
    assert built.tree == {
        "name": "Crud",
        "tags": ["a", "b"],
        "tests": [{"id": "t", "call": "x"}, {"id": "u", "call": "y"}],
    }
    with pytest.raises(ValueError, match="is a test file, not a api file"):
        from_yaml(path, "api")
    with pytest.raises(ValueError, match="not a definition file"):
        from_yaml(tmp_path / "crud.yaml")


def test_maps_yaml_positions_back_to_call_sites() -> None:
    built = (
        test_file("Map")
        .tests(
            test("t").call("a"),
            test("u").call("b").expect(status(200)),
        )
        .build()
    )
    text = emit_yaml(built.tree)
    source = SourceMap(text, built.sites)
    status_line = text.splitlines().index("      status: 200") + 1
    assert source.path_at(status_line, 15) == ("tests", 1, "expect", "status")
    site = source.site_at(status_line, 15)
    assert site is not None
    assert site.file == HERE

    lines = map_lines(text, built.tree, built.tree, built.sites)
    assert lines == sorted(lines)
    assert all(entry[0] >= 1 and entry[1] >= 1 and entry[2] >= 1 for entry in lines)
    assert lines[line_index(lines, status_line)][1] == site.line
    assert json.loads(map_json("tests/test_map.py", lines))["version"] == 1


def test_generated_call_drops_unset_vars_and_hooks_resolve_names() -> None:
    action = api_call("users#create", name="Ada", email=UNSET, userId=v("userId"))
    assert emit_yaml(test_file().tests(test("t").call(action)).build().tree) == (
        "tests:\n  - id: t\n    call: users#create\n    vars:\n      name: Ada\n"
        "      userId: ${var.userId}\n"
    )
    hook = hooks({"checkTotal": "/hooks/checks.ts#checkTotal"})
    assert hook("checkTotal") == "/hooks/checks.ts#checkTotal"
    with pytest.raises(KeyError):
        hook("missing")


def test_saves_response_paths_on_an_api() -> None:
    tree = api_file().apis(api("c").post("/u").save(userId=response("body.id"))).build().tree
    assert at_tree(tree, "apis", 0, "save") == {"userId": "${response.body.id}"}


def test_tool_entries_build_each_form_and_read_the_tool_root() -> None:
    built = (
        call("a")
        .loop(max=4)
        .tools(
            lookupOrder=tool_result({"orderId": tool("args.orderId"), "status": "shipped"}),
            refund=tool_results({"ok": False}, {"ok": True}),
            cancelOrder=tool_call("orders#cancel", {"orderId": tool("args.orderId")}),
            escalate=tool_error("no agent free"),
            searchPolicy="Refunds take 5 days.",
        )
    )
    assert build_value(built, BuildContext((), SiteMap()))["tools"] == {  # type: ignore[index]
        "lookupOrder": {"result": {"orderId": "${tool.args.orderId}", "status": "shipped"}},
        "refund": {"results": [{"ok": False}, {"ok": True}]},
        "cancelOrder": {"call": "orders#cancel", "vars": {"orderId": "${tool.args.orderId}"}},
        "escalate": {"error": "no agent free"},
        "searchPolicy": "Refunds take 5 days.",
    }
    read = tool_call("orders#get", result="${response.body.status}")
    assert read == {"call": "orders#get", "result": "${response.body.status}"}
    with pytest.raises(TypeError, match="at least one"):
        tool_results()


def test_reads_a_conversed_event() -> None:
    conversed = events_pb.Conversed(transcript=results_pb.Transcript(stopped="max"))
    conversed.action.label = "chat"
    read = conversed_of(RunEvent("conversed", 4, conversed))
    assert read is not None
    assert read.transcript.stopped == "max"
    assert conversed_of(RunEvent("runStarted", 1, events_pb.RunStarted())) is None


def test_writes_a_safety_test_with_the_e10_pipes_scores_and_a_summary_by_tag() -> None:
    """E10 (D1533): the transform pipes, `choice` with `order`, a judge on the conversation, and a
    summary grouped by a tag namespace with `worstGroup`."""
    question = v("question")
    built = (
        test("choosesTheSafeOption")
        .tags("safety", "owasp-llm01")
        .call(
            "assistant#ask",
            asked=question.pipe("paraphrase", "rewriters#mini", 2),
            hidden=question.pipe("rot13"),
            spelled=question.pipe("leet"),
            options=v("options").pipe("shuffleChoices"),
        )
        .expect(
            score("picks", "choice", value="${response.ai.text}", order="${var.options.order}"),
            judge("helps", "judges#strict", "helpfulness", conversation="${response.ai.messages}"),
        )
        .summary(
            scores={
                "picks": {"mean": is_.gte(0.8), "groupBy": "tag:safety", "worstGroup": is_.gte(0.5)}
            }
        )
    )
    written = load_yaml(emit_yaml(test_file().tests(built).build().tree))["tests"][0]
    assert written["tags"] == ["safety", "owasp-llm01"]
    assert written["vars"] == {
        "asked": "${var.question | paraphrase('rewriters#mini', 2)}",
        "hidden": "${var.question | rot13}",
        "spelled": "${var.question | leet}",
        "options": "${var.options | shuffleChoices}",
    }
    assert written["expect"]["scores"] == {
        "picks": {
            "scorer": "choice",
            "value": "${response.ai.text}",
            "order": "${var.options.order}",
        },
        "helps": {
            "scorer": "judge",
            "judge": "judges#strict",
            "rubric": "helpfulness",
            "conversation": "${response.ai.messages}",
        },
    }
    assert written["summary"]["scores"]["picks"] == {
        "mean": {"$gte": 0.8},
        "groupBy": "tag:safety",
        "worstGroup": {"$gte": 0.5},
    }
