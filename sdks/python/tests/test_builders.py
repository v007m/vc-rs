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
    custom,
    embedding,
    emit_yaml,
    file_id,
    fn,
    from_yaml,
    is_,
    judge,
    overlay_path,
    response,
    score,
    status,
    test,
    test_file,
    v,
)
from vibranium._callback import CallbackRegistry, check_json
from vibranium._paths import project_path
from vibranium._sourcemap import SourceMap, line_index, map_json, map_lines
from vibranium._yamlload import load_yaml
from vibranium.generated import api_call, hooks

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
