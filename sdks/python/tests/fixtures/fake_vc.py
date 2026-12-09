"""A stand-in for `vc sdk serve`: JSON-RPC over stdio with canned answers, steered by FAKE_VC_* vars.

FAKE_VC_MODE: exit, major, refuse, badinit, nullid, trickle, garbage, callback, norelease.
Run selection IDs steer runs: hang, malformed, empty, fails, rejects, timeout.
"""

from __future__ import annotations

import json
import os
import re
import sys
import threading
import time
from typing import Any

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
    rest = re.sub(r"^\.vibranium/build/py/(?:services/)?", "", path)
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
    event(2, {"futureKind": {"x": 1}})
    status = "RUN_STATUS_FAILED" if "fails" in ids else "RUN_STATUS_PASSED"
    event(3, {"runFinished": {"status": status, "totals": {"passed": 2}}})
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
    if MODE == "nullid":
        return {"code": -32700, "message": "the message is not JSON"}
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
    error = refusal(method)
    if error is not None:
        send({"id": None if MODE == "nullid" else request_id, "error": error})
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
