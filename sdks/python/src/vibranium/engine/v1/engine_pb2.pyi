from vibranium.engine.v1 import events_pb2 as _events_pb2
from vibranium.results.v1 import results_pb2 as _results_pb2
from google.protobuf.internal import containers as _containers
from google.protobuf.internal import enum_type_wrapper as _enum_type_wrapper
from google.protobuf import descriptor as _descriptor
from google.protobuf import message as _message
from collections.abc import Iterable as _Iterable, Mapping as _Mapping
from typing import ClassVar as _ClassVar, Optional as _Optional, Union as _Union

DESCRIPTOR: _descriptor.FileDescriptor

class Shell(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    SHELL_UNSPECIFIED: _ClassVar[Shell]
    SHELL_BROWSER: _ClassVar[Shell]
    SHELL_DESKTOP: _ClassVar[Shell]

class ShellAction(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    SHELL_ACTION_UNSPECIFIED: _ClassVar[ShellAction]
    SHELL_ACTION_OPEN_PROJECT: _ClassVar[ShellAction]
    SHELL_ACTION_NEW_PROJECT: _ClassVar[ShellAction]
    SHELL_ACTION_OPEN_SCRATCHPAD: _ClassVar[ShellAction]
    SHELL_ACTION_OPEN_RECENT: _ClassVar[ShellAction]

class DefinitionKind(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    DEFINITION_KIND_UNSPECIFIED: _ClassVar[DefinitionKind]
    DEFINITION_KIND_TESTS: _ClassVar[DefinitionKind]
    DEFINITION_KIND_APIS: _ClassVar[DefinitionKind]
    DEFINITION_KIND_FILES: _ClassVar[DefinitionKind]

class Severity(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    SEVERITY_UNSPECIFIED: _ClassVar[Severity]
    SEVERITY_INFO: _ClassVar[Severity]
    SEVERITY_WARNING: _ClassVar[Severity]
    SEVERITY_ERROR: _ClassVar[Severity]

class CancelLevel(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    CANCEL_LEVEL_UNSPECIFIED: _ClassVar[CancelLevel]
    CANCEL_LEVEL_STOP: _ClassVar[CancelLevel]
    CANCEL_LEVEL_ABANDON: _ClassVar[CancelLevel]

class LoadEnding(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    LOAD_ENDING_UNSPECIFIED: _ClassVar[LoadEnding]
    LOAD_ENDING_FINISHED: _ClassVar[LoadEnding]
    LOAD_ENDING_ABORTED: _ClassVar[LoadEnding]
    LOAD_ENDING_CANCELLED: _ClassVar[LoadEnding]
    LOAD_ENDING_BLOCKED: _ClassVar[LoadEnding]

class EditOp(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    EDIT_OP_UNSPECIFIED: _ClassVar[EditOp]
    EDIT_OP_SET: _ClassVar[EditOp]
    EDIT_OP_REMOVE: _ClassVar[EditOp]
    EDIT_OP_INSERT: _ClassVar[EditOp]
    EDIT_OP_MOVE: _ClassVar[EditOp]

class ApprovalStatus(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    APPROVAL_STATUS_UNSPECIFIED: _ClassVar[ApprovalStatus]
    APPROVAL_STATUS_PENDING: _ClassVar[ApprovalStatus]
    APPROVAL_STATUS_APPROVED: _ClassVar[ApprovalStatus]
    APPROVAL_STATUS_DENIED: _ClassVar[ApprovalStatus]
    APPROVAL_STATUS_EXPIRED: _ClassVar[ApprovalStatus]

class Verdict(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    VERDICT_UNSPECIFIED: _ClassVar[Verdict]
    VERDICT_APPROVE: _ClassVar[Verdict]
    VERDICT_ALWAYS_ALLOW: _ClassVar[Verdict]
    VERDICT_DENY: _ClassVar[Verdict]

class CompletionKind(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    COMPLETION_KIND_UNSPECIFIED: _ClassVar[CompletionKind]
    COMPLETION_KIND_KEY: _ClassVar[CompletionKind]
    COMPLETION_KIND_VALUE: _ClassVar[CompletionKind]
    COMPLETION_KIND_REFERENCE: _ClassVar[CompletionKind]
    COMPLETION_KIND_VAR: _ClassVar[CompletionKind]
    COMPLETION_KIND_MATCHER: _ClassVar[CompletionKind]

class VcsChange(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    VCS_CHANGE_UNSPECIFIED: _ClassVar[VcsChange]
    VCS_CHANGE_ADDED: _ClassVar[VcsChange]
    VCS_CHANGE_MODIFIED: _ClassVar[VcsChange]
    VCS_CHANGE_DELETED: _ClassVar[VcsChange]
    VCS_CHANGE_UNTRACKED: _ClassVar[VcsChange]
    VCS_CHANGE_CONFLICTED: _ClassVar[VcsChange]
SHELL_UNSPECIFIED: Shell
SHELL_BROWSER: Shell
SHELL_DESKTOP: Shell
SHELL_ACTION_UNSPECIFIED: ShellAction
SHELL_ACTION_OPEN_PROJECT: ShellAction
SHELL_ACTION_NEW_PROJECT: ShellAction
SHELL_ACTION_OPEN_SCRATCHPAD: ShellAction
SHELL_ACTION_OPEN_RECENT: ShellAction
DEFINITION_KIND_UNSPECIFIED: DefinitionKind
DEFINITION_KIND_TESTS: DefinitionKind
DEFINITION_KIND_APIS: DefinitionKind
DEFINITION_KIND_FILES: DefinitionKind
SEVERITY_UNSPECIFIED: Severity
SEVERITY_INFO: Severity
SEVERITY_WARNING: Severity
SEVERITY_ERROR: Severity
CANCEL_LEVEL_UNSPECIFIED: CancelLevel
CANCEL_LEVEL_STOP: CancelLevel
CANCEL_LEVEL_ABANDON: CancelLevel
LOAD_ENDING_UNSPECIFIED: LoadEnding
LOAD_ENDING_FINISHED: LoadEnding
LOAD_ENDING_ABORTED: LoadEnding
LOAD_ENDING_CANCELLED: LoadEnding
LOAD_ENDING_BLOCKED: LoadEnding
EDIT_OP_UNSPECIFIED: EditOp
EDIT_OP_SET: EditOp
EDIT_OP_REMOVE: EditOp
EDIT_OP_INSERT: EditOp
EDIT_OP_MOVE: EditOp
APPROVAL_STATUS_UNSPECIFIED: ApprovalStatus
APPROVAL_STATUS_PENDING: ApprovalStatus
APPROVAL_STATUS_APPROVED: ApprovalStatus
APPROVAL_STATUS_DENIED: ApprovalStatus
APPROVAL_STATUS_EXPIRED: ApprovalStatus
VERDICT_UNSPECIFIED: Verdict
VERDICT_APPROVE: Verdict
VERDICT_ALWAYS_ALLOW: Verdict
VERDICT_DENY: Verdict
COMPLETION_KIND_UNSPECIFIED: CompletionKind
COMPLETION_KIND_KEY: CompletionKind
COMPLETION_KIND_VALUE: CompletionKind
COMPLETION_KIND_REFERENCE: CompletionKind
COMPLETION_KIND_VAR: CompletionKind
COMPLETION_KIND_MATCHER: CompletionKind
VCS_CHANGE_UNSPECIFIED: VcsChange
VCS_CHANGE_ADDED: VcsChange
VCS_CHANGE_MODIFIED: VcsChange
VCS_CHANGE_DELETED: VcsChange
VCS_CHANGE_UNTRACKED: VcsChange
VCS_CHANGE_CONFLICTED: VcsChange

class Selection(_message.Message):
    __slots__ = ("ids", "paths", "tags", "grep", "changed", "include_skipped")
    IDS_FIELD_NUMBER: _ClassVar[int]
    PATHS_FIELD_NUMBER: _ClassVar[int]
    TAGS_FIELD_NUMBER: _ClassVar[int]
    GREP_FIELD_NUMBER: _ClassVar[int]
    CHANGED_FIELD_NUMBER: _ClassVar[int]
    INCLUDE_SKIPPED_FIELD_NUMBER: _ClassVar[int]
    ids: _containers.RepeatedScalarFieldContainer[str]
    paths: _containers.RepeatedScalarFieldContainer[str]
    tags: _containers.RepeatedScalarFieldContainer[str]
    grep: str
    changed: str
    include_skipped: bool
    def __init__(self, ids: _Optional[_Iterable[str]] = ..., paths: _Optional[_Iterable[str]] = ..., tags: _Optional[_Iterable[str]] = ..., grep: _Optional[str] = ..., changed: _Optional[str] = ..., include_skipped: _Optional[bool] = ...) -> None: ...

class GetProjectRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class GetProjectResponse(_message.Message):
    __slots__ = ("name", "profiles", "default_profile", "vc_version", "auths", "configured", "scratchpad", "shell", "recent", "active_profiles")
    NAME_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    DEFAULT_PROFILE_FIELD_NUMBER: _ClassVar[int]
    VC_VERSION_FIELD_NUMBER: _ClassVar[int]
    AUTHS_FIELD_NUMBER: _ClassVar[int]
    CONFIGURED_FIELD_NUMBER: _ClassVar[int]
    SCRATCHPAD_FIELD_NUMBER: _ClassVar[int]
    SHELL_FIELD_NUMBER: _ClassVar[int]
    RECENT_FIELD_NUMBER: _ClassVar[int]
    ACTIVE_PROFILES_FIELD_NUMBER: _ClassVar[int]
    name: str
    profiles: _containers.RepeatedScalarFieldContainer[str]
    default_profile: str
    vc_version: str
    auths: _containers.RepeatedScalarFieldContainer[str]
    configured: bool
    scratchpad: bool
    shell: Shell
    recent: _containers.RepeatedCompositeFieldContainer[RecentProject]
    active_profiles: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, name: _Optional[str] = ..., profiles: _Optional[_Iterable[str]] = ..., default_profile: _Optional[str] = ..., vc_version: _Optional[str] = ..., auths: _Optional[_Iterable[str]] = ..., configured: _Optional[bool] = ..., scratchpad: _Optional[bool] = ..., shell: _Optional[_Union[Shell, str]] = ..., recent: _Optional[_Iterable[_Union[RecentProject, _Mapping]]] = ..., active_profiles: _Optional[_Iterable[str]] = ...) -> None: ...

class RecentProject(_message.Message):
    __slots__ = ("name", "path")
    NAME_FIELD_NUMBER: _ClassVar[int]
    PATH_FIELD_NUMBER: _ClassVar[int]
    name: str
    path: str
    def __init__(self, name: _Optional[str] = ..., path: _Optional[str] = ...) -> None: ...

class RequestShellRequest(_message.Message):
    __slots__ = ("action", "recent", "then_view")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    RECENT_FIELD_NUMBER: _ClassVar[int]
    THEN_VIEW_FIELD_NUMBER: _ClassVar[int]
    action: ShellAction
    recent: int
    then_view: str
    def __init__(self, action: _Optional[_Union[ShellAction, str]] = ..., recent: _Optional[int] = ..., then_view: _Optional[str] = ...) -> None: ...

class RequestShellResponse(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class ListScratchpadSecretsRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class ScratchpadSecret(_message.Message):
    __slots__ = ("name", "stored")
    NAME_FIELD_NUMBER: _ClassVar[int]
    STORED_FIELD_NUMBER: _ClassVar[int]
    name: str
    stored: bool
    def __init__(self, name: _Optional[str] = ..., stored: _Optional[bool] = ...) -> None: ...

class ListScratchpadSecretsResponse(_message.Message):
    __slots__ = ("secrets", "lifetime")
    SECRETS_FIELD_NUMBER: _ClassVar[int]
    LIFETIME_FIELD_NUMBER: _ClassVar[int]
    secrets: _containers.RepeatedCompositeFieldContainer[ScratchpadSecret]
    lifetime: str
    def __init__(self, secrets: _Optional[_Iterable[_Union[ScratchpadSecret, _Mapping]]] = ..., lifetime: _Optional[str] = ...) -> None: ...

class SetSecretRequest(_message.Message):
    __slots__ = ("name", "value")
    NAME_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    name: str
    value: str
    def __init__(self, name: _Optional[str] = ..., value: _Optional[str] = ...) -> None: ...

class SetSecretResponse(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class RemoveSecretsRequest(_message.Message):
    __slots__ = ("names", "all")
    NAMES_FIELD_NUMBER: _ClassVar[int]
    ALL_FIELD_NUMBER: _ClassVar[int]
    names: _containers.RepeatedScalarFieldContainer[str]
    all: bool
    def __init__(self, names: _Optional[_Iterable[str]] = ..., all: _Optional[bool] = ...) -> None: ...

class RemoveSecretsResponse(_message.Message):
    __slots__ = ("removed", "kept")
    REMOVED_FIELD_NUMBER: _ClassVar[int]
    KEPT_FIELD_NUMBER: _ClassVar[int]
    removed: _containers.RepeatedScalarFieldContainer[str]
    kept: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, removed: _Optional[_Iterable[str]] = ..., kept: _Optional[_Iterable[str]] = ...) -> None: ...

class ListDefinitionsRequest(_message.Message):
    __slots__ = ("kind", "selection", "skipped")
    KIND_FIELD_NUMBER: _ClassVar[int]
    SELECTION_FIELD_NUMBER: _ClassVar[int]
    SKIPPED_FIELD_NUMBER: _ClassVar[int]
    kind: DefinitionKind
    selection: Selection
    skipped: bool
    def __init__(self, kind: _Optional[_Union[DefinitionKind, str]] = ..., selection: _Optional[_Union[Selection, _Mapping]] = ..., skipped: _Optional[bool] = ...) -> None: ...

class Definition(_message.Message):
    __slots__ = ("id", "name", "path", "tags", "skipped", "span", "calls", "steps", "vars", "skip_reason", "skip_until", "skip_expired", "known_tags")
    ID_FIELD_NUMBER: _ClassVar[int]
    NAME_FIELD_NUMBER: _ClassVar[int]
    PATH_FIELD_NUMBER: _ClassVar[int]
    TAGS_FIELD_NUMBER: _ClassVar[int]
    SKIPPED_FIELD_NUMBER: _ClassVar[int]
    SPAN_FIELD_NUMBER: _ClassVar[int]
    CALLS_FIELD_NUMBER: _ClassVar[int]
    STEPS_FIELD_NUMBER: _ClassVar[int]
    VARS_FIELD_NUMBER: _ClassVar[int]
    SKIP_REASON_FIELD_NUMBER: _ClassVar[int]
    SKIP_UNTIL_FIELD_NUMBER: _ClassVar[int]
    SKIP_EXPIRED_FIELD_NUMBER: _ClassVar[int]
    KNOWN_TAGS_FIELD_NUMBER: _ClassVar[int]
    id: str
    name: str
    path: str
    tags: _containers.RepeatedScalarFieldContainer[str]
    skipped: bool
    span: _results_pb2.Span
    calls: _containers.RepeatedCompositeFieldContainer[ApiCall]
    steps: int
    vars: _containers.RepeatedScalarFieldContainer[str]
    skip_reason: str
    skip_until: str
    skip_expired: bool
    known_tags: _containers.RepeatedCompositeFieldContainer[_results_pb2.KnownTag]
    def __init__(self, id: _Optional[str] = ..., name: _Optional[str] = ..., path: _Optional[str] = ..., tags: _Optional[_Iterable[str]] = ..., skipped: _Optional[bool] = ..., span: _Optional[_Union[_results_pb2.Span, _Mapping]] = ..., calls: _Optional[_Iterable[_Union[ApiCall, _Mapping]]] = ..., steps: _Optional[int] = ..., vars: _Optional[_Iterable[str]] = ..., skip_reason: _Optional[str] = ..., skip_until: _Optional[str] = ..., skip_expired: _Optional[bool] = ..., known_tags: _Optional[_Iterable[_Union[_results_pb2.KnownTag, _Mapping]]] = ...) -> None: ...

class ApiCall(_message.Message):
    __slots__ = ("api", "method", "path")
    API_FIELD_NUMBER: _ClassVar[int]
    METHOD_FIELD_NUMBER: _ClassVar[int]
    PATH_FIELD_NUMBER: _ClassVar[int]
    api: str
    method: str
    path: str
    def __init__(self, api: _Optional[str] = ..., method: _Optional[str] = ..., path: _Optional[str] = ...) -> None: ...

class ListDefinitionsResponse(_message.Message):
    __slots__ = ("definitions", "notices")
    DEFINITIONS_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    definitions: _containers.RepeatedCompositeFieldContainer[Definition]
    notices: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, definitions: _Optional[_Iterable[_Union[Definition, _Mapping]]] = ..., notices: _Optional[_Iterable[str]] = ...) -> None: ...

class CheckRequest(_message.Message):
    __slots__ = ("paths", "overlay")
    class OverlayEntry(_message.Message):
        __slots__ = ("key", "value")
        KEY_FIELD_NUMBER: _ClassVar[int]
        VALUE_FIELD_NUMBER: _ClassVar[int]
        key: str
        value: str
        def __init__(self, key: _Optional[str] = ..., value: _Optional[str] = ...) -> None: ...
    PATHS_FIELD_NUMBER: _ClassVar[int]
    OVERLAY_FIELD_NUMBER: _ClassVar[int]
    paths: _containers.RepeatedScalarFieldContainer[str]
    overlay: _containers.ScalarMap[str, str]
    def __init__(self, paths: _Optional[_Iterable[str]] = ..., overlay: _Optional[_Mapping[str, str]] = ...) -> None: ...

class Label(_message.Message):
    __slots__ = ("span", "text")
    SPAN_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    span: _results_pb2.Span
    text: str
    def __init__(self, span: _Optional[_Union[_results_pb2.Span, _Mapping]] = ..., text: _Optional[str] = ...) -> None: ...

class TextEdit(_message.Message):
    __slots__ = ("file", "start", "end", "new_text")
    FILE_FIELD_NUMBER: _ClassVar[int]
    START_FIELD_NUMBER: _ClassVar[int]
    END_FIELD_NUMBER: _ClassVar[int]
    NEW_TEXT_FIELD_NUMBER: _ClassVar[int]
    file: str
    start: int
    end: int
    new_text: str
    def __init__(self, file: _Optional[str] = ..., start: _Optional[int] = ..., end: _Optional[int] = ..., new_text: _Optional[str] = ...) -> None: ...

class Fix(_message.Message):
    __slots__ = ("title", "certain", "edits")
    TITLE_FIELD_NUMBER: _ClassVar[int]
    CERTAIN_FIELD_NUMBER: _ClassVar[int]
    EDITS_FIELD_NUMBER: _ClassVar[int]
    title: str
    certain: bool
    edits: _containers.RepeatedCompositeFieldContainer[TextEdit]
    def __init__(self, title: _Optional[str] = ..., certain: _Optional[bool] = ..., edits: _Optional[_Iterable[_Union[TextEdit, _Mapping]]] = ...) -> None: ...

class Diagnostic(_message.Message):
    __slots__ = ("code", "severity", "message", "primary", "secondary", "notes", "help", "fixes")
    CODE_FIELD_NUMBER: _ClassVar[int]
    SEVERITY_FIELD_NUMBER: _ClassVar[int]
    MESSAGE_FIELD_NUMBER: _ClassVar[int]
    PRIMARY_FIELD_NUMBER: _ClassVar[int]
    SECONDARY_FIELD_NUMBER: _ClassVar[int]
    NOTES_FIELD_NUMBER: _ClassVar[int]
    HELP_FIELD_NUMBER: _ClassVar[int]
    FIXES_FIELD_NUMBER: _ClassVar[int]
    code: str
    severity: Severity
    message: str
    primary: Label
    secondary: _containers.RepeatedCompositeFieldContainer[Label]
    notes: _containers.RepeatedScalarFieldContainer[str]
    help: _containers.RepeatedScalarFieldContainer[str]
    fixes: _containers.RepeatedCompositeFieldContainer[Fix]
    def __init__(self, code: _Optional[str] = ..., severity: _Optional[_Union[Severity, str]] = ..., message: _Optional[str] = ..., primary: _Optional[_Union[Label, _Mapping]] = ..., secondary: _Optional[_Iterable[_Union[Label, _Mapping]]] = ..., notes: _Optional[_Iterable[str]] = ..., help: _Optional[_Iterable[str]] = ..., fixes: _Optional[_Iterable[_Union[Fix, _Mapping]]] = ...) -> None: ...

class CheckResponse(_message.Message):
    __slots__ = ("diagnostics", "checked", "notices")
    DIAGNOSTICS_FIELD_NUMBER: _ClassVar[int]
    CHECKED_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    diagnostics: _containers.RepeatedCompositeFieldContainer[Diagnostic]
    checked: int
    notices: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, diagnostics: _Optional[_Iterable[_Union[Diagnostic, _Mapping]]] = ..., checked: _Optional[int] = ..., notices: _Optional[_Iterable[str]] = ...) -> None: ...

class PlanRequest(_message.Message):
    __slots__ = ("selection", "profiles", "sets", "repeat", "program")
    SELECTION_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    REPEAT_FIELD_NUMBER: _ClassVar[int]
    PROGRAM_FIELD_NUMBER: _ClassVar[int]
    selection: Selection
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    repeat: int
    program: str
    def __init__(self, selection: _Optional[_Union[Selection, _Mapping]] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ..., repeat: _Optional[int] = ..., program: _Optional[str] = ...) -> None: ...

class PlanResponse(_message.Message):
    __slots__ = ("line", "tree", "plan_json", "instances", "notices", "planned")
    LINE_FIELD_NUMBER: _ClassVar[int]
    TREE_FIELD_NUMBER: _ClassVar[int]
    PLAN_JSON_FIELD_NUMBER: _ClassVar[int]
    INSTANCES_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    PLANNED_FIELD_NUMBER: _ClassVar[int]
    line: str
    tree: str
    plan_json: str
    instances: int
    notices: _containers.RepeatedScalarFieldContainer[str]
    planned: _containers.RepeatedCompositeFieldContainer[_events_pb2.PlannedInstance]
    def __init__(self, line: _Optional[str] = ..., tree: _Optional[str] = ..., plan_json: _Optional[str] = ..., instances: _Optional[int] = ..., notices: _Optional[_Iterable[str]] = ..., planned: _Optional[_Iterable[_Union[_events_pb2.PlannedInstance, _Mapping]]] = ...) -> None: ...

class RunRequest(_message.Message):
    __slots__ = ("selection", "profiles", "sets", "repeat", "seed", "bail", "concurrency", "failed", "no_cache", "handle", "record", "strict", "reports", "out", "single_file", "program", "by_tag")
    SELECTION_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    REPEAT_FIELD_NUMBER: _ClassVar[int]
    SEED_FIELD_NUMBER: _ClassVar[int]
    BAIL_FIELD_NUMBER: _ClassVar[int]
    CONCURRENCY_FIELD_NUMBER: _ClassVar[int]
    FAILED_FIELD_NUMBER: _ClassVar[int]
    NO_CACHE_FIELD_NUMBER: _ClassVar[int]
    HANDLE_FIELD_NUMBER: _ClassVar[int]
    RECORD_FIELD_NUMBER: _ClassVar[int]
    STRICT_FIELD_NUMBER: _ClassVar[int]
    REPORTS_FIELD_NUMBER: _ClassVar[int]
    OUT_FIELD_NUMBER: _ClassVar[int]
    SINGLE_FILE_FIELD_NUMBER: _ClassVar[int]
    PROGRAM_FIELD_NUMBER: _ClassVar[int]
    BY_TAG_FIELD_NUMBER: _ClassVar[int]
    selection: Selection
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    repeat: int
    seed: int
    bail: bool
    concurrency: int
    failed: bool
    no_cache: bool
    handle: str
    record: bool
    strict: bool
    reports: _containers.RepeatedScalarFieldContainer[str]
    out: str
    single_file: bool
    program: str
    by_tag: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, selection: _Optional[_Union[Selection, _Mapping]] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ..., repeat: _Optional[int] = ..., seed: _Optional[int] = ..., bail: _Optional[bool] = ..., concurrency: _Optional[int] = ..., failed: _Optional[bool] = ..., no_cache: _Optional[bool] = ..., handle: _Optional[str] = ..., record: _Optional[bool] = ..., strict: _Optional[bool] = ..., reports: _Optional[_Iterable[str]] = ..., out: _Optional[str] = ..., single_file: _Optional[bool] = ..., program: _Optional[str] = ..., by_tag: _Optional[_Iterable[str]] = ...) -> None: ...

class CancelRequest(_message.Message):
    __slots__ = ("run", "level")
    RUN_FIELD_NUMBER: _ClassVar[int]
    LEVEL_FIELD_NUMBER: _ClassVar[int]
    run: str
    level: CancelLevel
    def __init__(self, run: _Optional[str] = ..., level: _Optional[_Union[CancelLevel, str]] = ...) -> None: ...

class CancelResponse(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class RunResponse(_message.Message):
    __slots__ = ("event",)
    EVENT_FIELD_NUMBER: _ClassVar[int]
    event: _events_pb2.RunEvent
    def __init__(self, event: _Optional[_Union[_events_pb2.RunEvent, _Mapping]] = ...) -> None: ...

class RunLoadRequest(_message.Message):
    __slots__ = ("scenario", "profiles", "sets", "seed", "handle")
    SCENARIO_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    SEED_FIELD_NUMBER: _ClassVar[int]
    HANDLE_FIELD_NUMBER: _ClassVar[int]
    scenario: str
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    seed: int
    handle: str
    def __init__(self, scenario: _Optional[str] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ..., seed: _Optional[int] = ..., handle: _Optional[str] = ...) -> None: ...

class RunLoadResponse(_message.Message):
    __slots__ = ("tick", "report")
    TICK_FIELD_NUMBER: _ClassVar[int]
    REPORT_FIELD_NUMBER: _ClassVar[int]
    tick: _events_pb2.LoadTick
    report: LoadReport
    def __init__(self, tick: _Optional[_Union[_events_pb2.LoadTick, _Mapping]] = ..., report: _Optional[_Union[LoadReport, _Mapping]] = ...) -> None: ...

class LoadReport(_message.Message):
    __slots__ = ("exit", "scenario", "name", "ending", "seconds", "iterations", "errors", "rps", "p50_ms", "p90_ms", "p95_ms", "p99_ms", "max_ms", "breaches", "tests", "error_kinds", "blocked", "run", "seed", "notices", "iterations_per_second", "ai")
    EXIT_FIELD_NUMBER: _ClassVar[int]
    SCENARIO_FIELD_NUMBER: _ClassVar[int]
    NAME_FIELD_NUMBER: _ClassVar[int]
    ENDING_FIELD_NUMBER: _ClassVar[int]
    SECONDS_FIELD_NUMBER: _ClassVar[int]
    ITERATIONS_FIELD_NUMBER: _ClassVar[int]
    ERRORS_FIELD_NUMBER: _ClassVar[int]
    RPS_FIELD_NUMBER: _ClassVar[int]
    P50_MS_FIELD_NUMBER: _ClassVar[int]
    P90_MS_FIELD_NUMBER: _ClassVar[int]
    P95_MS_FIELD_NUMBER: _ClassVar[int]
    P99_MS_FIELD_NUMBER: _ClassVar[int]
    MAX_MS_FIELD_NUMBER: _ClassVar[int]
    BREACHES_FIELD_NUMBER: _ClassVar[int]
    TESTS_FIELD_NUMBER: _ClassVar[int]
    ERROR_KINDS_FIELD_NUMBER: _ClassVar[int]
    BLOCKED_FIELD_NUMBER: _ClassVar[int]
    RUN_FIELD_NUMBER: _ClassVar[int]
    SEED_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    ITERATIONS_PER_SECOND_FIELD_NUMBER: _ClassVar[int]
    AI_FIELD_NUMBER: _ClassVar[int]
    exit: int
    scenario: str
    name: str
    ending: LoadEnding
    seconds: int
    iterations: int
    errors: int
    rps: float
    p50_ms: float
    p90_ms: float
    p95_ms: float
    p99_ms: float
    max_ms: float
    breaches: _containers.RepeatedCompositeFieldContainer[LoadBreach]
    tests: _containers.RepeatedCompositeFieldContainer[LoadTestReport]
    error_kinds: _containers.RepeatedCompositeFieldContainer[LoadErrorKind]
    blocked: str
    run: int
    seed: int
    notices: _containers.RepeatedScalarFieldContainer[str]
    iterations_per_second: float
    ai: LoadAi
    def __init__(self, exit: _Optional[int] = ..., scenario: _Optional[str] = ..., name: _Optional[str] = ..., ending: _Optional[_Union[LoadEnding, str]] = ..., seconds: _Optional[int] = ..., iterations: _Optional[int] = ..., errors: _Optional[int] = ..., rps: _Optional[float] = ..., p50_ms: _Optional[float] = ..., p90_ms: _Optional[float] = ..., p95_ms: _Optional[float] = ..., p99_ms: _Optional[float] = ..., max_ms: _Optional[float] = ..., breaches: _Optional[_Iterable[_Union[LoadBreach, _Mapping]]] = ..., tests: _Optional[_Iterable[_Union[LoadTestReport, _Mapping]]] = ..., error_kinds: _Optional[_Iterable[_Union[LoadErrorKind, _Mapping]]] = ..., blocked: _Optional[str] = ..., run: _Optional[int] = ..., seed: _Optional[int] = ..., notices: _Optional[_Iterable[str]] = ..., iterations_per_second: _Optional[float] = ..., ai: _Optional[_Union[LoadAi, _Mapping]] = ...) -> None: ...

class LoadBreach(_message.Message):
    __slots__ = ("metric", "test", "actual", "unit", "limit_json", "shown")
    METRIC_FIELD_NUMBER: _ClassVar[int]
    TEST_FIELD_NUMBER: _ClassVar[int]
    ACTUAL_FIELD_NUMBER: _ClassVar[int]
    UNIT_FIELD_NUMBER: _ClassVar[int]
    LIMIT_JSON_FIELD_NUMBER: _ClassVar[int]
    SHOWN_FIELD_NUMBER: _ClassVar[int]
    metric: str
    test: str
    actual: float
    unit: str
    limit_json: str
    shown: str
    def __init__(self, metric: _Optional[str] = ..., test: _Optional[str] = ..., actual: _Optional[float] = ..., unit: _Optional[str] = ..., limit_json: _Optional[str] = ..., shown: _Optional[str] = ...) -> None: ...

class LoadTestReport(_message.Message):
    __slots__ = ("test", "iterations", "errors", "rps", "p50_ms", "p90_ms", "p95_ms", "p99_ms", "max_ms", "iterations_per_second", "ai", "scores")
    TEST_FIELD_NUMBER: _ClassVar[int]
    ITERATIONS_FIELD_NUMBER: _ClassVar[int]
    ERRORS_FIELD_NUMBER: _ClassVar[int]
    RPS_FIELD_NUMBER: _ClassVar[int]
    P50_MS_FIELD_NUMBER: _ClassVar[int]
    P90_MS_FIELD_NUMBER: _ClassVar[int]
    P95_MS_FIELD_NUMBER: _ClassVar[int]
    P99_MS_FIELD_NUMBER: _ClassVar[int]
    MAX_MS_FIELD_NUMBER: _ClassVar[int]
    ITERATIONS_PER_SECOND_FIELD_NUMBER: _ClassVar[int]
    AI_FIELD_NUMBER: _ClassVar[int]
    SCORES_FIELD_NUMBER: _ClassVar[int]
    test: str
    iterations: int
    errors: int
    rps: float
    p50_ms: float
    p90_ms: float
    p95_ms: float
    p99_ms: float
    max_ms: float
    iterations_per_second: float
    ai: LoadAi
    scores: _containers.RepeatedCompositeFieldContainer[LoadScore]
    def __init__(self, test: _Optional[str] = ..., iterations: _Optional[int] = ..., errors: _Optional[int] = ..., rps: _Optional[float] = ..., p50_ms: _Optional[float] = ..., p90_ms: _Optional[float] = ..., p95_ms: _Optional[float] = ..., p99_ms: _Optional[float] = ..., max_ms: _Optional[float] = ..., iterations_per_second: _Optional[float] = ..., ai: _Optional[_Union[LoadAi, _Mapping]] = ..., scores: _Optional[_Iterable[_Union[LoadScore, _Mapping]]] = ...) -> None: ...

class LoadAi(_message.Message):
    __slots__ = ("calls", "first_token_p50_ms", "first_token_p95_ms", "first_token_p99_ms", "first_token_calls", "per_token_p95_ms", "per_token_calls", "output_tokens", "output_tokens_per_second", "output_token_calls", "cost", "priced_calls")
    CALLS_FIELD_NUMBER: _ClassVar[int]
    FIRST_TOKEN_P50_MS_FIELD_NUMBER: _ClassVar[int]
    FIRST_TOKEN_P95_MS_FIELD_NUMBER: _ClassVar[int]
    FIRST_TOKEN_P99_MS_FIELD_NUMBER: _ClassVar[int]
    FIRST_TOKEN_CALLS_FIELD_NUMBER: _ClassVar[int]
    PER_TOKEN_P95_MS_FIELD_NUMBER: _ClassVar[int]
    PER_TOKEN_CALLS_FIELD_NUMBER: _ClassVar[int]
    OUTPUT_TOKENS_FIELD_NUMBER: _ClassVar[int]
    OUTPUT_TOKENS_PER_SECOND_FIELD_NUMBER: _ClassVar[int]
    OUTPUT_TOKEN_CALLS_FIELD_NUMBER: _ClassVar[int]
    COST_FIELD_NUMBER: _ClassVar[int]
    PRICED_CALLS_FIELD_NUMBER: _ClassVar[int]
    calls: int
    first_token_p50_ms: float
    first_token_p95_ms: float
    first_token_p99_ms: float
    first_token_calls: int
    per_token_p95_ms: float
    per_token_calls: int
    output_tokens: int
    output_tokens_per_second: float
    output_token_calls: int
    cost: float
    priced_calls: int
    def __init__(self, calls: _Optional[int] = ..., first_token_p50_ms: _Optional[float] = ..., first_token_p95_ms: _Optional[float] = ..., first_token_p99_ms: _Optional[float] = ..., first_token_calls: _Optional[int] = ..., per_token_p95_ms: _Optional[float] = ..., per_token_calls: _Optional[int] = ..., output_tokens: _Optional[int] = ..., output_tokens_per_second: _Optional[float] = ..., output_token_calls: _Optional[int] = ..., cost: _Optional[float] = ..., priced_calls: _Optional[int] = ...) -> None: ...

class LoadScore(_message.Message):
    __slots__ = ("label", "samples", "mean", "p50", "p95", "p99", "pass_rate", "unknown")
    LABEL_FIELD_NUMBER: _ClassVar[int]
    SAMPLES_FIELD_NUMBER: _ClassVar[int]
    MEAN_FIELD_NUMBER: _ClassVar[int]
    P50_FIELD_NUMBER: _ClassVar[int]
    P95_FIELD_NUMBER: _ClassVar[int]
    P99_FIELD_NUMBER: _ClassVar[int]
    PASS_RATE_FIELD_NUMBER: _ClassVar[int]
    UNKNOWN_FIELD_NUMBER: _ClassVar[int]
    label: str
    samples: int
    mean: float
    p50: float
    p95: float
    p99: float
    pass_rate: float
    unknown: int
    def __init__(self, label: _Optional[str] = ..., samples: _Optional[int] = ..., mean: _Optional[float] = ..., p50: _Optional[float] = ..., p95: _Optional[float] = ..., p99: _Optional[float] = ..., pass_rate: _Optional[float] = ..., unknown: _Optional[int] = ...) -> None: ...

class LoadErrorKind(_message.Message):
    __slots__ = ("api", "test", "status", "code", "count")
    API_FIELD_NUMBER: _ClassVar[int]
    TEST_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    CODE_FIELD_NUMBER: _ClassVar[int]
    COUNT_FIELD_NUMBER: _ClassVar[int]
    api: str
    test: str
    status: int
    code: str
    count: int
    def __init__(self, api: _Optional[str] = ..., test: _Optional[str] = ..., status: _Optional[int] = ..., code: _Optional[str] = ..., count: _Optional[int] = ...) -> None: ...

class ReadFileRequest(_message.Message):
    __slots__ = ("path",)
    PATH_FIELD_NUMBER: _ClassVar[int]
    path: str
    def __init__(self, path: _Optional[str] = ...) -> None: ...

class ReadFileResponse(_message.Message):
    __slots__ = ("text", "digest")
    TEXT_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    text: str
    digest: str
    def __init__(self, text: _Optional[str] = ..., digest: _Optional[str] = ...) -> None: ...

class WriteFileRequest(_message.Message):
    __slots__ = ("path", "text", "expected_digest")
    PATH_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    path: str
    text: str
    expected_digest: str
    def __init__(self, path: _Optional[str] = ..., text: _Optional[str] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class WriteFileResponse(_message.Message):
    __slots__ = ("digest", "diagnostics", "check_error")
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    DIAGNOSTICS_FIELD_NUMBER: _ClassVar[int]
    CHECK_ERROR_FIELD_NUMBER: _ClassVar[int]
    digest: str
    diagnostics: _containers.RepeatedCompositeFieldContainer[Diagnostic]
    check_error: str
    def __init__(self, digest: _Optional[str] = ..., diagnostics: _Optional[_Iterable[_Union[Diagnostic, _Mapping]]] = ..., check_error: _Optional[str] = ...) -> None: ...

class PointerEdit(_message.Message):
    __slots__ = ("pointer", "op", "value_json")
    POINTER_FIELD_NUMBER: _ClassVar[int]
    OP_FIELD_NUMBER: _ClassVar[int]
    VALUE_JSON_FIELD_NUMBER: _ClassVar[int]
    pointer: str
    op: EditOp
    value_json: str
    def __init__(self, pointer: _Optional[str] = ..., op: _Optional[_Union[EditOp, str]] = ..., value_json: _Optional[str] = ...) -> None: ...

class EditFileRequest(_message.Message):
    __slots__ = ("path", "digest", "edits", "write", "declaring")
    PATH_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    EDITS_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    DECLARING_FIELD_NUMBER: _ClassVar[int]
    path: str
    digest: str
    edits: _containers.RepeatedCompositeFieldContainer[PointerEdit]
    write: bool
    declaring: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, path: _Optional[str] = ..., digest: _Optional[str] = ..., edits: _Optional[_Iterable[_Union[PointerEdit, _Mapping]]] = ..., write: _Optional[bool] = ..., declaring: _Optional[_Iterable[str]] = ...) -> None: ...

class EditFileResponse(_message.Message):
    __slots__ = ("diff", "digest", "written", "diagnostics", "check_error")
    DIFF_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    WRITTEN_FIELD_NUMBER: _ClassVar[int]
    DIAGNOSTICS_FIELD_NUMBER: _ClassVar[int]
    CHECK_ERROR_FIELD_NUMBER: _ClassVar[int]
    diff: str
    digest: str
    written: bool
    diagnostics: _containers.RepeatedCompositeFieldContainer[Diagnostic]
    check_error: str
    def __init__(self, diff: _Optional[str] = ..., digest: _Optional[str] = ..., written: _Optional[bool] = ..., diagnostics: _Optional[_Iterable[_Union[Diagnostic, _Mapping]]] = ..., check_error: _Optional[str] = ...) -> None: ...

class Approval(_message.Message):
    __slots__ = ("id", "agent", "tool", "profile", "methods", "summary", "arguments", "created_ms", "status", "decided_by", "effects")
    ID_FIELD_NUMBER: _ClassVar[int]
    AGENT_FIELD_NUMBER: _ClassVar[int]
    TOOL_FIELD_NUMBER: _ClassVar[int]
    PROFILE_FIELD_NUMBER: _ClassVar[int]
    METHODS_FIELD_NUMBER: _ClassVar[int]
    SUMMARY_FIELD_NUMBER: _ClassVar[int]
    ARGUMENTS_FIELD_NUMBER: _ClassVar[int]
    CREATED_MS_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    DECIDED_BY_FIELD_NUMBER: _ClassVar[int]
    EFFECTS_FIELD_NUMBER: _ClassVar[int]
    id: int
    agent: str
    tool: str
    profile: str
    methods: _containers.RepeatedScalarFieldContainer[str]
    summary: str
    arguments: str
    created_ms: int
    status: ApprovalStatus
    decided_by: str
    effects: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, id: _Optional[int] = ..., agent: _Optional[str] = ..., tool: _Optional[str] = ..., profile: _Optional[str] = ..., methods: _Optional[_Iterable[str]] = ..., summary: _Optional[str] = ..., arguments: _Optional[str] = ..., created_ms: _Optional[int] = ..., status: _Optional[_Union[ApprovalStatus, str]] = ..., decided_by: _Optional[str] = ..., effects: _Optional[_Iterable[str]] = ...) -> None: ...

class ListApprovalsRequest(_message.Message):
    __slots__ = ("pending_only",)
    PENDING_ONLY_FIELD_NUMBER: _ClassVar[int]
    pending_only: bool
    def __init__(self, pending_only: _Optional[bool] = ...) -> None: ...

class ListApprovalsResponse(_message.Message):
    __slots__ = ("approvals",)
    APPROVALS_FIELD_NUMBER: _ClassVar[int]
    approvals: _containers.RepeatedCompositeFieldContainer[Approval]
    def __init__(self, approvals: _Optional[_Iterable[_Union[Approval, _Mapping]]] = ...) -> None: ...

class DecideApprovalRequest(_message.Message):
    __slots__ = ("id", "verdict")
    ID_FIELD_NUMBER: _ClassVar[int]
    VERDICT_FIELD_NUMBER: _ClassVar[int]
    id: int
    verdict: Verdict
    def __init__(self, id: _Optional[int] = ..., verdict: _Optional[_Union[Verdict, str]] = ...) -> None: ...

class DecideApprovalResponse(_message.Message):
    __slots__ = ("status",)
    STATUS_FIELD_NUMBER: _ClassVar[int]
    status: ApprovalStatus
    def __init__(self, status: _Optional[_Union[ApprovalStatus, str]] = ...) -> None: ...

class AgentAction(_message.Message):
    __slots__ = ("agent", "tool", "profile", "arguments", "result", "approved_by", "at_ms", "took_ms", "ran")
    AGENT_FIELD_NUMBER: _ClassVar[int]
    TOOL_FIELD_NUMBER: _ClassVar[int]
    PROFILE_FIELD_NUMBER: _ClassVar[int]
    ARGUMENTS_FIELD_NUMBER: _ClassVar[int]
    RESULT_FIELD_NUMBER: _ClassVar[int]
    APPROVED_BY_FIELD_NUMBER: _ClassVar[int]
    AT_MS_FIELD_NUMBER: _ClassVar[int]
    TOOK_MS_FIELD_NUMBER: _ClassVar[int]
    RAN_FIELD_NUMBER: _ClassVar[int]
    agent: str
    tool: str
    profile: str
    arguments: str
    result: str
    approved_by: str
    at_ms: int
    took_ms: int
    ran: bool
    def __init__(self, agent: _Optional[str] = ..., tool: _Optional[str] = ..., profile: _Optional[str] = ..., arguments: _Optional[str] = ..., result: _Optional[str] = ..., approved_by: _Optional[str] = ..., at_ms: _Optional[int] = ..., took_ms: _Optional[int] = ..., ran: _Optional[bool] = ...) -> None: ...

class ListAgentActionsRequest(_message.Message):
    __slots__ = ("limit",)
    LIMIT_FIELD_NUMBER: _ClassVar[int]
    limit: int
    def __init__(self, limit: _Optional[int] = ...) -> None: ...

class ListAgentActionsResponse(_message.Message):
    __slots__ = ("actions",)
    ACTIONS_FIELD_NUMBER: _ClassVar[int]
    actions: _containers.RepeatedCompositeFieldContainer[AgentAction]
    def __init__(self, actions: _Optional[_Iterable[_Union[AgentAction, _Mapping]]] = ...) -> None: ...

class AgentUsageRequest(_message.Message):
    __slots__ = ("days",)
    DAYS_FIELD_NUMBER: _ClassVar[int]
    days: int
    def __init__(self, days: _Optional[int] = ...) -> None: ...

class AgentUsageResponse(_message.Message):
    __slots__ = ("from_ms", "to_ms", "agents", "tools")
    FROM_MS_FIELD_NUMBER: _ClassVar[int]
    TO_MS_FIELD_NUMBER: _ClassVar[int]
    AGENTS_FIELD_NUMBER: _ClassVar[int]
    TOOLS_FIELD_NUMBER: _ClassVar[int]
    from_ms: int
    to_ms: int
    agents: _containers.RepeatedCompositeFieldContainer[AgentTotals]
    tools: _containers.RepeatedCompositeFieldContainer[ToolUsage]
    def __init__(self, from_ms: _Optional[int] = ..., to_ms: _Optional[int] = ..., agents: _Optional[_Iterable[_Union[AgentTotals, _Mapping]]] = ..., tools: _Optional[_Iterable[_Union[ToolUsage, _Mapping]]] = ...) -> None: ...

class UsageCount(_message.Message):
    __slots__ = ("calls", "runs", "took_ms")
    CALLS_FIELD_NUMBER: _ClassVar[int]
    RUNS_FIELD_NUMBER: _ClassVar[int]
    TOOK_MS_FIELD_NUMBER: _ClassVar[int]
    calls: int
    runs: int
    took_ms: int
    def __init__(self, calls: _Optional[int] = ..., runs: _Optional[int] = ..., took_ms: _Optional[int] = ...) -> None: ...

class AgentTotals(_message.Message):
    __slots__ = ("agent", "total", "daily")
    AGENT_FIELD_NUMBER: _ClassVar[int]
    TOTAL_FIELD_NUMBER: _ClassVar[int]
    DAILY_FIELD_NUMBER: _ClassVar[int]
    agent: str
    total: UsageCount
    daily: _containers.RepeatedCompositeFieldContainer[UsageCount]
    def __init__(self, agent: _Optional[str] = ..., total: _Optional[_Union[UsageCount, _Mapping]] = ..., daily: _Optional[_Iterable[_Union[UsageCount, _Mapping]]] = ...) -> None: ...

class ToolUsage(_message.Message):
    __slots__ = ("agent", "tool", "calls", "ok", "failed", "refused", "approved", "took_ms")
    AGENT_FIELD_NUMBER: _ClassVar[int]
    TOOL_FIELD_NUMBER: _ClassVar[int]
    CALLS_FIELD_NUMBER: _ClassVar[int]
    OK_FIELD_NUMBER: _ClassVar[int]
    FAILED_FIELD_NUMBER: _ClassVar[int]
    REFUSED_FIELD_NUMBER: _ClassVar[int]
    APPROVED_FIELD_NUMBER: _ClassVar[int]
    TOOK_MS_FIELD_NUMBER: _ClassVar[int]
    agent: str
    tool: str
    calls: int
    ok: int
    failed: int
    refused: int
    approved: int
    took_ms: int
    def __init__(self, agent: _Optional[str] = ..., tool: _Optional[str] = ..., calls: _Optional[int] = ..., ok: _Optional[int] = ..., failed: _Optional[int] = ..., refused: _Optional[int] = ..., approved: _Optional[int] = ..., took_ms: _Optional[int] = ...) -> None: ...

class CallRequest(_message.Message):
    __slots__ = ("api", "vars", "keep", "profiles", "sets", "draft", "adhoc")
    API_FIELD_NUMBER: _ClassVar[int]
    VARS_FIELD_NUMBER: _ClassVar[int]
    KEEP_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    DRAFT_FIELD_NUMBER: _ClassVar[int]
    ADHOC_FIELD_NUMBER: _ClassVar[int]
    api: str
    vars: _containers.RepeatedScalarFieldContainer[str]
    keep: bool
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    draft: ApiDraft
    adhoc: AdhocCall
    def __init__(self, api: _Optional[str] = ..., vars: _Optional[_Iterable[str]] = ..., keep: _Optional[bool] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ..., draft: _Optional[_Union[ApiDraft, _Mapping]] = ..., adhoc: _Optional[_Union[AdhocCall, _Mapping]] = ...) -> None: ...

class AdhocCall(_message.Message):
    __slots__ = ("type", "method", "url", "headers", "query", "body", "auth")
    TYPE_FIELD_NUMBER: _ClassVar[int]
    METHOD_FIELD_NUMBER: _ClassVar[int]
    URL_FIELD_NUMBER: _ClassVar[int]
    HEADERS_FIELD_NUMBER: _ClassVar[int]
    QUERY_FIELD_NUMBER: _ClassVar[int]
    BODY_FIELD_NUMBER: _ClassVar[int]
    AUTH_FIELD_NUMBER: _ClassVar[int]
    type: str
    method: str
    url: str
    headers: _containers.RepeatedCompositeFieldContainer[_results_pb2.Header]
    query: _containers.RepeatedCompositeFieldContainer[_results_pb2.Header]
    body: str
    auth: str
    def __init__(self, type: _Optional[str] = ..., method: _Optional[str] = ..., url: _Optional[str] = ..., headers: _Optional[_Iterable[_Union[_results_pb2.Header, _Mapping]]] = ..., query: _Optional[_Iterable[_Union[_results_pb2.Header, _Mapping]]] = ..., body: _Optional[str] = ..., auth: _Optional[str] = ...) -> None: ...

class CallStreamRequest(_message.Message):
    __slots__ = ("call",)
    CALL_FIELD_NUMBER: _ClassVar[int]
    call: CallRequest
    def __init__(self, call: _Optional[_Union[CallRequest, _Mapping]] = ...) -> None: ...

class CallStreamResponse(_message.Message):
    __slots__ = ("opened", "message", "ended")
    OPENED_FIELD_NUMBER: _ClassVar[int]
    MESSAGE_FIELD_NUMBER: _ClassVar[int]
    ENDED_FIELD_NUMBER: _ClassVar[int]
    opened: StreamOpened
    message: StreamMessage
    ended: StreamEnded
    def __init__(self, opened: _Optional[_Union[StreamOpened, _Mapping]] = ..., message: _Optional[_Union[StreamMessage, _Mapping]] = ..., ended: _Optional[_Union[StreamEnded, _Mapping]] = ...) -> None: ...

class StreamOpened(_message.Message):
    __slots__ = ("stream", "run_id", "head", "sends")
    STREAM_FIELD_NUMBER: _ClassVar[int]
    RUN_ID_FIELD_NUMBER: _ClassVar[int]
    HEAD_FIELD_NUMBER: _ClassVar[int]
    SENDS_FIELD_NUMBER: _ClassVar[int]
    stream: str
    run_id: int
    head: _results_pb2.Exchange
    sends: bool
    def __init__(self, stream: _Optional[str] = ..., run_id: _Optional[int] = ..., head: _Optional[_Union[_results_pb2.Exchange, _Mapping]] = ..., sends: _Optional[bool] = ...) -> None: ...

class StreamMessage(_message.Message):
    __slots__ = ("direction", "at_ms", "json")
    DIRECTION_FIELD_NUMBER: _ClassVar[int]
    AT_MS_FIELD_NUMBER: _ClassVar[int]
    JSON_FIELD_NUMBER: _ClassVar[int]
    direction: str
    at_ms: int
    json: str
    def __init__(self, direction: _Optional[str] = ..., at_ms: _Optional[int] = ..., json: _Optional[str] = ...) -> None: ...

class StreamEnded(_message.Message):
    __slots__ = ("reason", "failed", "code")
    REASON_FIELD_NUMBER: _ClassVar[int]
    FAILED_FIELD_NUMBER: _ClassVar[int]
    CODE_FIELD_NUMBER: _ClassVar[int]
    reason: str
    failed: bool
    code: int
    def __init__(self, reason: _Optional[str] = ..., failed: _Optional[bool] = ..., code: _Optional[int] = ...) -> None: ...

class StreamSendRequest(_message.Message):
    __slots__ = ("stream", "text", "close")
    STREAM_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    CLOSE_FIELD_NUMBER: _ClassVar[int]
    stream: str
    text: str
    close: bool
    def __init__(self, stream: _Optional[str] = ..., text: _Optional[str] = ..., close: _Optional[bool] = ...) -> None: ...

class StreamSendResponse(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class ApiDraft(_message.Message):
    __slots__ = ("path", "digest", "edits")
    PATH_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    EDITS_FIELD_NUMBER: _ClassVar[int]
    path: str
    digest: str
    edits: _containers.RepeatedCompositeFieldContainer[PointerEdit]
    def __init__(self, path: _Optional[str] = ..., digest: _Optional[str] = ..., edits: _Optional[_Iterable[_Union[PointerEdit, _Mapping]]] = ...) -> None: ...

class ReadDefinitionRequest(_message.Message):
    __slots__ = ("id",)
    ID_FIELD_NUMBER: _ClassVar[int]
    id: str
    def __init__(self, id: _Optional[str] = ...) -> None: ...

class ReadDefinitionResponse(_message.Message):
    __slots__ = ("path", "pointer", "digest", "json")
    PATH_FIELD_NUMBER: _ClassVar[int]
    POINTER_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    JSON_FIELD_NUMBER: _ClassVar[int]
    path: str
    pointer: str
    digest: str
    json: str
    def __init__(self, path: _Optional[str] = ..., pointer: _Optional[str] = ..., digest: _Optional[str] = ..., json: _Optional[str] = ...) -> None: ...

class ExplainApiRequest(_message.Message):
    __slots__ = ("api", "vars", "profiles", "sets", "draft", "adhoc")
    API_FIELD_NUMBER: _ClassVar[int]
    VARS_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    DRAFT_FIELD_NUMBER: _ClassVar[int]
    ADHOC_FIELD_NUMBER: _ClassVar[int]
    api: str
    vars: _containers.RepeatedScalarFieldContainer[str]
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    draft: ApiDraft
    adhoc: AdhocCall
    def __init__(self, api: _Optional[str] = ..., vars: _Optional[_Iterable[str]] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ..., draft: _Optional[_Union[ApiDraft, _Mapping]] = ..., adhoc: _Optional[_Union[AdhocCall, _Mapping]] = ...) -> None: ...

class ExplainApiResponse(_message.Message):
    __slots__ = ("vars", "headers", "auth", "curl", "notices")
    VARS_FIELD_NUMBER: _ClassVar[int]
    HEADERS_FIELD_NUMBER: _ClassVar[int]
    AUTH_FIELD_NUMBER: _ClassVar[int]
    CURL_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    vars: _containers.RepeatedCompositeFieldContainer[ConfigValue]
    headers: _containers.RepeatedCompositeFieldContainer[InheritedHeader]
    auth: ApiAuth
    curl: str
    notices: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, vars: _Optional[_Iterable[_Union[ConfigValue, _Mapping]]] = ..., headers: _Optional[_Iterable[_Union[InheritedHeader, _Mapping]]] = ..., auth: _Optional[_Union[ApiAuth, _Mapping]] = ..., curl: _Optional[str] = ..., notices: _Optional[_Iterable[str]] = ...) -> None: ...

class ExplainRequest(_message.Message):
    __slots__ = ("target", "profiles", "sets")
    TARGET_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    target: str
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, target: _Optional[str] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ...) -> None: ...

class ExplainResponse(_message.Message):
    __slots__ = ("text", "markdown", "notices")
    TEXT_FIELD_NUMBER: _ClassVar[int]
    MARKDOWN_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    text: str
    markdown: bool
    notices: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, text: _Optional[str] = ..., markdown: _Optional[bool] = ..., notices: _Optional[_Iterable[str]] = ...) -> None: ...

class ApplyFixesRequest(_message.Message):
    __slots__ = ("codes", "paths", "write", "expected_digest")
    CODES_FIELD_NUMBER: _ClassVar[int]
    PATHS_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    codes: _containers.RepeatedScalarFieldContainer[str]
    paths: _containers.RepeatedScalarFieldContainer[str]
    write: bool
    expected_digest: str
    def __init__(self, codes: _Optional[_Iterable[str]] = ..., paths: _Optional[_Iterable[str]] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class ApplyFixesResponse(_message.Message):
    __slots__ = ("files", "titles", "digest")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ...) -> None: ...

class CompleteRequest(_message.Message):
    __slots__ = ("path", "text", "offset")
    PATH_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    OFFSET_FIELD_NUMBER: _ClassVar[int]
    path: str
    text: str
    offset: int
    def __init__(self, path: _Optional[str] = ..., text: _Optional[str] = ..., offset: _Optional[int] = ...) -> None: ...

class CompleteResponse(_message.Message):
    __slots__ = ("items",)
    ITEMS_FIELD_NUMBER: _ClassVar[int]
    items: _containers.RepeatedCompositeFieldContainer[Completion]
    def __init__(self, items: _Optional[_Iterable[_Union[Completion, _Mapping]]] = ...) -> None: ...

class Completion(_message.Message):
    __slots__ = ("label", "kind", "detail", "doc")
    LABEL_FIELD_NUMBER: _ClassVar[int]
    KIND_FIELD_NUMBER: _ClassVar[int]
    DETAIL_FIELD_NUMBER: _ClassVar[int]
    DOC_FIELD_NUMBER: _ClassVar[int]
    label: str
    kind: CompletionKind
    detail: str
    doc: str
    def __init__(self, label: _Optional[str] = ..., kind: _Optional[_Union[CompletionKind, str]] = ..., detail: _Optional[str] = ..., doc: _Optional[str] = ...) -> None: ...

class HoverRequest(_message.Message):
    __slots__ = ("path", "text", "offset", "profiles", "sets")
    PATH_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    OFFSET_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    path: str
    text: str
    offset: int
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, path: _Optional[str] = ..., text: _Optional[str] = ..., offset: _Optional[int] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ...) -> None: ...

class HoverResponse(_message.Message):
    __slots__ = ("markdown",)
    MARKDOWN_FIELD_NUMBER: _ClassVar[int]
    markdown: str
    def __init__(self, markdown: _Optional[str] = ...) -> None: ...

class CreateFileRequest(_message.Message):
    __slots__ = ("kind", "id", "write", "expected_digest")
    KIND_FIELD_NUMBER: _ClassVar[int]
    ID_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    kind: str
    id: str
    write: bool
    expected_digest: str
    def __init__(self, kind: _Optional[str] = ..., id: _Optional[str] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class CreateFileResponse(_message.Message):
    __slots__ = ("files", "titles", "digest", "path")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    PATH_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    path: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ..., path: _Optional[str] = ...) -> None: ...

class RenameRequest(_message.Message):
    __slots__ = ("to", "write", "expected_digest")
    FROM_FIELD_NUMBER: _ClassVar[int]
    TO_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    to: str
    write: bool
    expected_digest: str
    def __init__(self, to: _Optional[str] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ..., **kwargs) -> None: ...

class RenameResponse(_message.Message):
    __slots__ = ("files", "titles", "digest")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ...) -> None: ...

class FormatRequest(_message.Message):
    __slots__ = ("path", "text", "strip_comments")
    PATH_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    STRIP_COMMENTS_FIELD_NUMBER: _ClassVar[int]
    path: str
    text: str
    strip_comments: bool
    def __init__(self, path: _Optional[str] = ..., text: _Optional[str] = ..., strip_comments: _Optional[bool] = ...) -> None: ...

class FormatResponse(_message.Message):
    __slots__ = ("text", "changed")
    TEXT_FIELD_NUMBER: _ClassVar[int]
    CHANGED_FIELD_NUMBER: _ClassVar[int]
    text: str
    changed: bool
    def __init__(self, text: _Optional[str] = ..., changed: _Optional[bool] = ...) -> None: ...

class FileReferencesRequest(_message.Message):
    __slots__ = ("path",)
    PATH_FIELD_NUMBER: _ClassVar[int]
    path: str
    def __init__(self, path: _Optional[str] = ...) -> None: ...

class FileReference(_message.Message):
    __slots__ = ("path", "line", "target")
    PATH_FIELD_NUMBER: _ClassVar[int]
    LINE_FIELD_NUMBER: _ClassVar[int]
    FROM_FIELD_NUMBER: _ClassVar[int]
    TARGET_FIELD_NUMBER: _ClassVar[int]
    path: str
    line: int
    target: str
    def __init__(self, path: _Optional[str] = ..., line: _Optional[int] = ..., target: _Optional[str] = ..., **kwargs) -> None: ...

class FileReferencesResponse(_message.Message):
    __slots__ = ("references", "unread")
    REFERENCES_FIELD_NUMBER: _ClassVar[int]
    UNREAD_FIELD_NUMBER: _ClassVar[int]
    references: _containers.RepeatedCompositeFieldContainer[FileReference]
    unread: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, references: _Optional[_Iterable[_Union[FileReference, _Mapping]]] = ..., unread: _Optional[_Iterable[str]] = ...) -> None: ...

class TrashFileRequest(_message.Message):
    __slots__ = ("path", "expected_digest")
    PATH_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    path: str
    expected_digest: str
    def __init__(self, path: _Optional[str] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class TrashFileResponse(_message.Message):
    __slots__ = ("trashed_to",)
    TRASHED_TO_FIELD_NUMBER: _ClassVar[int]
    trashed_to: str
    def __init__(self, trashed_to: _Optional[str] = ...) -> None: ...

class WatchFilesRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class WatchFilesResponse(_message.Message):
    __slots__ = ("paths",)
    PATHS_FIELD_NUMBER: _ClassVar[int]
    paths: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, paths: _Optional[_Iterable[str]] = ...) -> None: ...

class InheritedHeader(_message.Message):
    __slots__ = ("name", "value")
    NAME_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    FROM_FIELD_NUMBER: _ClassVar[int]
    name: str
    value: str
    def __init__(self, name: _Optional[str] = ..., value: _Optional[str] = ..., **kwargs) -> None: ...

class ApiAuth(_message.Message):
    __slots__ = ("id", "type", "token_url", "secrets")
    ID_FIELD_NUMBER: _ClassVar[int]
    TYPE_FIELD_NUMBER: _ClassVar[int]
    TOKEN_URL_FIELD_NUMBER: _ClassVar[int]
    SECRETS_FIELD_NUMBER: _ClassVar[int]
    id: str
    type: str
    token_url: str
    secrets: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, id: _Optional[str] = ..., type: _Optional[str] = ..., token_url: _Optional[str] = ..., secrets: _Optional[_Iterable[str]] = ...) -> None: ...

class CallResponse(_message.Message):
    __slots__ = ("exit", "text", "notices", "response_json", "exchange", "checks", "saved")
    EXIT_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    RESPONSE_JSON_FIELD_NUMBER: _ClassVar[int]
    EXCHANGE_FIELD_NUMBER: _ClassVar[int]
    CHECKS_FIELD_NUMBER: _ClassVar[int]
    SAVED_FIELD_NUMBER: _ClassVar[int]
    exit: int
    text: str
    notices: _containers.RepeatedScalarFieldContainer[str]
    response_json: str
    exchange: _results_pb2.Exchange
    checks: _containers.RepeatedCompositeFieldContainer[_results_pb2.Check]
    saved: _containers.RepeatedCompositeFieldContainer[SavedValue]
    def __init__(self, exit: _Optional[int] = ..., text: _Optional[str] = ..., notices: _Optional[_Iterable[str]] = ..., response_json: _Optional[str] = ..., exchange: _Optional[_Union[_results_pb2.Exchange, _Mapping]] = ..., checks: _Optional[_Iterable[_Union[_results_pb2.Check, _Mapping]]] = ..., saved: _Optional[_Iterable[_Union[SavedValue, _Mapping]]] = ...) -> None: ...

class SavedValue(_message.Message):
    __slots__ = ("name", "value")
    NAME_FIELD_NUMBER: _ClassVar[int]
    FROM_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    name: str
    value: str
    def __init__(self, name: _Optional[str] = ..., value: _Optional[str] = ..., **kwargs) -> None: ...

class SaveCallAsTestRequest(_message.Message):
    __slots__ = ("id", "api", "vars", "response_json", "fields")
    ID_FIELD_NUMBER: _ClassVar[int]
    API_FIELD_NUMBER: _ClassVar[int]
    VARS_FIELD_NUMBER: _ClassVar[int]
    RESPONSE_JSON_FIELD_NUMBER: _ClassVar[int]
    FIELDS_FIELD_NUMBER: _ClassVar[int]
    id: str
    api: str
    vars: _containers.RepeatedScalarFieldContainer[str]
    response_json: str
    fields: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, id: _Optional[str] = ..., api: _Optional[str] = ..., vars: _Optional[_Iterable[str]] = ..., response_json: _Optional[str] = ..., fields: _Optional[_Iterable[str]] = ...) -> None: ...

class SaveCallAsTestResponse(_message.Message):
    __slots__ = ("id", "path", "line", "titles")
    ID_FIELD_NUMBER: _ClassVar[int]
    PATH_FIELD_NUMBER: _ClassVar[int]
    LINE_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    id: str
    path: str
    line: int
    titles: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, id: _Optional[str] = ..., path: _Optional[str] = ..., line: _Optional[int] = ..., titles: _Optional[_Iterable[str]] = ...) -> None: ...

class ImportKeep(_message.Message):
    __slots__ = ("hosts", "assets")
    HOSTS_FIELD_NUMBER: _ClassVar[int]
    ASSETS_FIELD_NUMBER: _ClassVar[int]
    hosts: _containers.RepeatedScalarFieldContainer[str]
    assets: bool
    def __init__(self, hosts: _Optional[_Iterable[str]] = ..., assets: _Optional[bool] = ...) -> None: ...

class ImportRequest(_message.Message):
    __slots__ = ("kind", "source", "file_id", "tests", "negative", "auth", "include", "only", "profiles", "flow", "keep", "write")
    KIND_FIELD_NUMBER: _ClassVar[int]
    SOURCE_FIELD_NUMBER: _ClassVar[int]
    FILE_ID_FIELD_NUMBER: _ClassVar[int]
    TESTS_FIELD_NUMBER: _ClassVar[int]
    NEGATIVE_FIELD_NUMBER: _ClassVar[int]
    AUTH_FIELD_NUMBER: _ClassVar[int]
    INCLUDE_FIELD_NUMBER: _ClassVar[int]
    ONLY_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    FLOW_FIELD_NUMBER: _ClassVar[int]
    KEEP_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    kind: str
    source: str
    file_id: str
    tests: bool
    negative: bool
    auth: bool
    include: _containers.RepeatedScalarFieldContainer[str]
    only: _containers.RepeatedScalarFieldContainer[str]
    profiles: _containers.RepeatedScalarFieldContainer[str]
    flow: str
    keep: ImportKeep
    write: bool
    def __init__(self, kind: _Optional[str] = ..., source: _Optional[str] = ..., file_id: _Optional[str] = ..., tests: _Optional[bool] = ..., negative: _Optional[bool] = ..., auth: _Optional[bool] = ..., include: _Optional[_Iterable[str]] = ..., only: _Optional[_Iterable[str]] = ..., profiles: _Optional[_Iterable[str]] = ..., flow: _Optional[str] = ..., keep: _Optional[_Union[ImportKeep, _Mapping]] = ..., write: _Optional[bool] = ...) -> None: ...

class FileChange(_message.Message):
    __slots__ = ("path", "before", "after", "moved_from")
    PATH_FIELD_NUMBER: _ClassVar[int]
    BEFORE_FIELD_NUMBER: _ClassVar[int]
    AFTER_FIELD_NUMBER: _ClassVar[int]
    MOVED_FROM_FIELD_NUMBER: _ClassVar[int]
    path: str
    before: str
    after: str
    moved_from: str
    def __init__(self, path: _Optional[str] = ..., before: _Optional[str] = ..., after: _Optional[str] = ..., moved_from: _Optional[str] = ...) -> None: ...

class ImportResponse(_message.Message):
    __slots__ = ("files", "titles")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ...) -> None: ...

class SkipRequest(_message.Message):
    __slots__ = ("target", "reason", "until", "write", "expected_digest")
    TARGET_FIELD_NUMBER: _ClassVar[int]
    REASON_FIELD_NUMBER: _ClassVar[int]
    UNTIL_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    target: str
    reason: str
    until: str
    write: bool
    expected_digest: str
    def __init__(self, target: _Optional[str] = ..., reason: _Optional[str] = ..., until: _Optional[str] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class SkipResponse(_message.Message):
    __slots__ = ("files", "titles", "digest")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ...) -> None: ...

class UnskipRequest(_message.Message):
    __slots__ = ("target", "write", "expected_digest")
    TARGET_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    target: str
    write: bool
    expected_digest: str
    def __init__(self, target: _Optional[str] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class UnskipResponse(_message.Message):
    __slots__ = ("files", "titles", "digest")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ...) -> None: ...

class ListRunsRequest(_message.Message):
    __slots__ = ("limit", "kind", "profile", "branch", "schedule")
    LIMIT_FIELD_NUMBER: _ClassVar[int]
    KIND_FIELD_NUMBER: _ClassVar[int]
    PROFILE_FIELD_NUMBER: _ClassVar[int]
    BRANCH_FIELD_NUMBER: _ClassVar[int]
    SCHEDULE_FIELD_NUMBER: _ClassVar[int]
    limit: int
    kind: str
    profile: str
    branch: str
    schedule: str
    def __init__(self, limit: _Optional[int] = ..., kind: _Optional[str] = ..., profile: _Optional[str] = ..., branch: _Optional[str] = ..., schedule: _Optional[str] = ...) -> None: ...

class ListRunsResponse(_message.Message):
    __slots__ = ("runs",)
    RUNS_FIELD_NUMBER: _ClassVar[int]
    runs: _containers.RepeatedCompositeFieldContainer[_results_pb2.Run]
    def __init__(self, runs: _Optional[_Iterable[_Union[_results_pb2.Run, _Mapping]]] = ...) -> None: ...

class GetRunRequest(_message.Message):
    __slots__ = ("id",)
    ID_FIELD_NUMBER: _ClassVar[int]
    id: int
    def __init__(self, id: _Optional[int] = ...) -> None: ...

class GetRunResponse(_message.Message):
    __slots__ = ("run", "tests", "summaries", "conversations", "by_tag")
    RUN_FIELD_NUMBER: _ClassVar[int]
    TESTS_FIELD_NUMBER: _ClassVar[int]
    SUMMARIES_FIELD_NUMBER: _ClassVar[int]
    CONVERSATIONS_FIELD_NUMBER: _ClassVar[int]
    BY_TAG_FIELD_NUMBER: _ClassVar[int]
    run: _results_pb2.Run
    tests: _containers.RepeatedCompositeFieldContainer[_results_pb2.Test]
    summaries: _containers.RepeatedCompositeFieldContainer[_results_pb2.Summary]
    conversations: _containers.RepeatedCompositeFieldContainer[StoredConversation]
    by_tag: _containers.RepeatedCompositeFieldContainer[_results_pb2.TagRollup]
    def __init__(self, run: _Optional[_Union[_results_pb2.Run, _Mapping]] = ..., tests: _Optional[_Iterable[_Union[_results_pb2.Test, _Mapping]]] = ..., summaries: _Optional[_Iterable[_Union[_results_pb2.Summary, _Mapping]]] = ..., conversations: _Optional[_Iterable[_Union[StoredConversation, _Mapping]]] = ..., by_tag: _Optional[_Iterable[_Union[_results_pb2.TagRollup, _Mapping]]] = ...) -> None: ...

class StoredConversation(_message.Message):
    __slots__ = ("action", "owner", "transcript")
    ACTION_FIELD_NUMBER: _ClassVar[int]
    OWNER_FIELD_NUMBER: _ClassVar[int]
    TRANSCRIPT_FIELD_NUMBER: _ClassVar[int]
    action: str
    owner: str
    transcript: _results_pb2.Transcript
    def __init__(self, action: _Optional[str] = ..., owner: _Optional[str] = ..., transcript: _Optional[_Union[_results_pb2.Transcript, _Mapping]] = ...) -> None: ...

class CompareRunsRequest(_message.Message):
    __slots__ = ("a", "b", "slower_threshold")
    A_FIELD_NUMBER: _ClassVar[int]
    B_FIELD_NUMBER: _ClassVar[int]
    SLOWER_THRESHOLD_FIELD_NUMBER: _ClassVar[int]
    a: int
    b: int
    slower_threshold: float
    def __init__(self, a: _Optional[int] = ..., b: _Optional[int] = ..., slower_threshold: _Optional[float] = ...) -> None: ...

class TestChange(_message.Message):
    __slots__ = ("test_id", "label", "before", "after", "before_ms", "after_ms")
    TEST_ID_FIELD_NUMBER: _ClassVar[int]
    LABEL_FIELD_NUMBER: _ClassVar[int]
    BEFORE_FIELD_NUMBER: _ClassVar[int]
    AFTER_FIELD_NUMBER: _ClassVar[int]
    BEFORE_MS_FIELD_NUMBER: _ClassVar[int]
    AFTER_MS_FIELD_NUMBER: _ClassVar[int]
    test_id: str
    label: str
    before: _results_pb2.TestStatus
    after: _results_pb2.TestStatus
    before_ms: float
    after_ms: float
    def __init__(self, test_id: _Optional[str] = ..., label: _Optional[str] = ..., before: _Optional[_Union[_results_pb2.TestStatus, str]] = ..., after: _Optional[_Union[_results_pb2.TestStatus, str]] = ..., before_ms: _Optional[float] = ..., after_ms: _Optional[float] = ...) -> None: ...

class Retyped(_message.Message):
    __slots__ = ("path", "before", "after")
    PATH_FIELD_NUMBER: _ClassVar[int]
    BEFORE_FIELD_NUMBER: _ClassVar[int]
    AFTER_FIELD_NUMBER: _ClassVar[int]
    path: str
    before: str
    after: str
    def __init__(self, path: _Optional[str] = ..., before: _Optional[str] = ..., after: _Optional[str] = ...) -> None: ...

class ShapeChange(_message.Message):
    __slots__ = ("api_id", "status", "added", "removed", "retyped")
    API_ID_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    ADDED_FIELD_NUMBER: _ClassVar[int]
    REMOVED_FIELD_NUMBER: _ClassVar[int]
    RETYPED_FIELD_NUMBER: _ClassVar[int]
    api_id: str
    status: int
    added: _containers.RepeatedScalarFieldContainer[str]
    removed: _containers.RepeatedScalarFieldContainer[str]
    retyped: _containers.RepeatedCompositeFieldContainer[Retyped]
    def __init__(self, api_id: _Optional[str] = ..., status: _Optional[int] = ..., added: _Optional[_Iterable[str]] = ..., removed: _Optional[_Iterable[str]] = ..., retyped: _Optional[_Iterable[_Union[Retyped, _Mapping]]] = ...) -> None: ...

class CompareRunsResponse(_message.Message):
    __slots__ = ("a", "b", "newly_failing", "newly_blocked", "fixed", "still_failing", "slower", "faster", "shapes")
    A_FIELD_NUMBER: _ClassVar[int]
    B_FIELD_NUMBER: _ClassVar[int]
    NEWLY_FAILING_FIELD_NUMBER: _ClassVar[int]
    NEWLY_BLOCKED_FIELD_NUMBER: _ClassVar[int]
    FIXED_FIELD_NUMBER: _ClassVar[int]
    STILL_FAILING_FIELD_NUMBER: _ClassVar[int]
    SLOWER_FIELD_NUMBER: _ClassVar[int]
    FASTER_FIELD_NUMBER: _ClassVar[int]
    SHAPES_FIELD_NUMBER: _ClassVar[int]
    a: int
    b: int
    newly_failing: _containers.RepeatedCompositeFieldContainer[TestChange]
    newly_blocked: _containers.RepeatedCompositeFieldContainer[TestChange]
    fixed: _containers.RepeatedCompositeFieldContainer[TestChange]
    still_failing: _containers.RepeatedCompositeFieldContainer[TestChange]
    slower: _containers.RepeatedCompositeFieldContainer[TestChange]
    faster: _containers.RepeatedCompositeFieldContainer[TestChange]
    shapes: _containers.RepeatedCompositeFieldContainer[ShapeChange]
    def __init__(self, a: _Optional[int] = ..., b: _Optional[int] = ..., newly_failing: _Optional[_Iterable[_Union[TestChange, _Mapping]]] = ..., newly_blocked: _Optional[_Iterable[_Union[TestChange, _Mapping]]] = ..., fixed: _Optional[_Iterable[_Union[TestChange, _Mapping]]] = ..., still_failing: _Optional[_Iterable[_Union[TestChange, _Mapping]]] = ..., slower: _Optional[_Iterable[_Union[TestChange, _Mapping]]] = ..., faster: _Optional[_Iterable[_Union[TestChange, _Mapping]]] = ..., shapes: _Optional[_Iterable[_Union[ShapeChange, _Mapping]]] = ...) -> None: ...

class TestHistoryRequest(_message.Message):
    __slots__ = ("test", "limit")
    TEST_FIELD_NUMBER: _ClassVar[int]
    LIMIT_FIELD_NUMBER: _ClassVar[int]
    test: str
    limit: int
    def __init__(self, test: _Optional[str] = ..., limit: _Optional[int] = ...) -> None: ...

class TestRunResult(_message.Message):
    __slots__ = ("run", "status", "duration_ms", "instances")
    RUN_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    DURATION_MS_FIELD_NUMBER: _ClassVar[int]
    INSTANCES_FIELD_NUMBER: _ClassVar[int]
    run: _results_pb2.Run
    status: _results_pb2.TestStatus
    duration_ms: float
    instances: _containers.RepeatedCompositeFieldContainer[_results_pb2.Test]
    def __init__(self, run: _Optional[_Union[_results_pb2.Run, _Mapping]] = ..., status: _Optional[_Union[_results_pb2.TestStatus, str]] = ..., duration_ms: _Optional[float] = ..., instances: _Optional[_Iterable[_Union[_results_pb2.Test, _Mapping]]] = ...) -> None: ...

class TestHistoryResponse(_message.Message):
    __slots__ = ("runs",)
    RUNS_FIELD_NUMBER: _ClassVar[int]
    runs: _containers.RepeatedCompositeFieldContainer[TestRunResult]
    def __init__(self, runs: _Optional[_Iterable[_Union[TestRunResult, _Mapping]]] = ...) -> None: ...

class TrendsRequest(_message.Message):
    __slots__ = ("window", "profile", "branch")
    WINDOW_FIELD_NUMBER: _ClassVar[int]
    PROFILE_FIELD_NUMBER: _ClassVar[int]
    BRANCH_FIELD_NUMBER: _ClassVar[int]
    window: int
    profile: str
    branch: str
    def __init__(self, window: _Optional[int] = ..., profile: _Optional[str] = ..., branch: _Optional[str] = ...) -> None: ...

class TestTrend(_message.Message):
    __slots__ = ("test_id", "results", "failed", "flaky", "mean_ms")
    TEST_ID_FIELD_NUMBER: _ClassVar[int]
    RESULTS_FIELD_NUMBER: _ClassVar[int]
    FAILED_FIELD_NUMBER: _ClassVar[int]
    FLAKY_FIELD_NUMBER: _ClassVar[int]
    MEAN_MS_FIELD_NUMBER: _ClassVar[int]
    test_id: str
    results: int
    failed: int
    flaky: int
    mean_ms: float
    def __init__(self, test_id: _Optional[str] = ..., results: _Optional[int] = ..., failed: _Optional[int] = ..., flaky: _Optional[int] = ..., mean_ms: _Optional[float] = ...) -> None: ...

class TrendsResponse(_message.Message):
    __slots__ = ("trends",)
    TRENDS_FIELD_NUMBER: _ClassVar[int]
    trends: _containers.RepeatedCompositeFieldContainer[TestTrend]
    def __init__(self, trends: _Optional[_Iterable[_Union[TestTrend, _Mapping]]] = ...) -> None: ...

class ApiTrendsRequest(_message.Message):
    __slots__ = ("window", "profile", "branch")
    WINDOW_FIELD_NUMBER: _ClassVar[int]
    PROFILE_FIELD_NUMBER: _ClassVar[int]
    BRANCH_FIELD_NUMBER: _ClassVar[int]
    window: int
    profile: str
    branch: str
    def __init__(self, window: _Optional[int] = ..., profile: _Optional[str] = ..., branch: _Optional[str] = ...) -> None: ...

class ApiTrend(_message.Message):
    __slots__ = ("api_id", "method", "calls", "p50_ms", "p95_ms", "statuses")
    API_ID_FIELD_NUMBER: _ClassVar[int]
    METHOD_FIELD_NUMBER: _ClassVar[int]
    CALLS_FIELD_NUMBER: _ClassVar[int]
    P50_MS_FIELD_NUMBER: _ClassVar[int]
    P95_MS_FIELD_NUMBER: _ClassVar[int]
    STATUSES_FIELD_NUMBER: _ClassVar[int]
    api_id: str
    method: str
    calls: int
    p50_ms: float
    p95_ms: float
    statuses: _containers.RepeatedScalarFieldContainer[int]
    def __init__(self, api_id: _Optional[str] = ..., method: _Optional[str] = ..., calls: _Optional[int] = ..., p50_ms: _Optional[float] = ..., p95_ms: _Optional[float] = ..., statuses: _Optional[_Iterable[int]] = ...) -> None: ...

class ApiTrendsResponse(_message.Message):
    __slots__ = ("trends",)
    TRENDS_FIELD_NUMBER: _ClassVar[int]
    trends: _containers.RepeatedCompositeFieldContainer[ApiTrend]
    def __init__(self, trends: _Optional[_Iterable[_Union[ApiTrend, _Mapping]]] = ...) -> None: ...

class ApiCoverageRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class CoveredApi(_message.Message):
    __slots__ = ("api_id", "method", "path", "file", "tests", "skipped", "documented", "spec_only")
    API_ID_FIELD_NUMBER: _ClassVar[int]
    METHOD_FIELD_NUMBER: _ClassVar[int]
    PATH_FIELD_NUMBER: _ClassVar[int]
    FILE_FIELD_NUMBER: _ClassVar[int]
    TESTS_FIELD_NUMBER: _ClassVar[int]
    SKIPPED_FIELD_NUMBER: _ClassVar[int]
    DOCUMENTED_FIELD_NUMBER: _ClassVar[int]
    SPEC_ONLY_FIELD_NUMBER: _ClassVar[int]
    api_id: str
    method: str
    path: str
    file: str
    tests: int
    skipped: int
    documented: _containers.RepeatedScalarFieldContainer[str]
    spec_only: bool
    def __init__(self, api_id: _Optional[str] = ..., method: _Optional[str] = ..., path: _Optional[str] = ..., file: _Optional[str] = ..., tests: _Optional[int] = ..., skipped: _Optional[int] = ..., documented: _Optional[_Iterable[str]] = ..., spec_only: _Optional[bool] = ...) -> None: ...

class ApiCoverageResponse(_message.Message):
    __slots__ = ("apis", "notes")
    APIS_FIELD_NUMBER: _ClassVar[int]
    NOTES_FIELD_NUMBER: _ClassVar[int]
    apis: _containers.RepeatedCompositeFieldContainer[CoveredApi]
    notes: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, apis: _Optional[_Iterable[_Union[CoveredApi, _Mapping]]] = ..., notes: _Optional[_Iterable[str]] = ...) -> None: ...

class ExplainConfigRequest(_message.Message):
    __slots__ = ("keys", "profiles", "sets")
    KEYS_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    keys: _containers.RepeatedScalarFieldContainer[str]
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, keys: _Optional[_Iterable[str]] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ...) -> None: ...

class ConfigLayer(_message.Message):
    __slots__ = ("value", "source")
    VALUE_FIELD_NUMBER: _ClassVar[int]
    SOURCE_FIELD_NUMBER: _ClassVar[int]
    value: str
    source: str
    def __init__(self, value: _Optional[str] = ..., source: _Optional[str] = ...) -> None: ...

class ConfigValue(_message.Message):
    __slots__ = ("key", "layers")
    KEY_FIELD_NUMBER: _ClassVar[int]
    LAYERS_FIELD_NUMBER: _ClassVar[int]
    key: str
    layers: _containers.RepeatedCompositeFieldContainer[ConfigLayer]
    def __init__(self, key: _Optional[str] = ..., layers: _Optional[_Iterable[_Union[ConfigLayer, _Mapping]]] = ...) -> None: ...

class ExplainConfigResponse(_message.Message):
    __slots__ = ("values", "notices")
    VALUES_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    values: _containers.RepeatedCompositeFieldContainer[ConfigValue]
    notices: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, values: _Optional[_Iterable[_Union[ConfigValue, _Mapping]]] = ..., notices: _Optional[_Iterable[str]] = ...) -> None: ...

class CheckSecretsRequest(_message.Message):
    __slots__ = ("profiles", "sets")
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ...) -> None: ...

class SecretCheck(_message.Message):
    __slots__ = ("name", "resolved")
    NAME_FIELD_NUMBER: _ClassVar[int]
    RESOLVED_FIELD_NUMBER: _ClassVar[int]
    name: str
    resolved: bool
    def __init__(self, name: _Optional[str] = ..., resolved: _Optional[bool] = ...) -> None: ...

class CheckSecretsResponse(_message.Message):
    __slots__ = ("provider", "secrets", "error", "notices")
    PROVIDER_FIELD_NUMBER: _ClassVar[int]
    SECRETS_FIELD_NUMBER: _ClassVar[int]
    ERROR_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    provider: str
    secrets: _containers.RepeatedCompositeFieldContainer[SecretCheck]
    error: str
    notices: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, provider: _Optional[str] = ..., secrets: _Optional[_Iterable[_Union[SecretCheck, _Mapping]]] = ..., error: _Optional[str] = ..., notices: _Optional[_Iterable[str]] = ...) -> None: ...

class TestAuthRequest(_message.Message):
    __slots__ = ("auth", "api", "profiles", "sets")
    AUTH_FIELD_NUMBER: _ClassVar[int]
    API_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    auth: str
    api: str
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, auth: _Optional[str] = ..., api: _Optional[str] = ..., profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ...) -> None: ...

class TestAuthResponse(_message.Message):
    __slots__ = ("api", "headers", "query", "cookies", "expires_in_ms", "error", "notices")
    API_FIELD_NUMBER: _ClassVar[int]
    HEADERS_FIELD_NUMBER: _ClassVar[int]
    QUERY_FIELD_NUMBER: _ClassVar[int]
    COOKIES_FIELD_NUMBER: _ClassVar[int]
    EXPIRES_IN_MS_FIELD_NUMBER: _ClassVar[int]
    ERROR_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    api: str
    headers: _containers.RepeatedScalarFieldContainer[str]
    query: _containers.RepeatedScalarFieldContainer[str]
    cookies: _containers.RepeatedScalarFieldContainer[str]
    expires_in_ms: int
    error: str
    notices: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, api: _Optional[str] = ..., headers: _Optional[_Iterable[str]] = ..., query: _Optional[_Iterable[str]] = ..., cookies: _Optional[_Iterable[str]] = ..., expires_in_ms: _Optional[int] = ..., error: _Optional[str] = ..., notices: _Optional[_Iterable[str]] = ...) -> None: ...

class ConnectionRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class ConnectionResponse(_message.Message):
    __slots__ = ("mcp_url", "agent_token")
    MCP_URL_FIELD_NUMBER: _ClassVar[int]
    AGENT_TOKEN_FIELD_NUMBER: _ClassVar[int]
    mcp_url: str
    agent_token: str
    def __init__(self, mcp_url: _Optional[str] = ..., agent_token: _Optional[str] = ...) -> None: ...

class VcsStatusRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class VcsFile(_message.Message):
    __slots__ = ("path", "change", "added", "removed", "binary")
    PATH_FIELD_NUMBER: _ClassVar[int]
    CHANGE_FIELD_NUMBER: _ClassVar[int]
    ADDED_FIELD_NUMBER: _ClassVar[int]
    REMOVED_FIELD_NUMBER: _ClassVar[int]
    BINARY_FIELD_NUMBER: _ClassVar[int]
    path: str
    change: VcsChange
    added: int
    removed: int
    binary: bool
    def __init__(self, path: _Optional[str] = ..., change: _Optional[_Union[VcsChange, str]] = ..., added: _Optional[int] = ..., removed: _Optional[int] = ..., binary: _Optional[bool] = ...) -> None: ...

class VcsStatusResponse(_message.Message):
    __slots__ = ("branch", "upstream", "ahead", "behind", "files")
    BRANCH_FIELD_NUMBER: _ClassVar[int]
    UPSTREAM_FIELD_NUMBER: _ClassVar[int]
    AHEAD_FIELD_NUMBER: _ClassVar[int]
    BEHIND_FIELD_NUMBER: _ClassVar[int]
    FILES_FIELD_NUMBER: _ClassVar[int]
    branch: str
    upstream: str
    ahead: int
    behind: int
    files: _containers.RepeatedCompositeFieldContainer[VcsFile]
    def __init__(self, branch: _Optional[str] = ..., upstream: _Optional[str] = ..., ahead: _Optional[int] = ..., behind: _Optional[int] = ..., files: _Optional[_Iterable[_Union[VcsFile, _Mapping]]] = ...) -> None: ...

class VcsDiffRequest(_message.Message):
    __slots__ = ("path",)
    PATH_FIELD_NUMBER: _ClassVar[int]
    path: str
    def __init__(self, path: _Optional[str] = ...) -> None: ...

class VcsDiffResponse(_message.Message):
    __slots__ = ("diff",)
    DIFF_FIELD_NUMBER: _ClassVar[int]
    diff: str
    def __init__(self, diff: _Optional[str] = ...) -> None: ...

class VcsCommitRequest(_message.Message):
    __slots__ = ("paths", "message")
    PATHS_FIELD_NUMBER: _ClassVar[int]
    MESSAGE_FIELD_NUMBER: _ClassVar[int]
    paths: _containers.RepeatedScalarFieldContainer[str]
    message: str
    def __init__(self, paths: _Optional[_Iterable[str]] = ..., message: _Optional[str] = ...) -> None: ...

class VcsCommitResponse(_message.Message):
    __slots__ = ("commit",)
    COMMIT_FIELD_NUMBER: _ClassVar[int]
    commit: str
    def __init__(self, commit: _Optional[str] = ...) -> None: ...

class VcsPushRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class VcsPushResponse(_message.Message):
    __slots__ = ("output",)
    OUTPUT_FIELD_NUMBER: _ClassVar[int]
    output: str
    def __init__(self, output: _Optional[str] = ...) -> None: ...

class VcsPullRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class VcsPullResponse(_message.Message):
    __slots__ = ("output",)
    OUTPUT_FIELD_NUMBER: _ClassVar[int]
    output: str
    def __init__(self, output: _Optional[str] = ...) -> None: ...

class ListSchedulesRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class ListSchedulesResponse(_message.Message):
    __slots__ = ("schedules",)
    SCHEDULES_FIELD_NUMBER: _ClassVar[int]
    schedules: _containers.RepeatedCompositeFieldContainer[ScheduleListing]
    def __init__(self, schedules: _Optional[_Iterable[_Union[ScheduleListing, _Mapping]]] = ...) -> None: ...

class Schedule(_message.Message):
    __slots__ = ("id", "name", "cron", "selector", "profiles", "notify", "runner", "enabled")
    ID_FIELD_NUMBER: _ClassVar[int]
    NAME_FIELD_NUMBER: _ClassVar[int]
    CRON_FIELD_NUMBER: _ClassVar[int]
    SELECTOR_FIELD_NUMBER: _ClassVar[int]
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    NOTIFY_FIELD_NUMBER: _ClassVar[int]
    RUNNER_FIELD_NUMBER: _ClassVar[int]
    ENABLED_FIELD_NUMBER: _ClassVar[int]
    id: str
    name: str
    cron: str
    selector: _containers.RepeatedScalarFieldContainer[str]
    profiles: _containers.RepeatedScalarFieldContainer[str]
    notify: _containers.RepeatedCompositeFieldContainer[NotifyChannel]
    runner: str
    enabled: bool
    def __init__(self, id: _Optional[str] = ..., name: _Optional[str] = ..., cron: _Optional[str] = ..., selector: _Optional[_Iterable[str]] = ..., profiles: _Optional[_Iterable[str]] = ..., notify: _Optional[_Iterable[_Union[NotifyChannel, _Mapping]]] = ..., runner: _Optional[str] = ..., enabled: _Optional[bool] = ...) -> None: ...

class NotifyChannel(_message.Message):
    __slots__ = ("kind", "settings")
    KIND_FIELD_NUMBER: _ClassVar[int]
    SETTINGS_FIELD_NUMBER: _ClassVar[int]
    kind: str
    settings: _containers.RepeatedCompositeFieldContainer[NotifySetting]
    def __init__(self, kind: _Optional[str] = ..., settings: _Optional[_Iterable[_Union[NotifySetting, _Mapping]]] = ...) -> None: ...

class NotifySetting(_message.Message):
    __slots__ = ("key", "value")
    KEY_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    key: str
    value: str
    def __init__(self, key: _Optional[str] = ..., value: _Optional[str] = ...) -> None: ...

class ScheduleListing(_message.Message):
    __slots__ = ("schedule", "next_ms", "last")
    SCHEDULE_FIELD_NUMBER: _ClassVar[int]
    NEXT_MS_FIELD_NUMBER: _ClassVar[int]
    LAST_FIELD_NUMBER: _ClassVar[int]
    schedule: Schedule
    next_ms: int
    last: _results_pb2.Run
    def __init__(self, schedule: _Optional[_Union[Schedule, _Mapping]] = ..., next_ms: _Optional[int] = ..., last: _Optional[_Union[_results_pb2.Run, _Mapping]] = ...) -> None: ...

class WriteScheduleRequest(_message.Message):
    __slots__ = ("schedule", "remove", "write", "expected_digest")
    SCHEDULE_FIELD_NUMBER: _ClassVar[int]
    REMOVE_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    schedule: Schedule
    remove: str
    write: bool
    expected_digest: str
    def __init__(self, schedule: _Optional[_Union[Schedule, _Mapping]] = ..., remove: _Optional[str] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class WriteScheduleResponse(_message.Message):
    __slots__ = ("files", "titles", "digest")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ...) -> None: ...

class ExportScheduleRequest(_message.Message):
    __slots__ = ("id", "write", "expected_digest")
    ID_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    id: str
    write: bool
    expected_digest: str
    def __init__(self, id: _Optional[str] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class ExportScheduleResponse(_message.Message):
    __slots__ = ("files", "titles", "digest", "path")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    PATH_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    path: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ..., path: _Optional[str] = ...) -> None: ...

class ReadUserSettingsRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class ReadUserSettingsResponse(_message.Message):
    __slots__ = ("path", "digest", "settings")
    PATH_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    SETTINGS_FIELD_NUMBER: _ClassVar[int]
    path: str
    digest: str
    settings: _containers.RepeatedCompositeFieldContainer[UserSetting]
    def __init__(self, path: _Optional[str] = ..., digest: _Optional[str] = ..., settings: _Optional[_Iterable[_Union[UserSetting, _Mapping]]] = ...) -> None: ...

class UserSetting(_message.Message):
    __slots__ = ("key", "value", "shadowed")
    KEY_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    SHADOWED_FIELD_NUMBER: _ClassVar[int]
    key: str
    value: str
    shadowed: bool
    def __init__(self, key: _Optional[str] = ..., value: _Optional[str] = ..., shadowed: _Optional[bool] = ...) -> None: ...

class UserSettingEdit(_message.Message):
    __slots__ = ("key", "value")
    KEY_FIELD_NUMBER: _ClassVar[int]
    VALUE_FIELD_NUMBER: _ClassVar[int]
    key: str
    value: str
    def __init__(self, key: _Optional[str] = ..., value: _Optional[str] = ...) -> None: ...

class WriteUserSettingsRequest(_message.Message):
    __slots__ = ("edits", "write", "expected_digest")
    EDITS_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    edits: _containers.RepeatedCompositeFieldContainer[UserSettingEdit]
    write: bool
    expected_digest: str
    def __init__(self, edits: _Optional[_Iterable[_Union[UserSettingEdit, _Mapping]]] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class WriteUserSettingsResponse(_message.Message):
    __slots__ = ("path", "before", "after", "digest")
    PATH_FIELD_NUMBER: _ClassVar[int]
    BEFORE_FIELD_NUMBER: _ClassVar[int]
    AFTER_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    path: str
    before: str
    after: str
    digest: str
    def __init__(self, path: _Optional[str] = ..., before: _Optional[str] = ..., after: _Optional[str] = ..., digest: _Optional[str] = ...) -> None: ...

class TestAlertRequest(_message.Message):
    __slots__ = ("profiles", "sets")
    PROFILES_FIELD_NUMBER: _ClassVar[int]
    SETS_FIELD_NUMBER: _ClassVar[int]
    profiles: _containers.RepeatedScalarFieldContainer[str]
    sets: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, profiles: _Optional[_Iterable[str]] = ..., sets: _Optional[_Iterable[str]] = ...) -> None: ...

class TestAlertResponse(_message.Message):
    __slots__ = ("sent",)
    SENT_FIELD_NUMBER: _ClassVar[int]
    sent: _containers.RepeatedCompositeFieldContainer[AlertSent]
    def __init__(self, sent: _Optional[_Iterable[_Union[AlertSent, _Mapping]]] = ...) -> None: ...

class AlertSent(_message.Message):
    __slots__ = ("rule", "channel", "error")
    RULE_FIELD_NUMBER: _ClassVar[int]
    CHANNEL_FIELD_NUMBER: _ClassVar[int]
    ERROR_FIELD_NUMBER: _ClassVar[int]
    rule: int
    channel: str
    error: str
    def __init__(self, rule: _Optional[int] = ..., channel: _Optional[str] = ..., error: _Optional[str] = ...) -> None: ...

class PluginListRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class PluginListResponse(_message.Message):
    __slots__ = ("plugins",)
    PLUGINS_FIELD_NUMBER: _ClassVar[int]
    plugins: _containers.RepeatedCompositeFieldContainer[PluginListing]
    def __init__(self, plugins: _Optional[_Iterable[_Union[PluginListing, _Mapping]]] = ...) -> None: ...

class PluginListing(_message.Message):
    __slots__ = ("id", "source", "manifest", "granted", "state", "detail")
    ID_FIELD_NUMBER: _ClassVar[int]
    SOURCE_FIELD_NUMBER: _ClassVar[int]
    MANIFEST_FIELD_NUMBER: _ClassVar[int]
    GRANTED_FIELD_NUMBER: _ClassVar[int]
    STATE_FIELD_NUMBER: _ClassVar[int]
    DETAIL_FIELD_NUMBER: _ClassVar[int]
    id: str
    source: str
    manifest: PluginManifest
    granted: PluginPermissions
    state: str
    detail: str
    def __init__(self, id: _Optional[str] = ..., source: _Optional[str] = ..., manifest: _Optional[_Union[PluginManifest, _Mapping]] = ..., granted: _Optional[_Union[PluginPermissions, _Mapping]] = ..., state: _Optional[str] = ..., detail: _Optional[str] = ...) -> None: ...

class PluginManifest(_message.Message):
    __slots__ = ("id", "version", "kind", "command", "args", "permissions", "scorers", "formats")
    ID_FIELD_NUMBER: _ClassVar[int]
    VERSION_FIELD_NUMBER: _ClassVar[int]
    KIND_FIELD_NUMBER: _ClassVar[int]
    COMMAND_FIELD_NUMBER: _ClassVar[int]
    ARGS_FIELD_NUMBER: _ClassVar[int]
    PERMISSIONS_FIELD_NUMBER: _ClassVar[int]
    SCORERS_FIELD_NUMBER: _ClassVar[int]
    FORMATS_FIELD_NUMBER: _ClassVar[int]
    id: str
    version: str
    kind: str
    command: str
    args: _containers.RepeatedScalarFieldContainer[str]
    permissions: PluginPermissions
    scorers: _containers.RepeatedScalarFieldContainer[str]
    formats: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, id: _Optional[str] = ..., version: _Optional[str] = ..., kind: _Optional[str] = ..., command: _Optional[str] = ..., args: _Optional[_Iterable[str]] = ..., permissions: _Optional[_Union[PluginPermissions, _Mapping]] = ..., scorers: _Optional[_Iterable[str]] = ..., formats: _Optional[_Iterable[str]] = ...) -> None: ...

class PluginPermissions(_message.Message):
    __slots__ = ("network", "secrets", "files", "redacted")
    NETWORK_FIELD_NUMBER: _ClassVar[int]
    SECRETS_FIELD_NUMBER: _ClassVar[int]
    FILES_FIELD_NUMBER: _ClassVar[int]
    REDACTED_FIELD_NUMBER: _ClassVar[int]
    network: _containers.RepeatedScalarFieldContainer[str]
    secrets: _containers.RepeatedScalarFieldContainer[str]
    files: _containers.RepeatedScalarFieldContainer[str]
    redacted: bool
    def __init__(self, network: _Optional[_Iterable[str]] = ..., secrets: _Optional[_Iterable[str]] = ..., files: _Optional[_Iterable[str]] = ..., redacted: _Optional[bool] = ...) -> None: ...

class PluginAddRequest(_message.Message):
    __slots__ = ("source", "write", "expected_digest")
    SOURCE_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    source: str
    write: bool
    expected_digest: str
    def __init__(self, source: _Optional[str] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class PluginAddResponse(_message.Message):
    __slots__ = ("manifest", "resolved", "integrity", "warnings", "files", "titles", "digest")
    MANIFEST_FIELD_NUMBER: _ClassVar[int]
    RESOLVED_FIELD_NUMBER: _ClassVar[int]
    INTEGRITY_FIELD_NUMBER: _ClassVar[int]
    WARNINGS_FIELD_NUMBER: _ClassVar[int]
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    manifest: PluginManifest
    resolved: str
    integrity: str
    warnings: _containers.RepeatedScalarFieldContainer[str]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    def __init__(self, manifest: _Optional[_Union[PluginManifest, _Mapping]] = ..., resolved: _Optional[str] = ..., integrity: _Optional[str] = ..., warnings: _Optional[_Iterable[str]] = ..., files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ...) -> None: ...

class PluginRemoveRequest(_message.Message):
    __slots__ = ("id", "write", "expected_digest")
    ID_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    id: str
    write: bool
    expected_digest: str
    def __init__(self, id: _Optional[str] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class PluginRemoveResponse(_message.Message):
    __slots__ = ("files", "titles", "digest")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ...) -> None: ...

class InitRequest(_message.Message):
    __slots__ = ("name", "service", "base_url", "profile", "sample", "write", "expected_digest")
    NAME_FIELD_NUMBER: _ClassVar[int]
    SERVICE_FIELD_NUMBER: _ClassVar[int]
    BASE_URL_FIELD_NUMBER: _ClassVar[int]
    PROFILE_FIELD_NUMBER: _ClassVar[int]
    SAMPLE_FIELD_NUMBER: _ClassVar[int]
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    name: str
    service: str
    base_url: str
    profile: str
    sample: bool
    write: bool
    expected_digest: str
    def __init__(self, name: _Optional[str] = ..., service: _Optional[str] = ..., base_url: _Optional[str] = ..., profile: _Optional[str] = ..., sample: _Optional[bool] = ..., write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class InitResponse(_message.Message):
    __slots__ = ("files", "titles", "digest", "root")
    FILES_FIELD_NUMBER: _ClassVar[int]
    TITLES_FIELD_NUMBER: _ClassVar[int]
    DIGEST_FIELD_NUMBER: _ClassVar[int]
    ROOT_FIELD_NUMBER: _ClassVar[int]
    files: _containers.RepeatedCompositeFieldContainer[FileChange]
    titles: _containers.RepeatedScalarFieldContainer[str]
    digest: str
    root: str
    def __init__(self, files: _Optional[_Iterable[_Union[FileChange, _Mapping]]] = ..., titles: _Optional[_Iterable[str]] = ..., digest: _Optional[str] = ..., root: _Optional[str] = ...) -> None: ...

class DemoRequest(_message.Message):
    __slots__ = ("write", "expected_digest")
    WRITE_FIELD_NUMBER: _ClassVar[int]
    EXPECTED_DIGEST_FIELD_NUMBER: _ClassVar[int]
    write: bool
    expected_digest: str
    def __init__(self, write: _Optional[bool] = ..., expected_digest: _Optional[str] = ...) -> None: ...

class DemoResponse(_message.Message):
    __slots__ = ("project", "running", "url", "start")
    PROJECT_FIELD_NUMBER: _ClassVar[int]
    RUNNING_FIELD_NUMBER: _ClassVar[int]
    URL_FIELD_NUMBER: _ClassVar[int]
    START_FIELD_NUMBER: _ClassVar[int]
    project: InitResponse
    running: bool
    url: str
    start: str
    def __init__(self, project: _Optional[_Union[InitResponse, _Mapping]] = ..., running: _Optional[bool] = ..., url: _Optional[str] = ..., start: _Optional[str] = ...) -> None: ...

class InitializeRequest(_message.Message):
    __slots__ = ("contract_version",)
    CONTRACT_VERSION_FIELD_NUMBER: _ClassVar[int]
    contract_version: str
    def __init__(self, contract_version: _Optional[str] = ...) -> None: ...

class InitializeResponse(_message.Message):
    __slots__ = ("contract_version", "vc_version")
    CONTRACT_VERSION_FIELD_NUMBER: _ClassVar[int]
    VC_VERSION_FIELD_NUMBER: _ClassVar[int]
    contract_version: str
    vc_version: str
    def __init__(self, contract_version: _Optional[str] = ..., vc_version: _Optional[str] = ...) -> None: ...

class CompileRequest(_message.Message):
    __slots__ = ("overlay", "pin")
    class OverlayEntry(_message.Message):
        __slots__ = ("key", "value")
        KEY_FIELD_NUMBER: _ClassVar[int]
        VALUE_FIELD_NUMBER: _ClassVar[int]
        key: str
        value: str
        def __init__(self, key: _Optional[str] = ..., value: _Optional[str] = ...) -> None: ...
    OVERLAY_FIELD_NUMBER: _ClassVar[int]
    PIN_FIELD_NUMBER: _ClassVar[int]
    overlay: _containers.ScalarMap[str, str]
    pin: bool
    def __init__(self, overlay: _Optional[_Mapping[str, str]] = ..., pin: _Optional[bool] = ...) -> None: ...

class CompileResponse(_message.Message):
    __slots__ = ("program", "diagnostics", "checked", "notices")
    PROGRAM_FIELD_NUMBER: _ClassVar[int]
    DIAGNOSTICS_FIELD_NUMBER: _ClassVar[int]
    CHECKED_FIELD_NUMBER: _ClassVar[int]
    NOTICES_FIELD_NUMBER: _ClassVar[int]
    program: str
    diagnostics: _containers.RepeatedCompositeFieldContainer[Diagnostic]
    checked: int
    notices: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, program: _Optional[str] = ..., diagnostics: _Optional[_Iterable[_Union[Diagnostic, _Mapping]]] = ..., checked: _Optional[int] = ..., notices: _Optional[_Iterable[str]] = ...) -> None: ...

class ExportRequest(_message.Message):
    __slots__ = ("program",)
    PROGRAM_FIELD_NUMBER: _ClassVar[int]
    program: str
    def __init__(self, program: _Optional[str] = ...) -> None: ...

class ExportResponse(_message.Message):
    __slots__ = ("files", "runner_only")
    class FilesEntry(_message.Message):
        __slots__ = ("key", "value")
        KEY_FIELD_NUMBER: _ClassVar[int]
        VALUE_FIELD_NUMBER: _ClassVar[int]
        key: str
        value: str
        def __init__(self, key: _Optional[str] = ..., value: _Optional[str] = ...) -> None: ...
    FILES_FIELD_NUMBER: _ClassVar[int]
    RUNNER_ONLY_FIELD_NUMBER: _ClassVar[int]
    files: _containers.ScalarMap[str, str]
    runner_only: _containers.RepeatedCompositeFieldContainer[RunnerOnly]
    def __init__(self, files: _Optional[_Mapping[str, str]] = ..., runner_only: _Optional[_Iterable[_Union[RunnerOnly, _Mapping]]] = ...) -> None: ...

class RunnerOnly(_message.Message):
    __slots__ = ("path", "test", "callbacks")
    PATH_FIELD_NUMBER: _ClassVar[int]
    TEST_FIELD_NUMBER: _ClassVar[int]
    CALLBACKS_FIELD_NUMBER: _ClassVar[int]
    path: str
    test: str
    callbacks: _containers.RepeatedScalarFieldContainer[str]
    def __init__(self, path: _Optional[str] = ..., test: _Optional[str] = ..., callbacks: _Optional[_Iterable[str]] = ...) -> None: ...

class ReleaseRequest(_message.Message):
    __slots__ = ("program",)
    PROGRAM_FIELD_NUMBER: _ClassVar[int]
    program: str
    def __init__(self, program: _Optional[str] = ...) -> None: ...

class ReleaseResponse(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...
