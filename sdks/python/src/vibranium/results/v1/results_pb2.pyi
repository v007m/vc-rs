from google.protobuf.internal import containers as _containers
from google.protobuf.internal import enum_type_wrapper as _enum_type_wrapper
from google.protobuf import descriptor as _descriptor
from google.protobuf import message as _message
from collections.abc import Iterable as _Iterable, Mapping as _Mapping
from typing import ClassVar as _ClassVar, Optional as _Optional, Union as _Union

DESCRIPTOR: _descriptor.FileDescriptor

class TestStatus(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    TEST_STATUS_UNSPECIFIED: _ClassVar[TestStatus]
    TEST_STATUS_PASSED: _ClassVar[TestStatus]
    TEST_STATUS_FAILED: _ClassVar[TestStatus]
    TEST_STATUS_BLOCKED: _ClassVar[TestStatus]
    TEST_STATUS_FLAKY: _ClassVar[TestStatus]
    TEST_STATUS_SKIPPED: _ClassVar[TestStatus]
    TEST_STATUS_ALLOWED_FAILURE: _ClassVar[TestStatus]

class RunStatus(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    RUN_STATUS_UNSPECIFIED: _ClassVar[RunStatus]
    RUN_STATUS_PASSED: _ClassVar[RunStatus]
    RUN_STATUS_FAILED: _ClassVar[RunStatus]
    RUN_STATUS_CANCELLED: _ClassVar[RunStatus]

class CheckKind(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    CHECK_KIND_UNSPECIFIED: _ClassVar[CheckKind]
    CHECK_KIND_STATUS: _ClassVar[CheckKind]
    CHECK_KIND_HEADER: _ClassVar[CheckKind]
    CHECK_KIND_SCHEMA: _ClassVar[CheckKind]
    CHECK_KIND_MATCH: _ClassVar[CheckKind]
    CHECK_KIND_EQUALS: _ClassVar[CheckKind]
    CHECK_KIND_SIZE: _ClassVar[CheckKind]
    CHECK_KIND_TIMING: _ClassVar[CheckKind]
    CHECK_KIND_CEL: _ClassVar[CheckKind]
    CHECK_KIND_CUSTOM: _ClassVar[CheckKind]
    CHECK_KIND_ERRORS: _ClassVar[CheckKind]
    CHECK_KIND_MESSAGES: _ClassVar[CheckKind]
    CHECK_KIND_STATUS_MESSAGE: _ClassVar[CheckKind]
    CHECK_KIND_TRAILER: _ClassVar[CheckKind]
    CHECK_KIND_ERROR: _ClassVar[CheckKind]
    CHECK_KIND_EXIT_CODE: _ClassVar[CheckKind]
    CHECK_KIND_STDOUT: _ClassVar[CheckKind]
    CHECK_KIND_STDERR: _ClassVar[CheckKind]
    CHECK_KIND_AI: _ClassVar[CheckKind]
    CHECK_KIND_RATE: _ClassVar[CheckKind]
    CHECK_KIND_SCORE: _ClassVar[CheckKind]

class Protocol(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    PROTOCOL_UNSPECIFIED: _ClassVar[Protocol]
    PROTOCOL_HTTP1: _ClassVar[Protocol]
    PROTOCOL_HTTP2: _ClassVar[Protocol]

class ScoreVerdict(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    SCORE_VERDICT_UNSPECIFIED: _ClassVar[ScoreVerdict]
    SCORE_VERDICT_PASS: _ClassVar[ScoreVerdict]
    SCORE_VERDICT_FAIL: _ClassVar[ScoreVerdict]
    SCORE_VERDICT_UNKNOWN: _ClassVar[ScoreVerdict]
    SCORE_VERDICT_ERROR: _ClassVar[ScoreVerdict]

class SummaryStatus(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    SUMMARY_STATUS_UNSPECIFIED: _ClassVar[SummaryStatus]
    SUMMARY_STATUS_PASSED: _ClassVar[SummaryStatus]
    SUMMARY_STATUS_FAILED: _ClassVar[SummaryStatus]
    SUMMARY_STATUS_ALLOWED_FAILURE: _ClassVar[SummaryStatus]
    SUMMARY_STATUS_PARTIAL: _ClassVar[SummaryStatus]

class GateVerdict(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    GATE_VERDICT_UNSPECIFIED: _ClassVar[GateVerdict]
    GATE_VERDICT_PASS: _ClassVar[GateVerdict]
    GATE_VERDICT_FAIL: _ClassVar[GateVerdict]
    GATE_VERDICT_UNKNOWN: _ClassVar[GateVerdict]
    GATE_VERDICT_ERROR: _ClassVar[GateVerdict]
    GATE_VERDICT_NOT_JUDGED: _ClassVar[GateVerdict]

class GateJudged(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    GATE_JUDGED_UNSPECIFIED: _ClassVar[GateJudged]
    GATE_JUDGED_POINT: _ClassVar[GateJudged]
    GATE_JUDGED_LOWER: _ClassVar[GateJudged]
    GATE_JUDGED_UPPER: _ClassVar[GateJudged]
TEST_STATUS_UNSPECIFIED: TestStatus
TEST_STATUS_PASSED: TestStatus
TEST_STATUS_FAILED: TestStatus
TEST_STATUS_BLOCKED: TestStatus
TEST_STATUS_FLAKY: TestStatus
TEST_STATUS_SKIPPED: TestStatus
TEST_STATUS_ALLOWED_FAILURE: TestStatus
RUN_STATUS_UNSPECIFIED: RunStatus
RUN_STATUS_PASSED: RunStatus
RUN_STATUS_FAILED: RunStatus
RUN_STATUS_CANCELLED: RunStatus
CHECK_KIND_UNSPECIFIED: CheckKind
CHECK_KIND_STATUS: CheckKind
CHECK_KIND_HEADER: CheckKind
CHECK_KIND_SCHEMA: CheckKind
CHECK_KIND_MATCH: CheckKind
CHECK_KIND_EQUALS: CheckKind
CHECK_KIND_SIZE: CheckKind
CHECK_KIND_TIMING: CheckKind
CHECK_KIND_CEL: CheckKind
CHECK_KIND_CUSTOM: CheckKind
CHECK_KIND_ERRORS: CheckKind
CHECK_KIND_MESSAGES: CheckKind
CHECK_KIND_STATUS_MESSAGE: CheckKind
CHECK_KIND_TRAILER: CheckKind
CHECK_KIND_ERROR: CheckKind
CHECK_KIND_EXIT_CODE: CheckKind
CHECK_KIND_STDOUT: CheckKind
CHECK_KIND_STDERR: CheckKind
CHECK_KIND_AI: CheckKind
CHECK_KIND_RATE: CheckKind
CHECK_KIND_SCORE: CheckKind
PROTOCOL_UNSPECIFIED: Protocol
PROTOCOL_HTTP1: Protocol
PROTOCOL_HTTP2: Protocol
SCORE_VERDICT_UNSPECIFIED: ScoreVerdict
SCORE_VERDICT_PASS: ScoreVerdict
SCORE_VERDICT_FAIL: ScoreVerdict
SCORE_VERDICT_UNKNOWN: ScoreVerdict
SCORE_VERDICT_ERROR: ScoreVerdict
SUMMARY_STATUS_UNSPECIFIED: SummaryStatus
SUMMARY_STATUS_PASSED: SummaryStatus
SUMMARY_STATUS_FAILED: SummaryStatus
SUMMARY_STATUS_ALLOWED_FAILURE: SummaryStatus
SUMMARY_STATUS_PARTIAL: SummaryStatus
GATE_VERDICT_UNSPECIFIED: GateVerdict
GATE_VERDICT_PASS: GateVerdict
GATE_VERDICT_FAIL: GateVerdict
GATE_VERDICT_UNKNOWN: GateVerdict
GATE_VERDICT_ERROR: GateVerdict
GATE_VERDICT_NOT_JUDGED: GateVerdict
GATE_JUDGED_UNSPECIFIED: GateJudged
GATE_JUDGED_POINT: GateJudged
GATE_JUDGED_LOWER: GateJudged
GATE_JUDGED_UPPER: GateJudged

class Totals(_message.Message):
    __slots__ = ("passed", "failed", "blocked", "flaky", "skipped", "allowed_failures", "summaries_failed")
    PASSED_FIELD_NUMBER: _ClassVar[int]
    FAILED_FIELD_NUMBER: _ClassVar[int]
    BLOCKED_FIELD_NUMBER: _ClassVar[int]
    FLAKY_FIELD_NUMBER: _ClassVar[int]
    SKIPPED_FIELD_NUMBER: _ClassVar[int]
    ALLOWED_FAILURES_FIELD_NUMBER: _ClassVar[int]
    SUMMARIES_FAILED_FIELD_NUMBER: _ClassVar[int]
    passed: int
    failed: int
    blocked: int
    flaky: int
    skipped: int
    allowed_failures: int
    summaries_failed: int
    def __init__(self, passed: _Optional[int] = ..., failed: _Optional[int] = ..., blocked: _Optional[int] = ..., flaky: _Optional[int] = ..., skipped: _Optional[int] = ..., allowed_failures: _Optional[int] = ..., summaries_failed: _Optional[int] = ...) -> None: ...

class Failure(_message.Message):
    __slots__ = ("action", "code", "message")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    CODE_FIELD_NUMBER: _ClassVar[int]
    MESSAGE_FIELD_NUMBER: _ClassVar[int]
    action: str
    code: str
    message: str
    def __init__(self, action: _Optional[str] = ..., code: _Optional[str] = ..., message: _Optional[str] = ...) -> None: ...

class Span(_message.Message):
    __slots__ = ("file", "start_line", "start_column", "end_line", "end_column")
    FILE_FIELD_NUMBER: _ClassVar[int]
    START_LINE_FIELD_NUMBER: _ClassVar[int]
    START_COLUMN_FIELD_NUMBER: _ClassVar[int]
    END_LINE_FIELD_NUMBER: _ClassVar[int]
    END_COLUMN_FIELD_NUMBER: _ClassVar[int]
    file: str
    start_line: int
    start_column: int
    end_line: int
    end_column: int
    def __init__(self, file: _Optional[str] = ..., start_line: _Optional[int] = ..., start_column: _Optional[int] = ..., end_line: _Optional[int] = ..., end_column: _Optional[int] = ...) -> None: ...

class Header(_message.Message):
    __slots__ = ("name", "value")
    NAME_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    name: str
    value: str
    def __init__(self, name: _Optional[str] = ..., value: _Optional[str] = ...) -> None: ...

class Timing(_message.Message):
    __slots__ = ("dns_ms", "connect_ms", "tls_ms", "first_byte_ms", "download_ms", "total_ms")
    DNS_MS_FIELD_NUMBER: _ClassVar[int]
    CONNECT_MS_FIELD_NUMBER: _ClassVar[int]
    TLS_MS_FIELD_NUMBER: _ClassVar[int]
    FIRST_BYTE_MS_FIELD_NUMBER: _ClassVar[int]
    DOWNLOAD_MS_FIELD_NUMBER: _ClassVar[int]
    TOTAL_MS_FIELD_NUMBER: _ClassVar[int]
    dns_ms: float
    connect_ms: float
    tls_ms: float
    first_byte_ms: float
    download_ms: float
    total_ms: float
    def __init__(self, dns_ms: _Optional[float] = ..., connect_ms: _Optional[float] = ..., tls_ms: _Optional[float] = ..., first_byte_ms: _Optional[float] = ..., download_ms: _Optional[float] = ..., total_ms: _Optional[float] = ...) -> None: ...

class Exchange(_message.Message):
    __slots__ = ("action", "api", "method", "url", "status", "timing", "request_headers", "response_headers", "request_body", "response_body", "body_truncated", "wire_size", "connection_reused", "protocol", "asked")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    API_FIELD_NUMBER: _ClassVar[int]
    METHOD_FIELD_NUMBER: _ClassVar[int]
    URL_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    TIMING_FIELD_NUMBER: _ClassVar[int]
    REQUEST_HEADERS_FIELD_NUMBER: _ClassVar[int]
    RESPONSE_HEADERS_FIELD_NUMBER: _ClassVar[int]
    REQUEST_BODY_FIELD_NUMBER: _ClassVar[int]
    RESPONSE_BODY_FIELD_NUMBER: _ClassVar[int]
    BODY_TRUNCATED_FIELD_NUMBER: _ClassVar[int]
    WIRE_SIZE_FIELD_NUMBER: _ClassVar[int]
    CONNECTION_REUSED_FIELD_NUMBER: _ClassVar[int]
    PROTOCOL_FIELD_NUMBER: _ClassVar[int]
    ASKED_FIELD_NUMBER: _ClassVar[int]
    action: str
    api: str
    method: str
    url: str
    status: int
    timing: Timing
    request_headers: _containers.RepeatedCompositeFieldContainer[Header]
    response_headers: _containers.RepeatedCompositeFieldContainer[Header]
    request_body: bytes
    response_body: bytes
    body_truncated: bool
    wire_size: int
    connection_reused: bool
    protocol: Protocol
    asked: _containers.RepeatedCompositeFieldContainer[Asked]
    def __init__(self, action: _Optional[str] = ..., api: _Optional[str] = ..., method: _Optional[str] = ..., url: _Optional[str] = ..., status: _Optional[int] = ..., timing: _Optional[_Union[Timing, _Mapping]] = ..., request_headers: _Optional[_Iterable[_Union[Header, _Mapping]]] = ..., response_headers: _Optional[_Iterable[_Union[Header, _Mapping]]] = ..., request_body: _Optional[bytes] = ..., response_body: _Optional[bytes] = ..., body_truncated: _Optional[bool] = ..., wire_size: _Optional[int] = ..., connection_reused: _Optional[bool] = ..., protocol: _Optional[_Union[Protocol, str]] = ..., asked: _Optional[_Iterable[_Union[Asked, _Mapping]]] = ...) -> None: ...

class Asked(_message.Message):
    __slots__ = ("pipe", "api", "model", "variant", "cached", "cost", "rewrites_hash")
    PIPE_FIELD_NUMBER: _ClassVar[int]
    API_FIELD_NUMBER: _ClassVar[int]
    MODEL_FIELD_NUMBER: _ClassVar[int]
    VARIANT_FIELD_NUMBER: _ClassVar[int]
    CACHED_FIELD_NUMBER: _ClassVar[int]
    COST_FIELD_NUMBER: _ClassVar[int]
    REWRITES_HASH_FIELD_NUMBER: _ClassVar[int]
    pipe: str
    api: str
    model: str
    variant: int
    cached: bool
    cost: float
    rewrites_hash: str
    def __init__(self, pipe: _Optional[str] = ..., api: _Optional[str] = ..., model: _Optional[str] = ..., variant: _Optional[int] = ..., cached: _Optional[bool] = ..., cost: _Optional[float] = ..., rewrites_hash: _Optional[str] = ...) -> None: ...

class Check(_message.Message):
    __slots__ = ("kind", "target", "origin", "span", "passed", "expected", "actual", "diff", "error", "code", "score")
    KIND_FIELD_NUMBER: _ClassVar[int]
    TARGET_FIELD_NUMBER: _ClassVar[int]
    ORIGIN_FIELD_NUMBER: _ClassVar[int]
    SPAN_FIELD_NUMBER: _ClassVar[int]
    PASSED_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_FIELD_NUMBER: _ClassVar[int]
    ACTUAL_FIELD_NUMBER: _ClassVar[int]
    DIFF_FIELD_NUMBER: _ClassVar[int]
    ERROR_FIELD_NUMBER: _ClassVar[int]
    CODE_FIELD_NUMBER: _ClassVar[int]
    SCORE_FIELD_NUMBER: _ClassVar[int]
    kind: CheckKind
    target: str
    origin: str
    span: Span
    passed: bool
    expected: str
    actual: str
    diff: str
    error: str
    code: str
    score: Score
    def __init__(self, kind: _Optional[_Union[CheckKind, str]] = ..., target: _Optional[str] = ..., origin: _Optional[str] = ..., span: _Optional[_Union[Span, _Mapping]] = ..., passed: _Optional[bool] = ..., expected: _Optional[str] = ..., actual: _Optional[str] = ..., diff: _Optional[str] = ..., error: _Optional[str] = ..., code: _Optional[str] = ..., score: _Optional[_Union[Score, _Mapping]] = ...) -> None: ...

class Score(_message.Message):
    __slots__ = ("scorer", "value", "verdict", "reason", "raw", "threshold", "weight", "gates")
    SCORER_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    VERDICT_FIELD_NUMBER: _ClassVar[int]
    REASON_FIELD_NUMBER: _ClassVar[int]
    RAW_FIELD_NUMBER: _ClassVar[int]
    THRESHOLD_FIELD_NUMBER: _ClassVar[int]
    WEIGHT_FIELD_NUMBER: _ClassVar[int]
    GATES_FIELD_NUMBER: _ClassVar[int]
    scorer: str
    value: float
    verdict: ScoreVerdict
    reason: str
    raw: str
    threshold: float
    weight: float
    gates: bool
    def __init__(self, scorer: _Optional[str] = ..., value: _Optional[float] = ..., verdict: _Optional[_Union[ScoreVerdict, str]] = ..., reason: _Optional[str] = ..., raw: _Optional[str] = ..., threshold: _Optional[float] = ..., weight: _Optional[float] = ..., gates: _Optional[bool] = ...) -> None: ...

class Test(_message.Message):
    __slots__ = ("id", "label", "example_row", "repeat_index", "status", "attempts", "duration_ms", "failure", "blocked_by", "skip_reason", "checks", "exchanges", "reason", "cell")
    ID_FIELD_NUMBER: _ClassVar[int]
    LABEL_FIELD_NUMBER: _ClassVar[int]
    EXAMPLE_ROW_FIELD_NUMBER: _ClassVar[int]
    REPEAT_INDEX_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    ATTEMPTS_FIELD_NUMBER: _ClassVar[int]
    DURATION_MS_FIELD_NUMBER: _ClassVar[int]
    FAILURE_FIELD_NUMBER: _ClassVar[int]
    BLOCKED_BY_FIELD_NUMBER: _ClassVar[int]
    SKIP_REASON_FIELD_NUMBER: _ClassVar[int]
    CHECKS_FIELD_NUMBER: _ClassVar[int]
    EXCHANGES_FIELD_NUMBER: _ClassVar[int]
    REASON_FIELD_NUMBER: _ClassVar[int]
    CELL_FIELD_NUMBER: _ClassVar[int]
    id: str
    label: str
    example_row: int
    repeat_index: int
    status: TestStatus
    attempts: int
    duration_ms: float
    failure: Failure
    blocked_by: str
    skip_reason: str
    checks: _containers.RepeatedCompositeFieldContainer[Check]
    exchanges: _containers.RepeatedCompositeFieldContainer[Exchange]
    reason: str
    cell: int
    def __init__(self, id: _Optional[str] = ..., label: _Optional[str] = ..., example_row: _Optional[int] = ..., repeat_index: _Optional[int] = ..., status: _Optional[_Union[TestStatus, str]] = ..., attempts: _Optional[int] = ..., duration_ms: _Optional[float] = ..., failure: _Optional[_Union[Failure, _Mapping]] = ..., blocked_by: _Optional[str] = ..., skip_reason: _Optional[str] = ..., checks: _Optional[_Iterable[_Union[Check, _Mapping]]] = ..., exchanges: _Optional[_Iterable[_Union[Exchange, _Mapping]]] = ..., reason: _Optional[str] = ..., cell: _Optional[int] = ...) -> None: ...

class TagRollup(_message.Message):
    __slots__ = ("namespace", "rows")
    NAMESPACE_FIELD_NUMBER: _ClassVar[int]
    ROWS_FIELD_NUMBER: _ClassVar[int]
    namespace: str
    rows: _containers.RepeatedCompositeFieldContainer[TagRow]
    def __init__(self, namespace: _Optional[str] = ..., rows: _Optional[_Iterable[_Union[TagRow, _Mapping]]] = ...) -> None: ...

class KnownTag(_message.Message):
    __slots__ = ("tag", "title", "link")
    TAG_FIELD_NUMBER: _ClassVar[int]
    TITLE_FIELD_NUMBER: _ClassVar[int]
    LINK_FIELD_NUMBER: _ClassVar[int]
    tag: str
    title: str
    link: str
    def __init__(self, tag: _Optional[str] = ..., title: _Optional[str] = ..., link: _Optional[str] = ...) -> None: ...

class TagRow(_message.Message):
    __slots__ = ("tag", "title", "tests", "totals")
    TAG_FIELD_NUMBER: _ClassVar[int]
    TITLE_FIELD_NUMBER: _ClassVar[int]
    TESTS_FIELD_NUMBER: _ClassVar[int]
    TOTALS_FIELD_NUMBER: _ClassVar[int]
    tag: str
    title: str
    tests: int
    totals: Totals
    def __init__(self, tag: _Optional[str] = ..., title: _Optional[str] = ..., tests: _Optional[int] = ..., totals: _Optional[_Union[Totals, _Mapping]] = ...) -> None: ...

class Run(_message.Message):
    __slots__ = ("id", "kind", "started_ms", "finished_ms", "profiles", "selector", "seed", "git_commit", "git_branch", "vc_version", "status", "totals", "call", "schedule")
    ID_FIELD_NUMBER: _ClassVar[int]
    KIND_FIELD_NUMBER: _ClassVar[int]
    STARTED_MS_FIELD_NUMBER: _ClassVar[int]
    FINISHED_MS_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SELECTOR_FIELD_NUMBER: _ClassVar[int]
    SEED_FIELD_NUMBER: _ClassVar[int]
    GIT_COMMIT_FIELD_NUMBER: _ClassVar[int]
    GIT_BRANCH_FIELD_NUMBER: _ClassVar[int]
    VC_VERSION_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    TOTALS_FIELD_NUMBER: _ClassVar[int]
    CALL_FIELD_NUMBER: _ClassVar[int]
    SCHEDULE_FIELD_NUMBER: _ClassVar[int]
    id: int
    kind: str
    started_ms: int
    finished_ms: int
    profiles: _containers.RepeatedScalarFieldContainer[str]
    selector: str
    seed: int
    git_commit: str
    git_branch: str
    vc_version: str
    status: RunStatus
    totals: Totals
    call: CallSummary
    schedule: str
    def __init__(self, id: _Optional[int] = ..., kind: _Optional[str] = ..., started_ms: _Optional[int] = ..., finished_ms: _Optional[int] = ..., profiles: _Optional[_Iterable[str]] = ..., selector: _Optional[str] = ..., seed: _Optional[int] = ..., git_commit: _Optional[str] = ..., git_branch: _Optional[str] = ..., vc_version: _Optional[str] = ..., status: _Optional[_Union[RunStatus, str]] = ..., totals: _Optional[_Union[Totals, _Mapping]] = ..., call: _Optional[_Union[CallSummary, _Mapping]] = ..., schedule: _Optional[str] = ...) -> None: ...

class CallSummary(_message.Message):
    __slots__ = ("method", "url", "status")
    METHOD_FIELD_NUMBER: _ClassVar[int]
    URL_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    method: str
    url: str
    status: int
    def __init__(self, method: _Optional[str] = ..., url: _Optional[str] = ..., status: _Optional[int] = ...) -> None: ...

class Summary(_message.Message):
    __slots__ = ("test", "status", "cells", "failure", "planned", "ran", "total", "picked", "narrowed")
    TEST_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    CELLS_FIELD_NUMBER: _ClassVar[int]
    FAILURE_FIELD_NUMBER: _ClassVar[int]
    PLANNED_FIELD_NUMBER: _ClassVar[int]
    RAN_FIELD_NUMBER: _ClassVar[int]
    TOTAL_FIELD_NUMBER: _ClassVar[int]
    PICKED_FIELD_NUMBER: _ClassVar[int]
    NARROWED_FIELD_NUMBER: _ClassVar[int]
    test: str
    status: SummaryStatus
    cells: _containers.RepeatedCompositeFieldContainer[CellSummary]
    failure: Failure
    planned: int
    ran: int
    total: int
    picked: bool
    narrowed: bool
    def __init__(self, test: _Optional[str] = ..., status: _Optional[_Union[SummaryStatus, str]] = ..., cells: _Optional[_Iterable[_Union[CellSummary, _Mapping]]] = ..., failure: _Optional[_Union[Failure, _Mapping]] = ..., planned: _Optional[int] = ..., ran: _Optional[int] = ..., total: _Optional[int] = ..., picked: _Optional[bool] = ..., narrowed: _Optional[bool] = ...) -> None: ...

class CellSummary(_message.Message):
    __slots__ = ("cell", "label", "entries", "metrics", "gates")
    CELL_FIELD_NUMBER: _ClassVar[int]
    LABEL_FIELD_NUMBER: _ClassVar[int]
    ENTRIES_FIELD_NUMBER: _ClassVar[int]
    METRICS_FIELD_NUMBER: _ClassVar[int]
    GATES_FIELD_NUMBER: _ClassVar[int]
    cell: int
    label: str
    entries: _containers.RepeatedCompositeFieldContainer[EntrySummary]
    metrics: _containers.RepeatedCompositeFieldContainer[MetricSummary]
    gates: _containers.RepeatedCompositeFieldContainer[SummaryGate]
    def __init__(self, cell: _Optional[int] = ..., label: _Optional[str] = ..., entries: _Optional[_Iterable[_Union[EntrySummary, _Mapping]]] = ..., metrics: _Optional[_Iterable[_Union[MetricSummary, _Mapping]]] = ..., gates: _Optional[_Iterable[_Union[SummaryGate, _Mapping]]] = ...) -> None: ...

class EntrySummary(_message.Message):
    __slots__ = ("label", "counts", "stats", "groups", "shares")
    LABEL_FIELD_NUMBER: _ClassVar[int]
    COUNTS_FIELD_NUMBER: _ClassVar[int]
    STATS_FIELD_NUMBER: _ClassVar[int]
    GROUPS_FIELD_NUMBER: _ClassVar[int]
    SHARES_FIELD_NUMBER: _ClassVar[int]
    label: str
    counts: SampleCounts
    stats: _containers.RepeatedCompositeFieldContainer[Stat]
    groups: _containers.RepeatedCompositeFieldContainer[SummaryPart]
    shares: _containers.RepeatedCompositeFieldContainer[SummaryPart]
    def __init__(self, label: _Optional[str] = ..., counts: _Optional[_Union[SampleCounts, _Mapping]] = ..., stats: _Optional[_Iterable[_Union[Stat, _Mapping]]] = ..., groups: _Optional[_Iterable[_Union[SummaryPart, _Mapping]]] = ..., shares: _Optional[_Iterable[_Union[SummaryPart, _Mapping]]] = ...) -> None: ...

class SampleCounts(_message.Message):
    __slots__ = ("rows", "samples", "unknown", "error", "missing", "short", "unlabelled", "clusters", "ungrouped", "overlapping")
    ROWS_FIELD_NUMBER: _ClassVar[int]
    SAMPLES_FIELD_NUMBER: _ClassVar[int]
    UNKNOWN_FIELD_NUMBER: _ClassVar[int]
    ERROR_FIELD_NUMBER: _ClassVar[int]
    MISSING_FIELD_NUMBER: _ClassVar[int]
    SHORT_FIELD_NUMBER: _ClassVar[int]
    UNLABELLED_FIELD_NUMBER: _ClassVar[int]
    CLUSTERS_FIELD_NUMBER: _ClassVar[int]
    UNGROUPED_FIELD_NUMBER: _ClassVar[int]
    OVERLAPPING_FIELD_NUMBER: _ClassVar[int]
    rows: int
    samples: int
    unknown: int
    error: int
    missing: int
    short: int
    unlabelled: int
    clusters: int
    ungrouped: int
    overlapping: int
    def __init__(self, rows: _Optional[int] = ..., samples: _Optional[int] = ..., unknown: _Optional[int] = ..., error: _Optional[int] = ..., missing: _Optional[int] = ..., short: _Optional[int] = ..., unlabelled: _Optional[int] = ..., clusters: _Optional[int] = ..., ungrouped: _Optional[int] = ..., overlapping: _Optional[int] = ...) -> None: ...

class Stat(_message.Message):
    __slots__ = ("reducer", "value", "lo", "hi", "se", "n_eff", "k", "df", "pairs", "r")
    REDUCER_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    LO_FIELD_NUMBER: _ClassVar[int]
    HI_FIELD_NUMBER: _ClassVar[int]
    SE_FIELD_NUMBER: _ClassVar[int]
    N_EFF_FIELD_NUMBER: _ClassVar[int]
    K_FIELD_NUMBER: _ClassVar[int]
    DF_FIELD_NUMBER: _ClassVar[int]
    PAIRS_FIELD_NUMBER: _ClassVar[int]
    R_FIELD_NUMBER: _ClassVar[int]
    reducer: str
    value: float
    lo: float
    hi: float
    se: float
    n_eff: float
    k: int
    df: int
    pairs: int
    r: float
    def __init__(self, reducer: _Optional[str] = ..., value: _Optional[float] = ..., lo: _Optional[float] = ..., hi: _Optional[float] = ..., se: _Optional[float] = ..., n_eff: _Optional[float] = ..., k: _Optional[int] = ..., df: _Optional[int] = ..., pairs: _Optional[int] = ..., r: _Optional[float] = ...) -> None: ...

class SummaryPart(_message.Message):
    __slots__ = ("name", "stat", "title")
    NAME_FIELD_NUMBER: _ClassVar[int]
    STAT_FIELD_NUMBER: _ClassVar[int]
    TITLE_FIELD_NUMBER: _ClassVar[int]
    name: str
    stat: Stat
    title: str
    def __init__(self, name: _Optional[str] = ..., stat: _Optional[_Union[Stat, _Mapping]] = ..., title: _Optional[str] = ...) -> None: ...

class MetricSummary(_message.Message):
    __slots__ = ("metric", "value", "calls", "of")
    METRIC_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    CALLS_FIELD_NUMBER: _ClassVar[int]
    OF_FIELD_NUMBER: _ClassVar[int]
    metric: str
    value: float
    calls: int
    of: int
    def __init__(self, metric: _Optional[str] = ..., value: _Optional[float] = ..., calls: _Optional[int] = ..., of: _Optional[int] = ...) -> None: ...

class SummaryGate(_message.Message):
    __slots__ = ("target", "expected", "judged", "actual", "verdict", "code")
    TARGET_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_FIELD_NUMBER: _ClassVar[int]
    JUDGED_FIELD_NUMBER: _ClassVar[int]
    ACTUAL_FIELD_NUMBER: _ClassVar[int]
    VERDICT_FIELD_NUMBER: _ClassVar[int]
    CODE_FIELD_NUMBER: _ClassVar[int]
    target: str
    expected: str
    judged: GateJudged
    actual: float
    verdict: GateVerdict
    code: str
    def __init__(self, target: _Optional[str] = ..., expected: _Optional[str] = ..., judged: _Optional[_Union[GateJudged, str]] = ..., actual: _Optional[float] = ..., verdict: _Optional[_Union[GateVerdict, str]] = ..., code: _Optional[str] = ...) -> None: ...

class Transcript(_message.Message):
    __slots__ = ("stopped", "elapsed_ms", "opening", "turns", "usage", "cost", "user")
    STOPPED_FIELD_NUMBER: _ClassVar[int]
    ELAPSED_MS_FIELD_NUMBER: _ClassVar[int]
    OPENING_FIELD_NUMBER: _ClassVar[int]
    TURNS_FIELD_NUMBER: _ClassVar[int]
    USAGE_FIELD_NUMBER: _ClassVar[int]
    COST_FIELD_NUMBER: _ClassVar[int]
    USER_FIELD_NUMBER: _ClassVar[int]
    stopped: str
    elapsed_ms: int
    opening: str
    turns: _containers.RepeatedCompositeFieldContainer[TranscriptTurn]
    usage: str
    cost: float
    user: UserSpend
    def __init__(self, stopped: _Optional[str] = ..., elapsed_ms: _Optional[int] = ..., opening: _Optional[str] = ..., turns: _Optional[_Iterable[_Union[TranscriptTurn, _Mapping]]] = ..., usage: _Optional[str] = ..., cost: _Optional[float] = ..., user: _Optional[_Union[UserSpend, _Mapping]] = ...) -> None: ...

class TranscriptTurn(_message.Message):
    __slots__ = ("exchange", "text", "finish_reason", "model", "elapsed_ms", "first_token_ms", "usage", "cost", "tools", "user")
    EXCHANGE_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    FINISH_REASON_FIELD_NUMBER: _ClassVar[int]
    MODEL_FIELD_NUMBER: _ClassVar[int]
    ELAPSED_MS_FIELD_NUMBER: _ClassVar[int]
    FIRST_TOKEN_MS_FIELD_NUMBER: _ClassVar[int]
    USAGE_FIELD_NUMBER: _ClassVar[int]
    COST_FIELD_NUMBER: _ClassVar[int]
    TOOLS_FIELD_NUMBER: _ClassVar[int]
    USER_FIELD_NUMBER: _ClassVar[int]
    exchange: int
    text: str
    finish_reason: str
    model: str
    elapsed_ms: int
    first_token_ms: int
    usage: str
    cost: float
    tools: _containers.RepeatedCompositeFieldContainer[ToolRecord]
    user: UserLine
    def __init__(self, exchange: _Optional[int] = ..., text: _Optional[str] = ..., finish_reason: _Optional[str] = ..., model: _Optional[str] = ..., elapsed_ms: _Optional[int] = ..., first_token_ms: _Optional[int] = ..., usage: _Optional[str] = ..., cost: _Optional[float] = ..., tools: _Optional[_Iterable[_Union[ToolRecord, _Mapping]]] = ..., user: _Optional[_Union[UserLine, _Mapping]] = ...) -> None: ...

class ToolRecord(_message.Message):
    __slots__ = ("id", "name", "args", "result", "error", "kind", "exchange")
    ID_FIELD_NUMBER: _ClassVar[int]
    NAME_FIELD_NUMBER: _ClassVar[int]
    ARGS_FIELD_NUMBER: _ClassVar[int]
    RESULT_FIELD_NUMBER: _ClassVar[int]
    ERROR_FIELD_NUMBER: _ClassVar[int]
    KIND_FIELD_NUMBER: _ClassVar[int]
    EXCHANGE_FIELD_NUMBER: _ClassVar[int]
    id: str
    name: str
    args: str
    result: str
    error: str
    kind: str
    exchange: int
    def __init__(self, id: _Optional[str] = ..., name: _Optional[str] = ..., args: _Optional[str] = ..., result: _Optional[str] = ..., error: _Optional[str] = ..., kind: _Optional[str] = ..., exchange: _Optional[int] = ...) -> None: ...

class UserLine(_message.Message):
    __slots__ = ("text", "usage", "cost")
    TEXT_FIELD_NUMBER: _ClassVar[int]
    USAGE_FIELD_NUMBER: _ClassVar[int]
    COST_FIELD_NUMBER: _ClassVar[int]
    text: str
    usage: str
    cost: float
    def __init__(self, text: _Optional[str] = ..., usage: _Optional[str] = ..., cost: _Optional[float] = ...) -> None: ...

class UserSpend(_message.Message):
    __slots__ = ("turns", "usage", "cost")
    TURNS_FIELD_NUMBER: _ClassVar[int]
    USAGE_FIELD_NUMBER: _ClassVar[int]
    COST_FIELD_NUMBER: _ClassVar[int]
    turns: int
    usage: str
    cost: float
    def __init__(self, turns: _Optional[int] = ..., usage: _Optional[str] = ..., cost: _Optional[float] = ...) -> None: ...
