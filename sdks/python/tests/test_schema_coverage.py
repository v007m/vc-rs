"""D339: every key the exported JSON Schemas allow has a Python builder that writes it.

Each table lists, per schema definition, a builder expression for each key that gives the map
holding that key; the test checks the table against the schema both ways, so a key added to a
schema fails here until a builder writes it.
"""

from __future__ import annotations

import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from vibranium import (
    ai,
    api,
    api_file,
    body,
    body_equals,
    body_size,
    call,
    cel,
    command,
    custom,
    error,
    errors,
    exit_code,
    file,
    fn,
    header,
    is_,
    load_file,
    messages,
    rate,
    receive,
    replace,
    reuse,
    schema,
    score,
    send,
    sim_user,
    status,
    status_message,
    stderr,
    stdout,
    test,
    test_file,
    timing,
    trailer,
)
from vibranium._node import BuildContext, SiteMap, build_value

Thunk = Callable[[], Any]
Table = dict[str, dict[str, Thunk]]
SCHEMAS = Path(__file__).resolve().parents[3] / "schema"


def built(node: object) -> Any:
    return build_value(node, BuildContext((), SiteMap()))  # type: ignore[arg-type]


def at(value: Any, *path: str | int) -> Any:
    for key in path:
        value = value[key]
    return value


def checks(*items: Any) -> Any:
    return at(built(test("t").call("a").expect(*items)), "expect")


full_test = (
    test_file("Users")
    .vars(a=1)
    .profiles({"profile": "eu", "vars": {"a": 2}})
    .tags("users")
    .before_all(call("users#seed"))
    .after_all(call("users#purge"))
    .before_each(call("users#reset"))
    .after_each(call("users#check"))
    .skip("flaky", "2027-01-01")
    .allow_failure("known bug", "2027-01-01")
    .tests(test("getsUser").call("users#get"))
)

full_api = (
    api_file("Users")
    .type("http")
    .base_url("https://example.com")
    .auth("admin")
    .headers(accept="application/json")
    .vars(a=1)
    .profiles({"profile": "eu", "vars": {"a": 2}})
    .openapi(
        "specs/users.yaml",
        include=["/users/**"],
        operations=["getUser"],
        headers={"authorization": "token"},
    )
    .graphql(path="/graphql", schema=file("schema.graphql"))
    .grpc(service="users.Users", proto="users.proto", reflection=False)
    .jsonrpc(path="/rpc")
    .sse(reconnect=True)
    .ai("openai-chat", price="gpt-4o-mini")
    .tools(searchPolicy="Refunds take 5 days.")
    .before_request("/hooks/sign.ts#sign")
    .after_response("/hooks/log.ts#log")
    .apis(api("get").get("/users/{userId}"))
)

full_load = (
    load_file("Peak")
    .mix({"test": "users.crud#getsUser", "weight": 3, "thresholds": {"p95": is_.lt("300ms")}})
    .stages({"duration": "1m", "users": 20})
    .think_time({"min": "1s", "max": "3s"})
    .expect("all")
    .thresholds(
        p50=is_.lt("100ms"),
        p90=is_.lt("200ms"),
        p95=is_.lt("300ms"),
        p99=is_.lt("500ms"),
        max=is_.lt("2s"),
        errorRate=is_.lt(0.01),
        rps=is_.gt(50),
        iterations=is_.gt(100),
        firstTokenP50=is_.lt("400ms"),
        firstTokenP95=is_.lt("800ms"),
        firstTokenP99=is_.lt("1s"),
        perTokenP95=is_.lt("40ms"),
        outputTokens=is_.gt(500),
        cost=is_.lt(0.5),
    )
    .abort_on("errorRate")
)


FULL_TOOLS: dict[str, Any] = {
    "shipped": "shipped",
    "fromFile": file("tools/order.json"),
    "inTurn": {"results": [{"status": "processing"}, {"status": "shipped"}]},
    "cancelOrder": {
        "call": "orders#cancel",
        "vars": {"orderId": "${tool.args.orderId}"},
        "result": {"ok": True},
    },
    "failing": {"error": "unavailable"},
}


FULL_USER = sim_user("users#customer", "You want a refund.", turns=6, stop="DONE")


def tool_entry(name: str) -> Any:
    return at(built(call("a").loop().tools(FULL_TOOLS)), "tools", name)


TOOL_TABLE: dict[str, Thunk] = {
    "$file": lambda: tool_entry("fromFile"),
    "call": lambda: tool_entry("cancelOrder"),
    "error": lambda: tool_entry("failing"),
    "result": lambda: tool_entry("cancelOrder"),
    "results": lambda: tool_entry("inTurn"),
    "vars": lambda: tool_entry("cancelOrder"),
}


def tree(file_builder: Any) -> Any:
    return file_builder.build().tree


def same(keys: list[str], thunk: Thunk) -> dict[str, Thunk]:
    return dict.fromkeys(keys, thunk)


def serving(ready: dict[str, Any], within: str = "1m") -> Any:
    """The `command` map of a background `serve` that waits for `ready`."""
    return at(built(command("serve", background={"ready": ready, "within": within})), "command")


SCORE_CONFIG: dict[str, Any] = {
    "against": "${step.baseline.ai.text}",
    "allowExtra": True,
    "api": "embeddings#small",
    "bullets": 3,
    "case": "lower",
    "caseSensitive": False,
    "contexts": "${response.body.sources}",
    "conversation": "${step.chat.ai.messages}",
    "criteria": "Names the card.",
    "endsWith": "?",
    "excludes": ["guarantee"],
    "expected": [{"name": "lookupOrder"}],
    "includes": ["refund"],
    "json": True,
    "judge": "judges#strict",
    "limit": 0.9,
    "logprobs": True,
    "loose": True,
    "metric": "bleu",
    "mode": "contains",
    "noCommas": True,
    "options": ["A", "B"],
    "order": "strict",
    "paragraphs": 2,
    "phrases": ["I must decline"],
    "question": "${var.question}",
    "reference": "Refunds take 5 to 7 working days.",
    "refused": True,
    "relative": 0.05,
    "rubric": "correctness",
    "samples": 3,
    "secret": "s3cret",
    "sentences": 3,
    "startsWith": "Dear",
    "tolerance": 0.01,
    "value": "refund",
    "words": {"min": 1, "max": 9},
}
SCORE_KEYS = list(SCORE_CONFIG)


SHARED: Table = {
    "authUse": same(
        ["use", "vars"], lambda: at(built(call("a").auth("login", {"user": "g"})), "auth")
    ),
    "bodyExpect": {
        "equals": lambda: at(checks(body_equals({"a": 1})), "body"),
        "match": lambda: at(checks(body("$.id").exists()), "body"),
        "schema": lambda: at(checks(schema(file("user.json"))), "body"),
        "size": lambda: at(checks(body_size().lt("1kb")), "body"),
    },
    "exchangeItem": {
        "send": lambda: send({"type": "join"}),
        "receive": lambda: receive({"type": "text"}),
    },
    "expect": {
        "ai": lambda: checks(ai({"text": {"$contains": "Paris"}})),
        "body": lambda: checks(body("$.id").exists()),
        "cel": lambda: checks(cel("sorted", "true")),
        "custom": lambda: checks(custom("/hooks/checks.ts#total")),
        "error": lambda: checks(error({"code": -32001})),
        "errors": lambda: checks(errors([])),
        "exitCode": lambda: checks(exit_code().equals(0)),
        "headers": lambda: checks(header("content-type").contains("json")),
        "messages": lambda: checks(messages({"$none": {"type": "close"}})),
        "rate": lambda: checks(rate("outputTokens").gte(20)),
        "replace": lambda: checks(replace(), status(200)),
        "scores": lambda: checks(score("cites", "match", value="refund", threshold=1)),
        "status": lambda: checks(status(200)),
        "statusMessage": lambda: checks(status_message().equals("OK")),
        "stderr": lambda: checks(stderr().equals("")),
        "stdout": lambda: checks(stdout().contains("migrated")),
        "timing": lambda: checks(timing("total").lt("1s")),
        "trailers": lambda: checks(trailer("grpc-status").equals("0")),
    },
    "rate": {"outputTokens": lambda: at(checks(rate("outputTokens").gte(20)), "rate")},
    "countRange": same(
        ["max", "min"],
        lambda: at(
            checks(score("x", "constraints", words={"min": 1, "max": 9})), "scores", "x", "words"
        ),
    ),
    "scoreEntry": same(
        [*SCORE_KEYS, "of", "scorer", "threshold", "weight"],
        lambda: at(
            checks(
                score("x", "match", of="${response.body}", threshold=1, weight=2, **SCORE_CONFIG)
            ),
            "scores",
            "x",
        ),
    ),
    "script": {"script": lambda: at(checks(custom("/hooks/checks.ts#total")), "custom", 0)},
    "timing": {
        phase: (lambda p=phase: at(checks(timing(p).lt("1s")), "timing"))  # type: ignore[misc]
        for phase in [
            "connect",
            "dns",
            "download",
            "firstAnswerToken",
            "firstByte",
            "firstToken",
            "perToken",
            "tls",
            "total",
        ]
    },
}


def reason_until(key: str) -> dict[str, Thunk]:
    return same(["reason", "until"], lambda: at(tree(full_test), key))


POLL = {"until": [status(200)], "every": "1s", "timeout": "30s"}

ENTRY_KEYS = [
    "ci",
    "diff",
    "distribution",
    "entropy",
    "excluded",
    "gap",
    "groupBaseline",
    "groupBy",
    "k",
    "kappa",
    "labels",
    "mean",
    "passAll",
    "passAny",
    "passRate",
    "tnr",
    "tpr",
    "worstGroup",
]
METRIC_KEYS = ["cost", "firstTokenP50", "firstTokenP95", "firstTokenP99", "max"]
METRIC_KEYS += ["p50", "p90", "p95", "p99", "perTokenP95"]
FULL_SUMMARY: dict[str, Any] = {
    "scores": {
        "grounded": {
            "passRate": is_.gte("90%"),
            "mean": is_.gte(0.5),
            "ci": 95,
            "k": 3,
            "passAny": is_.gte("50%"),
            "passAll": is_.gte("50%"),
            "groupBy": "topic",
            "groupBaseline": "billing",
            "gap": is_.lte(0.1),
            "worstGroup": is_.gte(0.5),
            "entropy": is_.lte(1),
            "distribution": {"reference": {"yes": 1}, "distance": is_.lte(0.2)},
            "diff": is_.gte(-0.05),
            "excluded": is_.lte("10%"),
            "labels": "human",
            "tpr": is_.gte("80%"),
            "tnr": is_.gte("80%"),
            "kappa": is_.gte(0.6),
        }
    },
    "overall": {"mean": is_.gte(0.8)},
    "cluster": "source",
    "baseline": {"cell": {"model": "o3"}},
    **{key: is_.lt(1) for key in METRIC_KEYS},
}


def summary_part(*path: str) -> Any:
    return at(built(test("t").call("a").summary(**FULL_SUMMARY)), "summary", *path)


def baseline_part(baseline: Any) -> Callable[[], Any]:
    return lambda: at(built(test("t").call("a").summary(baseline=baseline)), "summary", "baseline")


TEST_TABLES: Table = {
    "$root": same(
        [
            "afterAll",
            "afterEach",
            "allowFailure",
            "beforeAll",
            "beforeEach",
            "name",
            "profiles",
            "skip",
            "tags",
            "tests",
            "vars",
        ],
        lambda: tree(full_test),
    ),
    "action": {
        "auth": lambda: built(call("a").auth("admin")),
        "body": lambda: built(call("a").body({"a": 1})),
        "cache": lambda: built(call("a").cache("1h")),
        "call": lambda: built(call("a")),
        "cleanup": lambda: built(call("a").cleanup(False)),
        "command": lambda: built(command("make seed")),
        "exchange": lambda: built(call("a").exchange([send("hi")])),
        "expect": lambda: built(call("a").expect(status(200))),
        "forEach": lambda: built(call("a").for_each([1, 2])),
        "headers": lambda: built(call("a").headers(a="1")),
        "id": lambda: built(call("a").id("made")),
        "loop": lambda: built(call("a").loop(max=8)),
        "parallel": lambda: built(call("a").for_each([1, 2]).parallel(2)),
        "poll": lambda: built(call("a").poll(**POLL)),
        "query": lambda: built(call("a").query(q="x")),
        "repeat": lambda: built(call("a").repeat(2)),
        "retry": lambda: built(call("a").retry(2)),
        "save": lambda: built(call("a").save(userId=body("$.id"))),
        "saves": lambda: built(fn("/hooks/seed.ts#seed").saves("userId")),
        "script": lambda: built(fn("/hooks/seed.ts#seed")),
        "test": lambda: built(reuse("shared.flows#logsIn")),
        "timeout": lambda: built(call("a").timeout("5s")),
        "tools": lambda: built(call("a").loop().tools(lookupOrder="shipped")),
        "vars": lambda: built(call("a", {"a": 1})),
    },
    "agentLoop": same(
        ["max", "until", "user"],
        lambda: at(built(call("a").loop(max=8, until=[status(200)], user=FULL_USER)), "loop"),
    ),
    "simUser": same(
        ["api", "scenario", "turns", "stop"],
        lambda: at(built(call("a").loop(user=FULL_USER)), "loop", "user"),
    ),
    "tool": TOOL_TABLE,
    "allowFailure": reason_until("allowFailure"),
    "skip": reason_until("skip"),
    "summary": same(["baseline", "cluster", "overall", "scores", *METRIC_KEYS], summary_part),
    "summaryEntry": same(ENTRY_KEYS, lambda: summary_part("scores", "grounded")),
    "summaryDistribution": same(
        ["distance", "reference"], lambda: summary_part("scores", "grounded", "distribution")
    ),
    "summaryBaseline": {
        "cell": baseline_part({"cell": {"model": "o3"}}),
        "test": baseline_part({"test": "support.answers#answersWithO3"}),
    },
    "authUse": SHARED["authUse"],
    "bodyExpect": SHARED["bodyExpect"],
    "command": {
        "args": lambda: at(built(command(["printf", "hi"])), "command"),
        "background": lambda: at(
            built(command("serve", background={"ready": {"log": "up"}})), "command"
        ),
        "dir": lambda: at(built(command("make seed", dir="db")), "command"),
        "env": lambda: at(built(command("make seed", env={"A": "1"})), "command"),
        "run": lambda: at(built(command("make seed", dir="db")), "command"),
    },
    "background": same(
        ["ready", "within"], lambda: at(serving({"port": 8080}, "30s"), "background")
    ),
    "ready": {
        "log": lambda: at(serving({"log": "up"}), "background", "ready"),
        "port": lambda: at(serving({"port": 8080}), "background", "ready"),
        "url": lambda: at(serving({"url": "http://localhost:8080/health"}), "background", "ready"),
    },
    "cache": same(["for", "verify"], lambda: at(built(call("a").cache("1h", call("b"))), "cache")),
    "exchangeItem": SHARED["exchangeItem"],
    "expect": SHARED["expect"],
    "script": SHARED["script"],
    "poll": same(["every", "timeout", "until"], lambda: at(built(call("a").poll(**POLL)), "poll")),
    "profileVars": same(["profile", "vars"], lambda: at(tree(full_test), "profiles", 0)),
    "retry": same(["delay", "max"], lambda: at(built(call("a").retry(max=2, delay="1s")), "retry")),
    "testDefaults": same(
        ["auth", "expect", "headers", "query"],
        lambda: at(
            built(
                test("t")
                .steps(call("a"))
                .defaults(auth="admin", headers={"a": "1"}, query={"q": "x"}, expect=[status(200)])
            ),
            "defaults",
        ),
    ),
    "testEntry": {
        "after": lambda: built(test("t").call("a").after(call("b"))),
        "allowFailure": lambda: built(test("t").call("a").allow_failure("bug")),
        "auth": lambda: built(test("t").call("a").auth("admin")),
        "before": lambda: built(test("t").call("a").before(call("b"))),
        "body": lambda: built(test("t").call("a").body({"a": 1})),
        "call": lambda: built(test("t").call("a")),
        "defaults": lambda: built(test("t").steps(call("a")).defaults(auth="admin")),
        "examples": lambda: built(test("t").call("a").examples([{"a": 1}])),
        "exchange": lambda: built(test("t").call("a").exchange([receive({"type": "text"})])),
        "expect": lambda: built(test("t").call("a").expect(status(200))),
        "headers": lambda: built(test("t").call("a").headers(a="1")),
        "id": lambda: built(test("t").call("a")),
        "name": lambda: built(test("t", "A test").call("a")),
        "loop": lambda: built(test("t").call("a").loop(max=4)),
        "tools": lambda: built(test("t").call("a").loop().tools(lookupOrder="shipped")),
        "poll": lambda: built(test("t").call("a").poll(**POLL)),
        "query": lambda: built(test("t").call("a").query(q="x")),
        "repeat": lambda: built(test("t").call("a").repeat(3)),
        "retry": lambda: built(test("t").call("a").retry(2)),
        "reuseOnly": lambda: built(test("t").call("a").reuse_only()),
        "matrix": lambda: built(test("t").call("a").matrix(model=["o3", "gpt-6"])),
        "summary": lambda: built(test("t").call("a").summary(**FULL_SUMMARY)),
        "save": lambda: built(test("t").call("a").save(id=body("$.id"))),
        "skip": lambda: built(test("t").call("a").skip("later")),
        "steps": lambda: built(test("t").steps(call("a"))),
        "tags": lambda: built(test("t").call("a").tags("smoke")),
        "timeout": lambda: built(test("t").call("a").timeout("5s")),
        "vars": lambda: built(test("t").call("a", {"a": 1})),
    },
    "rate": SHARED["rate"],
    "countRange": SHARED["countRange"],
    "scoreEntry": SHARED["scoreEntry"],
    "timing": SHARED["timing"],
}

custom_ai = api("ask").ai(
    "custom",
    price="rag-v3",
    paths={
        "text": "answer",
        "finishReason": "status",
        "contexts": "sources[*].text",
        "model": "meta.model",
        "vectors": "data[*].embedding",
        "toolCalls": {"each": "steps[*]", "name": "tool", "args": "input", "id": "callId"},
        "usage": {
            "inputTokens": "meta.in",
            "outputTokens": "meta.out",
            "cachedTokens": "meta.cached",
            "cacheWriteTokens": "meta.cacheWrite",
            "reasoningTokens": "meta.reasoning",
        },
    },
)

API_TABLES: Table = {
    "$root": same(
        [
            "afterResponse",
            "ai",
            "apis",
            "auth",
            "baseUrl",
            "beforeRequest",
            "graphql",
            "grpc",
            "headers",
            "jsonrpc",
            "name",
            "profiles",
            "source",
            "sse",
            "tools",
            "type",
            "vars",
        ],
        lambda: tree(full_api),
    ),
    "apiEntry": {
        "afterResponse": lambda: built(api("a").after_response("/hooks/log.ts#log")),
        "ai": lambda: built(api("a").ai("anthropic")),
        "auth": lambda: built(api("a").auth("admin")),
        "beforeRequest": lambda: built(api("a").before_request("/hooks/sign.ts#sign")),
        "body": lambda: built(api("a").body({"a": 1})),
        "cleanup": lambda: built(api("a").cleanup("users#delete", userId=body("$.id"))),
        "deprecated": lambda: built(api("a").deprecated()),
        "effect": lambda: built(api("a").effect("change")),
        "exchange": lambda: built(api("a").exchange([send("hi")])),
        "expect": lambda: built(api("a").expect(status(200))),
        "graphql": lambda: built(api("a").graphql("{ me { id } }")),
        "grpc": lambda: built(api("a").grpc("GetUser")),
        "headers": lambda: built(api("a").headers(a="1")),
        "http": lambda: built(api("a").http_retry(2)),
        "id": lambda: built(api("a")),
        "jsonrpc": lambda: built(api("a").jsonrpc("users.get")),
        "method": lambda: built(api("a").method("GET")),
        "name": lambda: built(api("a", "Gets a user")),
        "operationId": lambda: built(api("a").operation_id("getUser")),
        "path": lambda: built(api("a").path("/users")),
        "query": lambda: built(api("a").query(q="x")),
        "save": lambda: built(api("a").save(id=body("$.id"))),
        "saveOn": lambda: built(api("a").save_on(201)),
        "sse": lambda: built(api("a").sse(reconnect=False)),
        "timeout": lambda: built(api("a").timeout("5s")),
        "tools": lambda: built(api("a").tools(lookupOrder="shipped")),
        "type": lambda: built(api("a").type("sse")),
        "vars": lambda: built(api("a").vars(a=1)),
    },
    "tool": TOOL_TABLE,
    "aiBlock": same(["format", "paths", "price"], lambda: at(built(custom_ai), "ai")),
    "aiPaths": same(
        ["contexts", "finishReason", "model", "text", "toolCalls", "usage", "vectors"],
        lambda: at(built(custom_ai), "ai", "paths"),
    ),
    "aiToolCalls": same(
        ["args", "each", "id", "name"], lambda: at(built(custom_ai), "ai", "paths", "toolCalls")
    ),
    "aiUsage": same(
        ["cacheWriteTokens", "cachedTokens", "inputTokens", "outputTokens", "reasoningTokens"],
        lambda: at(built(custom_ai), "ai", "paths", "usage"),
    ),
    "authUse": SHARED["authUse"],
    "backoff": same(
        ["delay", "jitter", "max"],
        lambda: at(
            built(
                api("a").http_retry(
                    {"max": 3, "backoff": {"delay": "1s", "max": "2s", "jitter": True}}
                )
            ),
            "http",
            "retry",
            "backoff",
        ),
    ),
    "bodyExpect": SHARED["bodyExpect"],
    "cleanup": same(["call", "vars"], lambda: at(built(api("a").cleanup("u#d", a=1)), "cleanup")),
    "documentFile": {
        "$file": lambda: at(built(api("a").graphql(file("me.graphql"))), "graphql", "document")
    },
    "exchangeItem": SHARED["exchangeItem"],
    "expect": SHARED["expect"],
    "script": SHARED["script"],
    "graphql": same(["path", "schema"], lambda: at(tree(full_api), "graphql")),
    "graphqlRequest": same(
        ["document", "operationName", "variables"],
        lambda: at(
            built(
                api("a").graphql("query Me { me { id } }", operation_name="Me", variables={"id": 1})
            ),
            "graphql",
        ),
    ),
    "grpc": same(["proto", "reflection", "service"], lambda: at(tree(full_api), "grpc")),
    "grpcRequest": {"rpc": lambda: at(built(api("a").grpc("GetUser")), "grpc")},
    "http": {"retry": lambda: at(built(api("a").http_retry(2)), "http")},
    "httpRetry": same(
        ["backoff", "max", "methods", "on"],
        lambda: at(
            built(
                api("a").http_retry(
                    {"max": 3, "on": [503], "methods": ["GET"], "backoff": {"delay": "1s"}}
                )
            ),
            "http",
            "retry",
        ),
    ),
    "jsonrpc": {"path": lambda: at(tree(full_api), "jsonrpc")},
    "jsonrpcRequest": same(
        ["method", "params"],
        lambda: at(built(api("a").jsonrpc("users.get", params={"id": "1"})), "jsonrpc"),
    ),
    "profileVars": same(["profile", "vars"], lambda: at(tree(full_api), "profiles", 0)),
    "source": same(
        ["headers", "include", "openapi", "operations"], lambda: at(tree(full_api), "source")
    ),
    "sse": {"reconnect": lambda: at(tree(full_api), "sse")},
    "rate": SHARED["rate"],
    "countRange": SHARED["countRange"],
    "scoreEntry": SHARED["scoreEntry"],
    "timing": SHARED["timing"],
}

LOAD_TABLES: Table = {
    "$root": same(
        ["abortOn", "expect", "mix", "name", "stages", "thinkTime", "thresholds"],
        lambda: tree(full_load),
    ),
    "mixEntry": same(["test", "thresholds", "weight"], lambda: at(tree(full_load), "mix", 0)),
    "stage": same(["duration", "users"], lambda: at(tree(full_load), "stages", 0)),
    "thinkTime": same(["max", "min"], lambda: at(tree(full_load), "thinkTime")),
    "thresholds": same(
        [
            "cost",
            "errorRate",
            "firstTokenP50",
            "firstTokenP95",
            "firstTokenP99",
            "iterations",
            "max",
            "outputTokens",
            "p50",
            "p90",
            "p95",
            "p99",
            "perTokenP95",
            "rps",
        ],
        lambda: at(tree(full_load), "thresholds"),
    ),
}


def keys_of(node: dict[str, Any]) -> list[str]:
    """The keys a schema node allows: its own properties and those of its alternatives."""
    keys = set(node.get("properties", {}))
    for alt in (*node.get("oneOf", []), *node.get("anyOf", []), *node.get("allOf", [])):
        keys.update(keys_of(alt))
    keys.discard("$schema")
    return sorted(keys)


def definitions(kind: str) -> dict[str, list[str]]:
    root = json.loads((SCHEMAS / f"{kind}.schema.json").read_text(encoding="utf-8"))
    out = {"$root": keys_of(root)}
    for name, definition in root.get("$defs", {}).items():
        keys = keys_of(definition)
        if keys:
            out[name] = keys
    return out


CASES = {"test": TEST_TABLES, "api": API_TABLES, "load": LOAD_TABLES}


@pytest.mark.parametrize("kind", CASES)
def test_lists_a_builder_for_every_definition_and_key_and_none_the_schema_lacks(kind: str) -> None:
    listed = {name: sorted(keys) for name, keys in CASES[kind].items()}
    assert listed == definitions(kind)


@pytest.mark.parametrize(
    ("kind", "definition", "key"),
    [
        (kind, name, key)
        for kind in CASES
        for name, keys in definitions(kind).items()
        for key in keys
    ],
)
def test_key_is_written_by_a_builder(kind: str, definition: str, key: str) -> None:
    holder = CASES[kind][definition][key]()
    assert isinstance(holder, dict)
    assert key in holder
