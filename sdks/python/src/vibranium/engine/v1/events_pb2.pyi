from vibranium.results.v1 import results_pb2 as _results_pb2
from google.protobuf.internal import containers as _containers
from google.protobuf import descriptor as _descriptor
from google.protobuf import message as _message
from collections.abc import Iterable as _Iterable, Mapping as _Mapping
from typing import ClassVar as _ClassVar, Optional as _Optional, Union as _Union

DESCRIPTOR: _descriptor.FileDescriptor

class RunEvent(_message.Message):
    __slots__ = ("seq", "run_started", "file_started", "file_finished", "action_started", "action_finished", "exchanged", "check_evaluated", "warned", "cleanup_finished", "cleanups_abandoned", "test_finished", "run_finished", "load_tick", "missed", "report", "run_planned", "summary_finished", "conversed")
    SEQ_FIELD_NUMBER: _ClassVar[int]
    RUN_STARTED_FIELD_NUMBER: _ClassVar[int]
    FILE_STARTED_FIELD_NUMBER: _ClassVar[int]
    FILE_FINISHED_FIELD_NUMBER: _ClassVar[int]
    ACTION_STARTED_FIELD_NUMBER: _ClassVar[int]
    ACTION_FINISHED_FIELD_NUMBER: _ClassVar[int]
    EXCHANGED_FIELD_NUMBER: _ClassVar[int]
    CHECK_EVALUATED_FIELD_NUMBER: _ClassVar[int]
    WARNED_FIELD_NUMBER: _ClassVar[int]
    CLEANUP_FINISHED_FIELD_NUMBER: _ClassVar[int]
    CLEANUPS_ABANDONED_FIELD_NUMBER: _ClassVar[int]
    TEST_FINISHED_FIELD_NUMBER: _ClassVar[int]
    RUN_FINISHED_FIELD_NUMBER: _ClassVar[int]
    LOAD_TICK_FIELD_NUMBER: _ClassVar[int]
    MISSED_FIELD_NUMBER: _ClassVar[int]
    REPORT_FIELD_NUMBER: _ClassVar[int]
    RUN_PLANNED_FIELD_NUMBER: _ClassVar[int]
    SUMMARY_FINISHED_FIELD_NUMBER: _ClassVar[int]
    CONVERSED_FIELD_NUMBER: _ClassVar[int]
    seq: int
    run_started: RunStarted
    file_started: FileStarted
    file_finished: FileFinished
    action_started: ActionStarted
    action_finished: ActionFinished
    exchanged: Exchanged
    check_evaluated: CheckEvaluated
    warned: Warned
    cleanup_finished: CleanupFinished
    cleanups_abandoned: CleanupsAbandoned
    test_finished: TestFinished
    run_finished: RunFinished
    load_tick: LoadTick
    missed: Missed
    report: RunReport
    run_planned: RunPlanned
    summary_finished: SummaryFinished
    conversed: Conversed
    def __init__(self, seq: _Optional[int] = ..., run_started: _Optional[_Union[RunStarted, _Mapping]] = ..., file_started: _Optional[_Union[FileStarted, _Mapping]] = ..., file_finished: _Optional[_Union[FileFinished, _Mapping]] = ..., action_started: _Optional[_Union[ActionStarted, _Mapping]] = ..., action_finished: _Optional[_Union[ActionFinished, _Mapping]] = ..., exchanged: _Optional[_Union[Exchanged, _Mapping]] = ..., check_evaluated: _Optional[_Union[CheckEvaluated, _Mapping]] = ..., warned: _Optional[_Union[Warned, _Mapping]] = ..., cleanup_finished: _Optional[_Union[CleanupFinished, _Mapping]] = ..., cleanups_abandoned: _Optional[_Union[CleanupsAbandoned, _Mapping]] = ..., test_finished: _Optional[_Union[TestFinished, _Mapping]] = ..., run_finished: _Optional[_Union[RunFinished, _Mapping]] = ..., load_tick: _Optional[_Union[LoadTick, _Mapping]] = ..., missed: _Optional[_Union[Missed, _Mapping]] = ..., report: _Optional[_Union[RunReport, _Mapping]] = ..., run_planned: _Optional[_Union[RunPlanned, _Mapping]] = ..., summary_finished: _Optional[_Union[SummaryFinished, _Mapping]] = ..., conversed: _Optional[_Union[Conversed, _Mapping]] = ...) -> None: ...

class ActionRef(_message.Message):
    __slots__ = ("index", "label", "api", "method", "path")
    INDEX_FIELD_NUMBER: _ClassVar[int]
    LABEL_FIELD_NUMBER: _ClassVar[int]
    API_FIELD_NUMBER: _ClassVar[int]
    METHOD_FIELD_NUMBER: _ClassVar[int]
    PATH_FIELD_NUMBER: _ClassVar[int]
    index: int
    label: str
    api: str
    method: str
    path: str
    def __init__(self, index: _Optional[int] = ..., label: _Optional[str] = ..., api: _Optional[str] = ..., method: _Optional[str] = ..., path: _Optional[str] = ...) -> None: ...

class Owner(_message.Message):
    __slots__ = ("label", "run", "file", "instance")
    LABEL_FIELD_NUMBER: _ClassVar[int]
    RUN_FIELD_NUMBER: _ClassVar[int]
    FILE_FIELD_NUMBER: _ClassVar[int]
    INSTANCE_FIELD_NUMBER: _ClassVar[int]
    label: str
    run: RunScope
    file: str
    instance: int
    def __init__(self, label: _Optional[str] = ..., run: _Optional[_Union[RunScope, _Mapping]] = ..., file: _Optional[str] = ..., instance: _Optional[int] = ...) -> None: ...

class RunScope(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class RunStarted(_message.Message):
    __slots__ = ("files", "instances", "run", "started_ms")
    FILES_FIELD_NUMBER: _ClassVar[int]
    INSTANCES_FIELD_NUMBER: _ClassVar[int]
    RUN_FIELD_NUMBER: _ClassVar[int]
    STARTED_MS_FIELD_NUMBER: _ClassVar[int]
    files: int
    instances: int
    run: int
    started_ms: int
    def __init__(self, files: _Optional[int] = ..., instances: _Optional[int] = ..., run: _Optional[int] = ..., started_ms: _Optional[int] = ...) -> None: ...

class RunPlanned(_message.Message):
    __slots__ = ("instances",)
    INSTANCES_FIELD_NUMBER: _ClassVar[int]
    instances: _containers.RepeatedCompositeFieldContainer[PlannedInstance]
    def __init__(self, instances: _Optional[_Iterable[_Union[PlannedInstance, _Mapping]]] = ...) -> None: ...

class PlannedInstance(_message.Message):
    __slots__ = ("instance", "test", "label", "example_row", "repeat_index", "cell")
    INSTANCE_FIELD_NUMBER: _ClassVar[int]
    TEST_FIELD_NUMBER: _ClassVar[int]
    LABEL_FIELD_NUMBER: _ClassVar[int]
    EXAMPLE_ROW_FIELD_NUMBER: _ClassVar[int]
    REPEAT_INDEX_FIELD_NUMBER: _ClassVar[int]
    CELL_FIELD_NUMBER: _ClassVar[int]
    instance: int
    test: str
    label: str
    example_row: int
    repeat_index: int
    cell: int
    def __init__(self, instance: _Optional[int] = ..., test: _Optional[str] = ..., label: _Optional[str] = ..., example_row: _Optional[int] = ..., repeat_index: _Optional[int] = ..., cell: _Optional[int] = ...) -> None: ...

class FileStarted(_message.Message):
    __slots__ = ("file",)
    FILE_FIELD_NUMBER: _ClassVar[int]
    file: str
    def __init__(self, file: _Optional[str] = ...) -> None: ...

class FileFinished(_message.Message):
    __slots__ = ("file", "totals")
    FILE_FIELD_NUMBER: _ClassVar[int]
    TOTALS_FIELD_NUMBER: _ClassVar[int]
    file: str
    totals: _results_pb2.Totals
    def __init__(self, file: _Optional[str] = ..., totals: _Optional[_Union[_results_pb2.Totals, _Mapping]] = ...) -> None: ...

class ActionStarted(_message.Message):
    __slots__ = ("action", "owner")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    OWNER_FIELD_NUMBER: _ClassVar[int]
    action: ActionRef
    owner: Owner
    def __init__(self, action: _Optional[_Union[ActionRef, _Mapping]] = ..., owner: _Optional[_Union[Owner, _Mapping]] = ...) -> None: ...

class ActionFinished(_message.Message):
    __slots__ = ("action", "owner", "failure")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    OWNER_FIELD_NUMBER: _ClassVar[int]
    FAILURE_FIELD_NUMBER: _ClassVar[int]
    action: ActionRef
    owner: Owner
    failure: _results_pb2.Failure
    def __init__(self, action: _Optional[_Union[ActionRef, _Mapping]] = ..., owner: _Optional[_Union[Owner, _Mapping]] = ..., failure: _Optional[_Union[_results_pb2.Failure, _Mapping]] = ...) -> None: ...

class Exchanged(_message.Message):
    __slots__ = ("action", "owner", "exchange")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    OWNER_FIELD_NUMBER: _ClassVar[int]
    EXCHANGE_FIELD_NUMBER: _ClassVar[int]
    action: ActionRef
    owner: Owner
    exchange: _results_pb2.Exchange
    def __init__(self, action: _Optional[_Union[ActionRef, _Mapping]] = ..., owner: _Optional[_Union[Owner, _Mapping]] = ..., exchange: _Optional[_Union[_results_pb2.Exchange, _Mapping]] = ...) -> None: ...

class Conversed(_message.Message):
    __slots__ = ("action", "owner", "transcript")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    OWNER_FIELD_NUMBER: _ClassVar[int]
    TRANSCRIPT_FIELD_NUMBER: _ClassVar[int]
    action: ActionRef
    owner: Owner
    transcript: _results_pb2.Transcript
    def __init__(self, action: _Optional[_Union[ActionRef, _Mapping]] = ..., owner: _Optional[_Union[Owner, _Mapping]] = ..., transcript: _Optional[_Union[_results_pb2.Transcript, _Mapping]] = ...) -> None: ...

class CheckEvaluated(_message.Message):
    __slots__ = ("action", "owner", "check")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    OWNER_FIELD_NUMBER: _ClassVar[int]
    CHECK_FIELD_NUMBER: _ClassVar[int]
    action: ActionRef
    owner: Owner
    check: _results_pb2.Check
    def __init__(self, action: _Optional[_Union[ActionRef, _Mapping]] = ..., owner: _Optional[_Union[Owner, _Mapping]] = ..., check: _Optional[_Union[_results_pb2.Check, _Mapping]] = ...) -> None: ...

class Warned(_message.Message):
    __slots__ = ("action", "owner", "warning")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    OWNER_FIELD_NUMBER: _ClassVar[int]
    WARNING_FIELD_NUMBER: _ClassVar[int]
    action: ActionRef
    owner: Owner
    warning: _results_pb2.Failure
    def __init__(self, action: _Optional[_Union[ActionRef, _Mapping]] = ..., owner: _Optional[_Union[Owner, _Mapping]] = ..., warning: _Optional[_Union[_results_pb2.Failure, _Mapping]] = ...) -> None: ...

class CleanupFinished(_message.Message):
    __slots__ = ("action", "owner", "failure")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    OWNER_FIELD_NUMBER: _ClassVar[int]
    FAILURE_FIELD_NUMBER: _ClassVar[int]
    action: ActionRef
    owner: Owner
    failure: _results_pb2.Failure
    def __init__(self, action: _Optional[_Union[ActionRef, _Mapping]] = ..., owner: _Optional[_Union[Owner, _Mapping]] = ..., failure: _Optional[_Union[_results_pb2.Failure, _Mapping]] = ...) -> None: ...

class CleanupsAbandoned(_message.Message):
    __slots__ = ("owner", "cleanups")
    OWNER_FIELD_NUMBER: _ClassVar[int]
    CLEANUPS_FIELD_NUMBER: _ClassVar[int]
    owner: Owner
    cleanups: _containers.RepeatedCompositeFieldContainer[ActionRef]
    def __init__(self, owner: _Optional[_Union[Owner, _Mapping]] = ..., cleanups: _Optional[_Iterable[_Union[ActionRef, _Mapping]]] = ...) -> None: ...

class TestFinished(_message.Message):
    __slots__ = ("test", "instance")
    TEST_FIELD_NUMBER: _ClassVar[int]
    INSTANCE_FIELD_NUMBER: _ClassVar[int]
    test: _results_pb2.Test
    instance: int
    def __init__(self, test: _Optional[_Union[_results_pb2.Test, _Mapping]] = ..., instance: _Optional[int] = ...) -> None: ...

class SummaryFinished(_message.Message):
    __slots__ = ("summary",)
    SUMMARY_FIELD_NUMBER: _ClassVar[int]
    summary: _results_pb2.Summary
    def __init__(self, summary: _Optional[_Union[_results_pb2.Summary, _Mapping]] = ...) -> None: ...

class RunFinished(_message.Message):
    __slots__ = ("status", "totals")
    STATUS_FIELD_NUMBER: _ClassVar[int]
    TOTALS_FIELD_NUMBER: _ClassVar[int]
    status: _results_pb2.RunStatus
    totals: _results_pb2.Totals
    def __init__(self, status: _Optional[_Union[_results_pb2.RunStatus, str]] = ..., totals: _Optional[_Union[_results_pb2.Totals, _Mapping]] = ...) -> None: ...

class LoadTick(_message.Message):
    __slots__ = ("second", "users", "rps", "p50_ms", "p90_ms", "p95_ms", "p99_ms", "errors", "breaching", "host")
    SECOND_FIELD_NUMBER: _ClassVar[int]
    USERS_FIELD_NUMBER: _ClassVar[int]
    RPS_FIELD_NUMBER: _ClassVar[int]
    P50_MS_FIELD_NUMBER: _ClassVar[int]
    P90_MS_FIELD_NUMBER: _ClassVar[int]
    P95_MS_FIELD_NUMBER: _ClassVar[int]
    P99_MS_FIELD_NUMBER: _ClassVar[int]
    ERRORS_FIELD_NUMBER: _ClassVar[int]
    BREACHING_FIELD_NUMBER: _ClassVar[int]
    HOST_FIELD_NUMBER: _ClassVar[int]
    second: int
    users: int
    rps: int
    p50_ms: float
    p90_ms: float
    p95_ms: float
    p99_ms: float
    errors: int
    breaching: _containers.RepeatedScalarFieldContainer[str]
    host: HostStats
    def __init__(self, second: _Optional[int] = ..., users: _Optional[int] = ..., rps: _Optional[int] = ..., p50_ms: _Optional[float] = ..., p90_ms: _Optional[float] = ..., p95_ms: _Optional[float] = ..., p99_ms: _Optional[float] = ..., errors: _Optional[int] = ..., breaching: _Optional[_Iterable[str]] = ..., host: _Optional[_Union[HostStats, _Mapping]] = ...) -> None: ...

class HostStats(_message.Message):
    __slots__ = ("cpu_percent", "memory_bytes", "connections", "late_iterations")
    CPU_PERCENT_FIELD_NUMBER: _ClassVar[int]
    MEMORY_BYTES_FIELD_NUMBER: _ClassVar[int]
    CONNECTIONS_FIELD_NUMBER: _ClassVar[int]
    LATE_ITERATIONS_FIELD_NUMBER: _ClassVar[int]
    cpu_percent: int
    memory_bytes: int
    connections: int
    late_iterations: int
    def __init__(self, cpu_percent: _Optional[int] = ..., memory_bytes: _Optional[int] = ..., connections: _Optional[int] = ..., late_iterations: _Optional[int] = ...) -> None: ...

class Missed(_message.Message):
    __slots__ = ("count",)
    COUNT_FIELD_NUMBER: _ClassVar[int]
    count: int
    def __init__(self, count: _Optional[int] = ...) -> None: ...

class RunReport(_message.Message):
    __slots__ = ("exit", "seed", "notices", "run", "html_report", "summaries", "by_tag")
    EXIT_FIELD_NUMBER: _ClassVar[int]
    SEED_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    RUN_FIELD_NUMBER: _ClassVar[int]
    HTML_REPORT_FIELD_NUMBER: _ClassVar[int]
    SUMMARIES_FIELD_NUMBER: _ClassVar[int]
    BY_TAG_FIELD_NUMBER: _ClassVar[int]
    exit: int
    seed: int
    notices: _containers.RepeatedScalarFieldContainer[str]
    run: int
    html_report: str
    summaries: _containers.RepeatedCompositeFieldContainer[_results_pb2.Summary]
    by_tag: _containers.RepeatedCompositeFieldContainer[_results_pb2.TagRollup]
    def __init__(self, exit: _Optional[int] = ..., seed: _Optional[int] = ..., notices: _Optional[_Iterable[str]] = ..., run: _Optional[int] = ..., html_report: _Optional[str] = ..., summaries: _Optional[_Iterable[_Union[_results_pb2.Summary, _Mapping]]] = ..., by_tag: _Optional[_Iterable[_Union[_results_pb2.TagRollup, _Mapping]]] = ...) -> None: ...
