"""A stand-in for `vc sdk serve`: JSON-RPC over stdio with canned answers, steered by FAKE_VC_* vars.

FAKE_VC_MODE: exit, major, refuse, badinit, nullid, trickle, garbage, badframe, callback, norelease, runner.
Run selection IDs steer runs: hang, malformed, empty, fails, rejects, timeout.
In runner mode, plan and run read the tests of the overlay and of the `*.test.yaml` files on disk;
a word in a test's ID sets its status: Fails, Blocked, Skips, Flaky, Allowed, Lost (no result),
Hangs (30 s first); a test with an inline function fails with the error it raises.
"""

from __future__ import annotations

import base64
import json
import os
import re
import sys
import threading
import time
from pathlib import Path
from typing import Any

SUMMARY = {
    "test": "a.b#summarised",
    "status": "SUMMARY_STATUS_FAILED",
    "cells": [
        {
            "label": "",
            "entries": [{"label": "fits", "stats": [{"reducer": "passRate", "value": 0.5}]}],
            "gates": [{"target": "scores.fits.passRate", "verdict": "GATE_VERDICT_FAIL"}],
        }
    ],
}
"""The summary a run of `summarised` reduces: one cell whose gate failed."""

CONVERSED = {
    "action": {"index": 3, "label": "chat"},
    "owner": {"label": "a.b#asks", "instance": 0},
    "transcript": {
        "stopped": "answered",
        "elapsedMs": "40",
        "opening": "where is 4411",
        "turns": [
            {
                "text": "",
                "finishReason": "tool_calls",
                "tools": [{"name": "lookupOrder", "args": '{"q":"4411"}', "result": '"shipped"'}],
            },
            {"text": "done: shipped", "finishReason": "stop"},
        ],
    },
}
"""The conversation a run of `looped` reports: `lookupOrder`, then the answer."""

MODE = os.environ.get("FAKE_VC_MODE", "")
MOST_PINNED = 64
MOST_CALLS = 64
CALLBACK = re.compile(r"callback:([A-Za-z0-9_.-]+)")

_out = sys.stdout.buffer
_write_lock = threading.Lock()
_state_lock = threading.Lock()
programs: dict[str, bool] = {}
overlays: dict[str, dict[str, str]] = {}
hanging: dict[str, Any] = {}
awaiting: dict[str, tuple[threading.Event, list[Any]]] = {}
counters = {"program": 0, "callback": 0, "refusals": 0, "running": 0}
busy_left = [int(os.environ.get("FAKE_VC_BUSY", "0"))]
initialized = [False]


class RefusalError(Exception):
    def __init__(self, error: dict[str, Any]) -> None:
        super().__init__(error.get("message"))
        self.error = error


def log(entry: dict[str, Any]) -> None:
    path = os.environ.get("FAKE_VC_LOG_FILE")
    if path:
        with open(path, "a", encoding="utf-8") as out:
            out.write(json.dumps(entry) + "\n")


def engine_error(code: str, message: str) -> RefusalError:
    return RefusalError({"code": -32000, "message": message, "data": {"code": code}})


def send(message: dict[str, Any]) -> None:
    body = json.dumps({"jsonrpc": "2.0", **message}).encode()
    frame = f"Content-Length: {len(body)}\r\n\r\n".encode() + body
    with _write_lock:
        if MODE == "trickle":
            for byte in frame:
                _out.write(bytes([byte]))
                _out.flush()
        else:
            _out.write(frame)
            _out.flush()


def known(handle: str) -> None:
    if handle not in programs:
        raise engine_error("not_found", f"this session holds no program `{handle}`")


def keep(pin: bool) -> str:
    with _state_lock:
        for handle, pinned in list(programs.items()):
            if not pinned:
                del programs[handle]
        if pin and len(programs) >= MOST_PINNED:
            raise engine_error(
                "resource_exhausted", f"the session holds {MOST_PINNED} pinned programs"
            )
        counters["program"] += 1
        handle = f"p{counters['program']}"
        programs[handle] = pin
        return handle


def span(file: str, line: int, column: int, width: int | None = None) -> dict[str, Any]:
    out: dict[str, Any] = {"file": file, "startLine": line, "startColumn": column}
    if width is not None:
        out.update(endLine=line, endColumn=column + width)
    return out


def broken(file: str, index: int, at: int) -> dict[str, Any]:
    return {
        "code": "V2001",
        "severity": "SEVERITY_ERROR",
        "message": "unknown api BROKEN",
        "primary": {"span": span(file, index + 1, at + 1, 6), "text": "no api has this ID"},
        "secondary": [
            {"span": span("services/users/users.api.yaml", 4, 3), "text": "apis are here"}
        ],
        "notes": ["IDs are case-sensitive"],
        "help": ["call an api that exists"],
        "fixes": [
            {
                "title": "use users#get",
                "certain": True,
                "edits": [{"file": file, "start": 1, "end": 2, "newText": "users#get"}],
            }
        ],
    }


def diagnostics_for(overlay: dict[str, str]) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for file, text in overlay.items():
        lines = text.split("\n")
        out += [
            broken(file, i, line.index("BROKEN"))
            for i, line in enumerate(lines)
            if "BROKEN" in line
        ]
        only = next((i for i, line in enumerate(lines) if "CHECKONLY" in line), -1)
        if only >= 0:
            at = lines[only].index("CHECKONLY")
            out.append(
                {
                    "code": "V2003",
                    "severity": "SEVERITY_ERROR",
                    "message": "a schedule selects no test",
                    "primary": {"span": span(file, only + 1, at + 1, 9)},
                }
            )
        if "WARN" in text:
            out.append(
                {
                    "code": "V4001",
                    "severity": "SEVERITY_WARNING",
                    "message": "a convention",
                    "primary": {"span": span(file, 1, 1)},
                }
            )
    return out


def callback_ids(text: str) -> list[str]:
    return CALLBACK.findall(text)


def file_id_of(path: str) -> str:
    rest = re.sub(r"^(?:\.vibranium/build/py/)?(?:services/)?", "", path)
    return re.sub(r"\.test\.yaml$", "", rest).replace("/", ".")


def cut_file(path: str, text: str, runner_only: list[dict[str, Any]]) -> str | None:
    if "callback:" not in text:
        return text
    import yaml  # noqa: PLC0415 - only the echo export needs it; startup stays fast

    from vibranium import emit_yaml  # noqa: PLC0415

    tree = yaml.safe_load(text)
    tests = tree.get("tests") if isinstance(tree, dict) else None
    if not path.endswith(".test.yaml") or not isinstance(tests, list):
        runner_only.append({"path": path, "test": "", "callbacks": callback_ids(text)})
        return None
    kept = []
    for item in tests:
        found = callback_ids(json.dumps(item))
        if not found:
            kept.append(item)
            continue
        runner_only.append(
            {"path": path, "test": f"{file_id_of(path)}#{item['id']}", "callbacks": found}
        )
    if kept:
        return emit_yaml({**tree, "tests": kept})
    runner_only.append({"path": path, "test": "", "callbacks": []})
    return None


def echo_export(overlay: dict[str, str]) -> dict[str, Any]:
    files: dict[str, str] = {}
    runner_only: list[dict[str, Any]] = []
    for path, text in overlay.items():
        kept = cut_file(path, text, runner_only)
        if kept is not None:
            files[path] = kept
    return {"files": files, "runnerOnly": runner_only}


def compile_(params: dict[str, Any]) -> dict[str, Any]:
    overlay = params.get("overlay") or {}
    diagnostics = diagnostics_for(overlay)
    failed = any(d["severity"] == "SEVERITY_ERROR" and d["code"] != "V2003" for d in diagnostics)
    program = "" if failed else keep(params.get("pin") is True)
    if program:
        overlays[program] = overlay
    return {"program": program, "diagnostics": diagnostics, "checked": len(overlay), "notices": []}


def release(params: dict[str, Any]) -> dict[str, Any]:
    log({"released": params.get("program")})
    if MODE == "norelease":
        raise engine_error("internal", "release failed")
    known(params["program"])
    with _state_lock:
        programs.pop(params["program"], None)
    return {}


def export(params: dict[str, Any]) -> dict[str, Any]:
    known(params["program"])
    if os.environ.get("FAKE_VC_EXPORT") == "echo":
        return echo_export(overlays.get(params["program"], {}))
    return {"files": {"services/x.test.yaml": f"program {params['program']}\n"}}


def call(params: dict[str, Any]) -> dict[str, Any]:
    fails = params.get("api") == "users#fails"
    response = {"status": 201, "headers": {}, "body": {"id": "u1"}, "timing": {"total": 1}}
    return {
        "exit": 1 if fails else 0,
        "text": f"called {params.get('api')} with {json.dumps(params, separators=(',', ':'))}",
        "responseJson": "not json" if fails else json.dumps(response),
        "saved": [{"name": "userId", "from": "users#create", "value": "u1"}],
        "notices": ["a notice"],
        "checks": [],
    }


def cancel(params: dict[str, Any]) -> dict[str, Any]:
    log({"cancel": params})
    finish = hanging.pop(params.get("run"), None)
    if finish is None:
        raise engine_error("not_found", f"no run `{params.get('run')}` is running")
    threading.Timer(0.001, finish).start()
    refusal = os.environ.get("FAKE_VC_CANCEL_ERROR")
    if refusal:
        raise engine_error(refusal, f"cancel refused: {refusal}")
    return {}


def get_run(params: dict[str, Any]) -> dict[str, Any]:
    if params.get("id") == "404":
        raise RefusalError({"code": -32000, "message": "no run 404", "data": {"code": "not_found"}})
    return {}


def plan(params: dict[str, Any]) -> dict[str, Any]:
    if params.get("program"):
        known(params["program"])
    if MODE == "runner":
        return runner_plan(params)
    planned = [
        {"instance": 1, "test": "users.ok#ok", "label": "ok"},
        {
            "instance": 2,
            "test": "users.ok#rows",
            "label": "rows [1]",
            "exampleRow": 1,
            "repeatIndex": 1,
        },
    ]
    line = json.dumps(params, separators=(",", ":"))
    return {
        "line": line,
        "tree": "ok\nrows [1]\n",
        "instances": 2,
        "notices": ["a notice"],
        "planned": planned,
    }


def runner_files(program: str) -> dict[str, str]:
    files = dict(overlays.get(program, {}))
    for found in sorted(Path.cwd().rglob("*.test.yaml")):
        rel = found.relative_to(Path.cwd())
        if not any(part.startswith(".") for part in rel.parts) and rel.as_posix() not in files:
            files[rel.as_posix()] = found.read_text(encoding="utf-8")
    return files


def label_of(test: str, row: int | None, repeat: int) -> str:
    marks = ([f"row {row + 1}"] if row is not None else []) + (
        [f"repeat {repeat + 1}"] if repeat else []
    )
    return f"{test} [{', '.join(marks)}]" if marks else test


def runner_instances(program: str) -> list[dict[str, Any]]:
    import yaml  # noqa: PLC0415 - only runner mode reads YAML

    out: list[dict[str, Any]] = []
    for path, text in runner_files(program).items():
        tree = yaml.safe_load(text) or {}
        for item in tree.get("tests") or []:
            test = f"{file_id_of(path)}#{item['id']}"
            rows = list(range(len(item.get("examples") or []))) or [None]
            ordinal = 0
            for row in rows:
                for repeat in range(int(item.get("repeat", 1))):
                    ordinal += 1
                    out.append(
                        {
                            "test": test,
                            "row": row,
                            "repeat": repeat,
                            "ordinal": ordinal,
                            "path": path,
                            "text": text,
                            "item": item,
                        }
                    )
    return out


def planned_of(n: int, found: dict[str, Any]) -> dict[str, Any]:
    entry: dict[str, Any] = {
        "instance": n,
        "test": found["test"],
        "label": label_of(found["test"], found["row"], found["repeat"]),
        "repeatIndex": found["repeat"],
    }
    if found["row"] is not None:
        entry["exampleRow"] = found["row"]
    return entry


def runner_plan(params: dict[str, Any]) -> dict[str, Any]:
    found = runner_instances(params.get("program", ""))
    log({"planned": params.get("selection") or {}, "argv": sys.argv[1:]})
    planned = [planned_of(n, item) for n, item in enumerate(found, 1)]
    return {"line": "", "tree": "", "instances": len(planned), "notices": [], "planned": planned}


def chosen(found: dict[str, Any], ids: list[str]) -> bool:
    test = found["test"]
    owner = test.partition("#")[0]
    return not ids or owner in ids or test in ids or f"{test}:{found['ordinal']}" in ids


def invoke(name: str) -> dict[str, Any]:
    with _state_lock:
        counters["callback"] += 1
        request = f"vc:{counters['callback']}"
    done, slot = threading.Event(), []
    awaiting[request] = (done, slot)
    params = {"id": name, "input": {"vars": {}}}
    send({"id": request, "method": "callback.invoke", "params": params})
    done.wait()
    return slot[0]  # type: ignore[no-any-return]


def failing_check(found: dict[str, Any]) -> dict[str, Any]:
    lines = found["text"].split("\n")
    line = next((n for n, text in enumerate(lines, 1) if f"id: {found['item']['id']}" in text), 1)
    return {
        "kind": "CHECK_KIND_STATUS",
        "origin": "expect",
        "span": span(found["path"], line, 5),
        "passed": False,
        "expected": "200",
        "actual": "500",
        "diff": "- 200\n+ 500",
    }


def exchange() -> dict[str, Any]:
    return {
        "action": "call",
        "method": "GET",
        "url": "http://api.test/users/1",
        "status": 500,
        "requestHeaders": [{"name": "authorization", "value": "[redacted]"}],
        "responseHeaders": [{"name": "content-type", "value": "application/json"}],
        "responseBody": base64.b64encode(b'{"error":"boom"}').decode(),
    }


def outcome(found: dict[str, Any]) -> dict[str, Any] | None:
    name = found["item"]["id"]
    for callback in callback_ids(json.dumps(found["item"])):
        answer = invoke(callback)
        if "error" in answer:
            message = answer["error"].get("message", "")
            return {"status": "TEST_STATUS_FAILED", "failure": {"message": message}}
    if "Lost" in name:
        return None
    if "Hangs" in name:
        time.sleep(30)
    if "Fails" in name:
        return {
            "status": "TEST_STATUS_FAILED",
            "failure": {"message": "1 check failed", "code": "V5101", "action": "call"},
        }
    if "Blocked" in name:
        return {"status": "TEST_STATUS_BLOCKED", "blockedBy": "users.ok#ok"}
    if "Skips" in name:
        return {"status": "TEST_STATUS_SKIPPED", "skipReason": "not today"}
    statuses = {"Flaky": "TEST_STATUS_FLAKY", "Allowed": "TEST_STATUS_ALLOWED_FAILURE"}
    status = next((s for word, s in statuses.items() if word in name), "TEST_STATUS_PASSED")
    return {"status": status}


def runner_run(request_id: Any, params: dict[str, Any]) -> None:
    ids = (params.get("selection") or {}).get("ids") or []
    log({"selected": ids})
    event = event_sender(request_id, params)
    seq, passed = 0, True
    for n, found in enumerate(runner_instances(params.get("program", "")), 1):
        if not chosen(found, ids):
            continue
        result = outcome(found)
        if result is None:
            passed = False
            continue
        planned = planned_of(n, found)
        test = {"id": found["test"], "label": planned["label"], "repeatIndex": found["repeat"]}
        if found["row"] is not None:
            test["exampleRow"] = found["row"]
        if "Fails" in found["test"]:
            owner = {"label": planned["label"], "instance": n}
            event(seq + 1, {"exchanged": {"owner": owner, "exchange": exchange()}})
            passing = {"kind": "CHECK_KIND_HEADER", "target": "etag", "passed": True}
            event(seq + 2, {"checkEvaluated": {"owner": owner, "check": passing}})
            event(seq + 3, {"checkEvaluated": {"owner": owner, "check": failing_check(found)}})
            seq += 3
        seq += 1
        event(seq, {"testFinished": {"test": {**test, **result}, "instance": n}})
        passed = passed and result["status"] != "TEST_STATUS_FAILED"
    status = "RUN_STATUS_PASSED" if passed else "RUN_STATUS_FAILED"
    event(seq + 1, {"runFinished": {"status": status, "totals": {}}})
    send({"id": request_id, "result": None})


HANDLERS = {
    "engine/compile": compile_,
    "engine/plan": plan,
    "engine/release": release,
    "engine/export": export,
    "engine/call": call,
    "engine/cancel": cancel,
    "engine/listRuns": lambda _: {"runs": []},
    "engine/getRun": get_run,
}


def event_sender(request_id: Any, params: dict[str, Any]) -> Any:
    def event(seq: int, body: dict[str, Any]) -> None:
        wrapped = {"event": {"seq": str(seq), **body}}
        note = {"handle": params.get("handle", ""), "id": request_id, "event": wrapped}
        send({"method": "engine/runEvent", "params": note})

    return event


def _second_event(ids: list[str]) -> dict[str, Any]:
    """A run's second event: `summarised` reduces a summary, `looped` reports a conversation."""
    if "summarised" in ids:
        return {"summaryFinished": {"summary": SUMMARY}}
    if "looped" in ids:
        return {"conversed": CONVERSED}
    return {"futureKind": {"x": 1}}


def run(request_id: Any, params: dict[str, Any]) -> None:
    if params.get("program"):
        try:
            known(params["program"])
        except RefusalError as refusal:
            send({"id": request_id, "error": refusal.error})
            return
    ids = (params.get("selection") or {}).get("ids") or []
    event = event_sender(request_id, params)
    if "empty" in ids:
        base = {"handle": params.get("handle", ""), "id": request_id}
        send({"method": "engine/runEvent", "params": base})
        send({"method": "engine/runEvent", "params": {**base, "event": {}}})
        send({"method": "engine/runEvent", "params": {**base, "event": None}})
    log({"ran": params.get("handle")})
    event(1, {"warned": {"warning": {"message": json.dumps(params, separators=(",", ":"))}}})
    if "hang" in ids:
        if "malformed" in ids:
            event(2, {"runStarted": {"run": "not a number"}})

        def finish() -> None:
            log({"finished": params.get("handle")})
            event(3, {"runFinished": {"status": "RUN_STATUS_CANCELLED", "totals": {}}})
            send({"id": request_id, "result": None})

        hanging[params.get("handle", "")] = finish
        return
    summarised = "summarised" in ids
    event(2, _second_event(ids))
    status = "RUN_STATUS_FAILED" if "fails" in ids or summarised else "RUN_STATUS_PASSED"
    totals = {"passed": 2, "summariesFailed": 1} if summarised else {"passed": 2}
    event(3, {"runFinished": {"status": status, "totals": totals}})
    event(4, {"report": {"exit": 0, "seed": "7", "notices": []}})
    if "rejects" in ids:
        send({"id": request_id, "error": engine_error("invalid_argument", "no test rejects").error})
        return
    if "malformed" in ids:
        event(5, {"runStarted": {"run": "not a number"}})
    send({"id": request_id, "result": None})


def callbacks(request_id: Any, params: dict[str, Any]) -> None:
    text = "\n".join(overlays.get(params.get("program", ""), {}).values())
    named = list(dict.fromkeys(callback_ids(text))) or ["missing"]
    ids = (params.get("selection") or {}).get("ids") or []
    answers: list[Any] = []
    for n, name in enumerate(named):
        with _state_lock:
            counters["callback"] += 1
            request = f"vc:{counters['callback']}"
        done, slot = threading.Event(), []
        awaiting[request] = (done, slot)
        send(
            {
                "id": request,
                "method": "callback.invoke",
                "params": {"id": name, "input": {"vars": {"n": n}}},
            }
        )
        if "timeout" in ids:
            time.sleep(0.05)
            awaiting.pop(request, None)
            send({"method": "$/cancelRequest", "params": {"id": request}})
            answers.append({"cancelled": name})
        else:
            done.wait()
            answers.append(slot[0])
    time.sleep(0.1)
    event = event_sender(request_id, params)
    event(1, {"warned": {"warning": {"message": json.dumps(answers)}}})
    event(2, {"runFinished": {"status": "RUN_STATUS_PASSED", "totals": {}}})
    send({"id": request_id, "result": None})


def answered(message: dict[str, Any]) -> None:
    waiter = awaiting.pop(message.get("id"), None)
    if waiter is None:
        if str(message.get("id")).startswith("vc:"):
            log({"late": message.get("id")})
        return
    done, slot = waiter
    slot.append(
        {"error": message["error"]} if "error" in message else {"result": message.get("result")}
    )
    done.set()


def initialize(request_id: Any, params: dict[str, Any]) -> None:
    given = params.get("contractVersion")
    if MODE == "refuse":
        reason = f"this vc speaks engine contract 2.0.0 and the client {given}: their major versions differ"
        data = {"kind": "contractVersion", "server": "2.0.0", "client": given}
        send({"id": request_id, "error": {"code": -32602, "message": reason, "data": data}})
        return
    if MODE == "badinit":
        send(
            {
                "id": request_id,
                "error": {"code": -32602, "message": "initialize needs a contractVersion"},
            }
        )
        return
    initialized[0] = True
    version = "2.0.0" if MODE == "major" else "1.0.0"
    about = json.dumps({"argv": sys.argv[1:], "cwd": os.getcwd()})
    send({"id": request_id, "result": {"contractVersion": version, "vcVersion": about}})


def busy_error(reason: str) -> dict[str, Any]:
    counters["refusals"] += 1
    return {
        "code": -32001,
        "message": f"the server is busy: {reason} (refusal {counters['refusals']})",
    }


def delayed_run(request_id: Any, params: dict[str, Any], delay: float) -> None:
    time.sleep(delay)
    with _state_lock:
        counters["running"] -= 1
    run(request_id, params)


def start_run(request_id: Any, params: dict[str, Any]) -> None:
    if MODE == "runner":
        threading.Thread(target=runner_run, args=(request_id, params), daemon=True).start()
        return
    if MODE == "callback":
        threading.Thread(target=callbacks, args=(request_id, params), daemon=True).start()
        return
    delay = int(os.environ.get("FAKE_VC_RUN_DELAY_MS", "0")) / 1000
    if delay > 0:
        with _state_lock:
            counters["running"] += 1
        threading.Thread(target=delayed_run, args=(request_id, params, delay), daemon=True).start()
        return
    run(request_id, params)


def refusal(method: str) -> dict[str, Any] | None:
    """The error a request gets before its handler runs, if any."""
    if not initialized[0]:
        return {"code": -32002, "message": "initialize first"}
    if busy_left[0] > 0:
        busy_left[0] -= 1
        return busy_error("told to be")
    if counters["running"] >= MOST_CALLS and method not in {"engine/release", "engine/cancel"}:
        return busy_error(f"{MOST_CALLS} calls are running")
    return None


def handle(message: dict[str, Any]) -> None:
    if "method" not in message:
        answered(message)
        return
    request_id, method, params = message.get("id"), message["method"], message.get("params") or {}
    if method == "initialize":
        initialize(request_id, params)
        return
    if MODE == "badframe" and initialized[0]:
        _out.write(b"Content-Length: nope\r\n\r\n{}")
        _out.flush()
        return
    if MODE == "nullid" and initialized[0]:
        send({"id": None, "error": {"code": -32700, "message": "the message is not JSON"}})
    error = refusal(method)
    if error is not None:
        send({"id": request_id, "error": error})
        return
    if method == "engine/run":
        start_run(request_id, params)
        return
    handler = HANDLERS.get(method)
    if handler is None:
        error = {"code": -32601, "message": f"unknown method {method}"}
        send({"id": request_id, "error": error})
        return
    try:
        send({"id": request_id, "result": handler(params)})
    except RefusalError as refused:
        send({"id": request_id, "error": refused.error})


def frames(source: Any) -> Any:
    buffer = b""
    while True:
        chunk = source.read1(65536)
        if not chunk:
            return
        buffer += chunk
        while (end := buffer.find(b"\r\n\r\n")) >= 0:
            found = re.search(rb"Content-Length: (\d+)", buffer[:end], re.IGNORECASE)
            length = int(found.group(1)) if found else 0
            if len(buffer) < end + 4 + length:
                break
            yield json.loads(buffer[end + 4 : end + 4 + length].decode())
            buffer = buffer[end + 4 + length :]


def main() -> None:
    pid_file = os.environ.get("FAKE_VC_PID_FILE")
    if pid_file:
        with open(pid_file, "w", encoding="utf-8") as out:
            out.write(str(os.getpid()))
    if MODE == "exit":
        sys.stderr.write("boom: no project here\n")
        sys.stderr.flush()
        os._exit(3)
    source = sys.stdin.buffer
    if MODE == "garbage":
        source.read1(65536)
        _out.write(b"Content-Length: nope\r\n\r\n{}")
        _out.flush()
        while source.read1(65536):
            pass
        os._exit(0)
    for message in frames(source):
        handle(message)
    os._exit(0)


if __name__ == "__main__":
    main()
