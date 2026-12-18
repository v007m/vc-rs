"""A project: the builders' files as overlays, compiled and run by one `vc sdk serve` (D1044-D1046)."""

from __future__ import annotations

import os
import threading
from collections.abc import Callable, Iterator, Mapping
from concurrent.futures import Future, InvalidStateError
from dataclasses import dataclass
from pathlib import Path
from types import TracebackType
from typing import Self, TypeVar, Unpack

from vibranium._abort import Abort
from vibranium._callback import CallbackRegistry
from vibranium._conversation import conversed_of
from vibranium._diagnostics import CompileError, Diagnostic, map_diagnostic
from vibranium._emit import emit_yaml
from vibranium._events import EventStream, RunEvent, to_run_event
from vibranium._files import FileBuilder
from vibranium._paths import file_id, overlay_path, project_path, site_source
from vibranium._results import (
    AddedFile,
    CallOptions,
    CallResult,
    ExportResult,
    Plan,
    ProjectOptions,
    RunFilter,
    RunnerOnly,
    RunOptions,
    RunResult,
    SelectOptions,
    SetValue,
    as_list,
    call_result,
    failed_with_files,
    overrides,
    plan_request,
    run_request,
    run_result,
    set_list,
)
from vibranium._sidecar import EngineClient, sidecar_args, start_sidecar
from vibranium._site import CallSite
from vibranium._slots import MOST_PINNED, Slots
from vibranium._sourcemap import SourceMap
from vibranium._summary import summary_of
from vibranium.engine.v1 import engine_pb2 as pb
from vibranium.engine.v1 import events_pb2 as events_pb
from vibranium.results.v1 import results_pb2 as results_pb

CALLBACK_INVOKE = "callback.invoke"
T = TypeVar("T")


@dataclass(frozen=True)
class _Emitted:
    added: AddedFile
    map: SourceMap


@dataclass(frozen=True)
class _Program:
    handle: str
    diagnostics: tuple[Diagnostic, ...]


class RunHandle:
    """A run going on in the background: its events as they come, its result, and a way to stop it."""

    def __init__(self, handle: str, abort: Abort) -> None:
        self.handle = handle
        """The name vc knows the run by (`sdk-<n>`)."""
        self._abort = abort
        self._events: EventStream[RunEvent] = EventStream()
        self._outcome: Future[RunResult] = Future()
        abort.listen(lambda: self._settle(None, abort.reason))

    def events(self) -> Iterator[RunEvent]:
        """Every event of the run from its start, then each as it comes; ends with the run."""
        return iter(self._events)

    def result(self, timeout: float | None = None) -> RunResult:
        """Waits for the run to end. Raises what stopped it: `Cancelled` once `cancel()` was called."""
        return self._outcome.result(timeout)

    def done(self) -> bool:
        return self._outcome.done()

    def cancel(self) -> None:
        """Stops the run as one Ctrl-C would; `result()` raises `Cancelled` at once."""
        self._abort.abort()

    def _settle(self, result: RunResult | None, error: BaseException | None) -> None:
        try:
            if error is None and result is not None:
                self._outcome.set_result(result)
            else:
                self._outcome.set_exception(error or RuntimeError("the run gave no result"))
        except InvalidStateError:
            return
        self._events.end(error)


class Project:
    """A Vibranium project the SDK drives: files from `add()` go to vc as unsaved overlays, so
    nothing is written to disk. The sidecar starts on first use; `close()` (or `with`) ends it."""

    def __init__(self, root: str | os.PathLike[str], **options: Unpack[ProjectOptions]) -> None:
        self.root = str(Path(root).resolve())
        self._options = options
        self._files: dict[str, _Emitted] = {}
        self._callbacks = CallbackRegistry(options.get("on_callback_error"))
        self._pins = Slots(MOST_PINNED)
        self._lock = threading.Lock()
        self._start = threading.Lock()
        self._client: EngineClient | None = None
        self._retiring: list[threading.Thread] = []
        self._vc_version: str | None = None
        self._runs = 0

    def __enter__(self) -> Self:
        return self

    def __exit__(
        self,
        kind: type[BaseException] | None,
        error: BaseException | None,
        trace: TracebackType | None,
    ) -> None:
        self.close()

    @property
    def vc_version(self) -> str | None:
        """The version of `vc` serving the project, once it started."""
        return self._vc_version

    def add(self, file: FileBuilder, source: str | os.PathLike[str] | None = None) -> Self:
        """Adds a builder's file, as an overlay at the path its module gives (or `source`)."""
        origin = project_path(
            self.root, os.fspath(source) if source is not None else site_source(file.site)
        )
        path = overlay_path(origin, file.kind)
        taken = self._files.get(path)
        if taken is not None:
            raise ValueError(
                f"two {file.kind} files map to {path}: {taken.added.source} and {origin}; "
                "give one a source path with add(file, source)"
            )
        built = file.build(self._callbacks)
        text = emit_yaml(built.tree)
        added = AddedFile(origin, file_id(path, file.kind), text, built)
        self._files[path] = _Emitted(added, SourceMap(text, built.sites))
        return self

    @property
    def added(self) -> Mapping[str, AddedFile]:
        """The files `add()` added, by overlay path."""
        return {path: item.added for path, item in self._files.items()}

    def files(self) -> dict[str, str]:
        """Each added file's YAML, by overlay path."""
        return {path: item.added.text for path, item in self._files.items()}

    def site_of(self, path: str, line: int, column: int) -> CallSite | None:
        """The builder call behind a place in a file `add()` added, given as vc gives places: its
        project path and 1-based line and column; `None` for any other file."""
        item = self._files.get(path)
        return item.map.site_at(line, column) if item is not None else None

    def check(self) -> list[Diagnostic]:
        """Compiles the project with the added files, as `vc check` does; gives every diagnostic."""
        if self._files:
            return self._with_program(False, lambda program, _: list(program.diagnostics))
        response = self._engine().compile({"overlay": {}, "pin": False})
        return [map_diagnostic(item, {}) for item in response.diagnostics]

    def plan(self, **options: Unpack[SelectOptions]) -> Plan:
        """The test instances a run with these options would run, in order; raises `CompileError`."""
        if not self._files:
            return self._plan(options, _Program("", ()), self._engine())
        return self._with_program(
            True, lambda program, engine: self._plan(options, program, engine)
        )

    @staticmethod
    def _plan(options: SelectOptions, program: _Program, engine: EngineClient) -> Plan:
        response = engine.plan(plan_request(options, program.handle))
        return Plan(
            response.line,
            response.tree,
            response.instances,
            tuple(response.notices),
            tuple(response.planned),
            program.diagnostics,
        )

    def export(self) -> ExportResult:
        """The added files as `vc` would format them, and the work only this process can run."""
        return self._with_program(True, self._export)

    def _export(self, program: _Program, engine: EngineClient) -> ExportResult:
        response = engine.export(program.handle) if program.handle else pb.ExportResponse()
        cut = tuple(
            RunnerOnly(
                entry.path,
                entry.test,
                tuple(found for cb in entry.callbacks if (found := self._callbacks.get(cb))),
            )
            for entry in response.runner_only
        )
        return ExportResult(dict(response.files), program.diagnostics, cut)

    def run(self, **options: Unpack[RunOptions]) -> RunHandle:
        """Starts a run in the background; raises `OptionError` for options that cannot go together."""
        if options.get("failed") and self._files:
            raise failed_with_files()
        abort = options.get("abort") or Abort()
        with self._lock:
            self._runs += 1
            handle = RunHandle(f"sdk-{self._runs}", abort)
        worker = threading.Thread(
            target=self._run_in_background,
            args=(handle, options, abort),
            name=f"vibranium-run-{handle.handle}",
            daemon=True,
        )
        worker.start()
        return handle

    def _run_in_background(self, handle: RunHandle, options: RunOptions, abort: Abort) -> None:
        try:
            result = self._run(handle, options, abort)
        except BaseException as error:
            handle._settle(None, error)
            return
        handle._settle(result, None)

    def _run(self, handle: RunHandle, options: RunOptions, abort: Abort) -> RunResult:
        abort.raise_if_aborted()

        def execute(program: _Program, engine: EngineClient) -> RunResult:
            abort.raise_if_aborted()
            finished: list[events_pb.RunFinished] = []
            summaries: list[results_pb.Summary] = []
            conversations: list[events_pb.Conversed] = []

            def on_event(message: events_pb.RunEvent) -> None:
                event = to_run_event(message)
                if event is None:
                    return
                if isinstance(event.data, events_pb.RunFinished):
                    finished.append(event.data)
                summary = summary_of(event)
                if summary is not None:
                    summaries.append(summary)
                conversed = conversed_of(event)
                if conversed is not None:
                    conversations.append(conversed)
                handle._events.push(event)

            request = run_request(options, program.handle, handle.handle)
            engine.run(request, on_event, abort)
            last = finished[-1] if finished else None
            return run_result(last, program.diagnostics, tuple(summaries), tuple(conversations))

        if self._files:
            return self._with_program(True, execute, abort)
        return execute(_Program("", ()), self._engine())

    def call(
        self, api: str, vars: Mapping[str, SetValue] | None = None, **options: Unpack[CallOptions]
    ) -> CallResult:
        """Sends one api as `vc call` does, with `vars` as its `name=value` vars."""
        request = {
            "api": api,
            "vars": set_list(vars),
            "keep": options.get("keep", False),
            **overrides(options),
        }
        return call_result(self._engine().call(request))

    def list_runs(self, **filter: Unpack[RunFilter]) -> pb.ListRunsResponse:
        """The run history, newest first."""
        return self._engine().list_runs(dict(filter))

    def get_run(self, run: int | str | None = None) -> pb.GetRunResponse:
        """One run from the history with its tests; the last run when `run` is absent."""
        return self._engine().get_run({} if run is None else {"id": str(run)})

    def close(self) -> None:
        """Ends the sidecar; the next operation starts a new one."""
        with self._start:
            client, self._client = self._client, None
        if client is not None:
            client.close()
        with self._lock:
            retiring, self._retiring = self._retiring, []
        for thread in retiring:
            thread.join()

    def _engine(self) -> EngineClient:
        with self._start:
            if self._client is not None:
                return self._client
            sidecar = start_sidecar(self.root, self._sidecar_args(), self._options.get("env"))
            client = sidecar.client
            self._vc_version = sidecar.vc_version
            client.serve(CALLBACK_INVOKE, self._callbacks.invoke)
            self._client = client
        client.on_broken(lambda _: self._retire(client))
        return client

    def _sidecar_args(self) -> list[str]:
        return sidecar_args(
            as_list(self._options.get("profile")), set_list(self._options.get("sets"))
        )

    def _retire(self, client: EngineClient) -> None:
        """Drops a client whose connection broke, so the next operation starts a fresh sidecar."""
        with self._start:
            if self._client is not client:
                return
            self._client = None
        closing = threading.Thread(target=client.close, name="vibranium-retire", daemon=True)
        with self._lock:
            closing.start()
            self._retiring = [t for t in self._retiring if t.is_alive()] + [closing]

    def _with_program(
        self,
        needed: bool,
        use: Callable[[_Program, EngineClient], T],
        abort: Abort | None = None,
    ) -> T:
        """Compiles the added files under a pinned handle, uses it, and releases it."""
        with self._pins.hold(abort):
            engine = self._engine()
            overlay = {path: item.added.text for path, item in self._files.items()}
            response = engine.compile({"overlay": overlay, "pin": True})
            handle = response.program
            try:
                maps = {path: item.map for path, item in self._files.items()}
                diagnostics = tuple(map_diagnostic(d, maps) for d in response.diagnostics)
                if needed and not handle:
                    raise CompileError(diagnostics)
                return use(_Program(handle, diagnostics), engine)
            finally:
                if handle:
                    self._release(engine, handle)

    def _release(self, engine: EngineClient, handle: str) -> None:
        try:
            engine.release(handle)
        except Exception:
            self._retire(engine)


def project(root: str | os.PathLike[str], **options: Unpack[ProjectOptions]) -> Project:
    """A project at `root`, served by `vc sdk serve` from `VIBRANIUM_BIN` or the bundled `vc`."""
    return Project(root, **options)
