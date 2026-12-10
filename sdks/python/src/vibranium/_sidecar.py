"""`vc sdk serve` as a child process, and typed engine.v1 calls to it over JSON-RPC (D1044, D1082)."""

from __future__ import annotations

import os
import subprocess
import sys
import threading
import warnings
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import IO, Any, Protocol, TypeVar

from google.protobuf import json_format
from google.protobuf.message import Message

from vibranium._abort import Abort
from vibranium._binary import vc_binary
from vibranium._client import JsonRpcClient, RequestHandler, Sink, Source
from vibranium._errors import (
    INVALID_PARAMS,
    ConnectionLost,
    EngineError,
    RpcError,
    SidecarError,
    VersionMismatchError,
)
from vibranium.engine.v1 import engine_pb2 as pb
from vibranium.engine.v1 import events_pb2 as events_pb

CONTRACT_VERSION = "1.0.0"
"""The engine.v1 contract version this SDK was generated from."""

_STDERR_TAIL = 4096
_EXIT_GRACE = 5.0
_DEATH_GRACE = 1.0
"""How long a sidecar that broke the connection has to exit before it counts as alive."""

M = TypeVar("M", bound=Message)


def checked(message_type: type[M], value: object) -> M:
    """A result read as its message type; unknown fields from a newer `vc` are ignored."""
    name = message_type.DESCRIPTOR.full_name
    body = {} if value is None else value
    if not isinstance(body, dict):
        raise ConnectionLost(f"the sidecar sent a malformed {name}: not an object")
    try:
        return json_format.ParseDict(body, message_type(), ignore_unknown_fields=True)
    except (json_format.ParseError, TypeError, ValueError, AttributeError) as error:
        raise ConnectionLost(f"the sidecar sent a malformed {name}: {error}") from None


def _major(version: str) -> str:
    return version.split(".", maxsplit=1)[0]


def _mismatch(server: str) -> VersionMismatchError:
    return VersionMismatchError(
        f"vc speaks engine contract {server or '(none)'}, this SDK speaks {CONTRACT_VERSION}; "
        "install an SDK and a vc of the same major version"
    )


def _refused_contract(error: BaseException) -> str | None:
    """The contract version vc names when it refuses this SDK's at `initialize`, if that was why."""
    if not isinstance(error, RpcError) or error.code != INVALID_PARAMS:
        return None
    data = error.data if isinstance(error.data, dict) else {}
    server = data.get("server")
    return server if data.get("kind") == "contractVersion" and isinstance(server, str) else None


class Channel(Protocol):
    """The streams an engine client talks over, and how to end them."""

    @property
    def source(self) -> Source: ...
    @property
    def sink(self) -> Sink: ...
    def close(self) -> None: ...


class EngineClient:
    """Typed engine.v1 calls over JSON-RPC (`engine/<rpc>`), after `initialize`."""

    def __init__(self, channel: Channel) -> None:
        self._channel = channel
        self._rpc = JsonRpcClient(channel.source, channel.sink)

    @classmethod
    def connect(cls, channel: Channel) -> tuple[EngineClient, str]:
        """Connects over `channel` and exchanges contract versions; gives the client and vc's version."""
        client = cls(channel)
        try:
            result = client._rpc.request("initialize", {"contractVersion": CONTRACT_VERSION})
        except RpcError as error:
            server = _refused_contract(error)
            if server is None:
                raise
            client.close()
            raise _mismatch(server) from None
        init = checked(pb.InitializeResponse, result)
        if _major(init.contract_version) != _major(CONTRACT_VERSION):
            client.close()
            raise _mismatch(init.contract_version)
        return client, init.vc_version

    def compile(self, request: Mapping[str, Any]) -> pb.CompileResponse:
        return checked(pb.CompileResponse, self._rpc.request("engine/compile", request))

    def plan(self, request: Mapping[str, Any]) -> pb.PlanResponse:
        return checked(pb.PlanResponse, self._rpc.request("engine/plan", request))

    def run(
        self,
        request: Mapping[str, Any],
        on_event: Callable[[events_pb.RunEvent], None],
        abort: Abort | None = None,
    ) -> None:
        """Runs, handing each event to `on_event` as it arrives (on the reader thread); returns after
        the last. When an event cannot be read or `on_event` raises, or `abort` aborts once the run
        was sent, the run is cancelled by its handle; a run still waiting for a slot is never sent."""
        handle = str(request.get("handle", ""))
        sent = threading.Event()

        def stop() -> None:
            if sent.is_set() and handle:
                self.stop(handle)

        forget = abort.listen(stop) if abort is not None else None
        try:
            self._rpc.request(
                "engine/run",
                request,
                lambda params: self._event(params, on_event, stop),
                (abort, sent.set),
            )
        finally:
            if forget is not None:
                forget()

    @staticmethod
    def _event(
        params: object, on_event: Callable[[events_pb.RunEvent], None], stop: Callable[[], None]
    ) -> None:
        try:
            message = params.get("event") if isinstance(params, dict) else None
            if message is None:
                return
            response = checked(pb.RunResponse, message)
            if response.HasField("event"):
                on_event(response.event)
        except Exception:
            stop()
            raise

    def export(self, program: str) -> pb.ExportResponse:
        return checked(pb.ExportResponse, self._rpc.request("engine/export", {"program": program}))

    def cancel(self, run: str) -> None:
        """Stops the run named `run` as one Ctrl-C does; sent even at the call limit."""
        self._rpc.request("engine/cancel", {"run": run, "level": "CANCEL_LEVEL_STOP"})

    def stop(self, run: str) -> None:
        """Cancels the run named `run` on its own thread; a run vc no longer knows, or a lost sidecar, has ended."""
        threading.Thread(target=self._stop, args=(run,), daemon=True).start()

    def _stop(self, run: str) -> None:
        try:
            self.cancel(run)
        except ConnectionLost:
            return  # the sidecar is gone, and its runs with it
        except EngineError as error:
            if error.connect_code != "not_found":
                warnings.warn(
                    f"vc could not cancel run {run}: {error}", RuntimeWarning, stacklevel=1
                )
        except Exception as error:
            warnings.warn(f"vc could not cancel run {run}: {error}", RuntimeWarning, stacklevel=1)

    def release(self, program: str) -> None:
        self._rpc.request("engine/release", {"program": program})

    def call(self, request: Mapping[str, Any]) -> pb.CallResponse:
        return checked(pb.CallResponse, self._rpc.request("engine/call", request))

    def list_runs(self, request: Mapping[str, Any]) -> pb.ListRunsResponse:
        return checked(pb.ListRunsResponse, self._rpc.request("engine/listRuns", request))

    def get_run(self, request: Mapping[str, Any]) -> pb.GetRunResponse:
        return checked(pb.GetRunResponse, self._rpc.request("engine/getRun", request))

    def serve(self, method: str, handler: RequestHandler) -> None:
        """Answers the sidecar's `method` requests, such as `callback.invoke`, with `handler`."""
        self._rpc.serve(method, handler)

    def on_broken(self, listener: Callable[[BaseException], None]) -> None:
        """Calls `listener` once, when the connection breaks or the session ends."""
        self._rpc.on_fail(listener)

    def close(self) -> None:
        """Ends the session: the sidecar exits once its input closes."""
        self._rpc.fail(ConnectionLost("the session is closed"))
        self._channel.close()


def sidecar_args(profiles: Sequence[str] = (), sets: Sequence[str] = ()) -> list[str]:
    args = ["sdk", "serve"]
    if profiles:
        args += ["--profile", ",".join(profiles)]
    for item in sets:
        args += ["--set", item]
    return args


class _ChildChannel:
    def __init__(self, child: subprocess.Popen[bytes]) -> None:
        self.child = child
        self._tail = b""
        self._stderr = threading.Thread(target=self._drain, name="vibranium-stderr", daemon=True)
        self._stderr.start()

    @property
    def source(self) -> Source:
        return self.child.stdout  # type: ignore[return-value]

    @property
    def sink(self) -> Sink:
        return self.child.stdin  # type: ignore[return-value]

    def _drain(self) -> None:
        stream: IO[bytes] | None = self.child.stderr
        if stream is None:
            return
        try:
            for chunk in iter(lambda: stream.read1(_STDERR_TAIL), b""):  # type: ignore[attr-defined]
                self._tail = (self._tail + chunk)[-_STDERR_TAIL:]
        except (OSError, ValueError):
            return

    def stderr(self) -> str:
        self._stderr.join(_DEATH_GRACE)
        return self._tail.decode("utf-8", "replace").strip()

    def close(self) -> None:
        try:
            if self.child.stdin is not None:
                self.child.stdin.close()
        except OSError:
            pass
        try:
            self.child.wait(_EXIT_GRACE)
        except subprocess.TimeoutExpired:
            self.child.kill()
            self.child.wait()


@dataclass(frozen=True)
class Sidecar:
    client: EngineClient
    vc_version: str
    process: subprocess.Popen[bytes]


def _spawn(command: list[str], root: str, env: Mapping[str, str]) -> subprocess.Popen[bytes]:
    flags = getattr(subprocess, "CREATE_NO_WINDOW", 0) if sys.platform == "win32" else 0
    try:
        return subprocess.Popen(  # noqa: S603
            command,
            cwd=root,
            env=dict(env),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            creationflags=flags,
        )
    except OSError as error:
        raise SidecarError(f"could not start {command[0]}: {error}") from None


def _exited(channel: _ChildChannel, binary: str, error: ConnectionLost) -> SidecarError:
    try:
        code = channel.child.wait(_DEATH_GRACE)
    except subprocess.TimeoutExpired:
        channel.close()
        return SidecarError(f"{binary} sdk serve broke the protocol: {error}")
    how = f"signal {-code}" if code < 0 else f"code {code}"
    tail = channel.stderr()
    return SidecarError(f"{binary} sdk serve exited with {how}" + (f":\n{tail}" if tail else ""))


def start_sidecar(
    root: str | os.PathLike[str],
    args: Sequence[str] = ("sdk", "serve"),
    env: Mapping[str, str] | None = None,
) -> Sidecar:
    """Starts `vc <args>` (`sidecar_args()`) in the project root and connects to it."""
    environment = os.environ if env is None else env
    binary = vc_binary(environment)
    channel = _ChildChannel(_spawn([binary, *args], os.fspath(root), environment))
    try:
        client, version = EngineClient.connect(channel)
    except ConnectionLost as error:
        raise _exited(channel, binary, error) from None
    except BaseException:
        channel.close()
        raise
    return Sidecar(client, version, channel.child)
