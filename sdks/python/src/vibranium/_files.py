"""File builders: `*.test.yaml`, `*.api.yaml` and `*.load.yaml` files. A file has no `id`: its path gives it (D921)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import ClassVar, Literal, Self, TypeAlias, TypeVar

from vibranium._actions import Action
from vibranium._api import AiFormat, ApiBuilder, ApiType, HookRef, PluginFormat, ai_block, fn_list
from vibranium._callback import CallbackRegistry
from vibranium._matchers import Matcher
from vibranium._node import (
    UNSET,
    BuildContext,
    CallbackNamer,
    Field,
    Node,
    Plain,
    SiteMap,
    Valueish,
    ValueMap,
    merged,
)
from vibranium._request import Auth, reason_until
from vibranium._site import capture_site
from vibranium._testcase import TestBuilder

FileKind: TypeAlias = Literal["test", "api", "load"]
AbortMetric: TypeAlias = Literal[
    "p50",
    "p90",
    "p95",
    "p99",
    "max",
    "errorRate",
    "rps",
    "iterations",
    "firstTokenP50",
    "firstTokenP95",
    "firstTokenP99",
    "perTokenP95",
    "outputTokens",
]
LoadMetric: TypeAlias = AbortMetric | Literal["cost"]


@dataclass(frozen=True)
class BuiltFile:
    """What a file builder gives when it is built: its node tree and the call site of each node."""

    kind: FileKind
    tree: Plain
    sites: SiteMap


def _opt(value: Valueish | None) -> Valueish:
    return UNSET if value is None else value


class FileBuilder(Node):
    """The base of the file builders: the keys every definition file has."""

    kind: ClassVar[FileKind]

    def name(self, name: str) -> Self:
        return self._with("name", name)

    def build(self, callbacks: CallbackNamer | None = None) -> BuiltFile:
        """The node tree, with the call site of each node; inline functions get IDs from `callbacks`."""
        sites = SiteMap()
        ctx = BuildContext((), sites, CallbackRegistry() if callbacks is None else callbacks)
        return BuiltFile(self.kind, self.__vc_build__(ctx), sites)


class VarsFileBuilder(FileBuilder):
    """The keys a test file and an api file share: vars and their per-profile overrides."""

    def vars(self, values: ValueMap | None = None, /, **more: Valueish) -> Self:
        return self._with("vars", merged(values, more), "merge")

    def profiles(self, *profiles: ValueMap) -> Self:
        """Per-profile overrides of the file's vars, `{'profile': 'staging', 'vars': {…}}`; later calls add more."""
        return self._with("profiles", list(profiles), "append")


class TestFileBuilder(VarsFileBuilder):
    """A `*.test.yaml` file."""

    __test__ = False
    kind = "test"

    def tags(self, *tags: str) -> Self:
        """Tags added to every test; later calls add more."""
        return self._with("tags", list(tags), "append")

    def before_all(self, *actions: Action) -> Self:
        return self._with("beforeAll", list(actions), "append")

    def after_all(self, *actions: Action) -> Self:
        return self._with("afterAll", list(actions), "append")

    def before_each(self, *actions: Action) -> Self:
        return self._with("beforeEach", list(actions), "append")

    def after_each(self, *actions: Action) -> Self:
        return self._with("afterEach", list(actions), "append")

    def tests(self, *tests: TestBuilder) -> Self:
        """The tests; later calls add more."""
        return self._with("tests", list(tests), "append")

    def skip(self, reason: str, until: str | None = None) -> Self:
        return self._with("skip", reason_until(reason, until))

    def allow_failure(self, reason: str | Literal[False], until: str | None = None) -> Self:
        return self._with("allowFailure", False if reason is False else reason_until(reason, until))


class ApiFileBuilder(VarsFileBuilder):
    """An `*.api.yaml` file."""

    kind = "api"

    def type(self, api_type: ApiType) -> Self:
        return self._with("type", api_type)

    def base_url(self, url: str) -> Self:
        """Prefixed to every api's path, without a trailing `/`."""
        return self._with("baseUrl", url)

    def auth(self, auth: Auth) -> Self:
        return self._with("auth", auth)

    def headers(self, values: ValueMap | None = None, /, **more: Valueish) -> Self:
        return self._with("headers", merged(values, more), "merge")

    def openapi(
        self,
        source: str,
        *,
        include: Sequence[str] | None = None,
        operations: Sequence[str] | None = None,
        headers: Mapping[str, str] | None = None,
    ) -> Self:
        """The OpenAPI spec this file syncs from, with the operations `vc sync` keeps."""
        value = {
            "openapi": source,
            "include": _opt(None if include is None else list(include)),
            "operations": _opt(None if operations is None else list(operations)),
            "headers": _opt(headers),
        }
        return self._with("source", value)

    def graphql(self, *, path: str | None = None, schema: Valueish = None) -> Self:
        """A `graphql` file's endpoint path and schema file."""
        return self._with("graphql", {"path": _opt(path), "schema": _opt(schema)})

    def jsonrpc(self, *, path: str | None = None) -> Self:
        """A `jsonrpc` file's endpoint path, `/` when unset."""
        return self._with("jsonrpc", {"path": _opt(path)})

    def grpc(
        self, *, service: str, proto: str | None = None, reflection: bool | None = None
    ) -> Self:
        """A `grpc` file's service, from a `.proto` file or server reflection."""
        if proto is None and not reflection:
            raise TypeError("grpc() needs proto=… or reflection=True")
        value = {"service": service, "proto": _opt(proto), "reflection": _opt(reflection)}
        return self._with("grpc", value)

    def sse(self, *, reconnect: bool | None = None) -> Self:
        """An `sse` file's stream options."""
        return self._with("sse", {"reconnect": _opt(reconnect)})

    def tools(self, values: ValueMap | None = None, /, **more: Valueish) -> Self:
        """How a looped call of any api in the file answers the model's tools; an api's and a
        step's entries replace them by name."""
        return self._with("tools", merged(values, more), "merge")

    def ai(
        self,
        format: AiFormat | PluginFormat,
        *,
        price: str | None = None,
        paths: ValueMap | None = None,
    ) -> Self:
        """How every `http` and `sse` api reads a model's answer, unless it writes its own."""
        return self._with("ai", ai_block(format, price, paths))

    def before_request(self, *refs: HookRef) -> Self:
        return self._with("beforeRequest", fn_list(refs), "append")

    def after_response(self, *refs: HookRef) -> Self:
        return self._with("afterResponse", fn_list(refs), "append")

    def apis(self, *apis: ApiBuilder) -> Self:
        """The apis; later calls add more."""
        return self._with("apis", list(apis), "append")


class LoadFileBuilder(FileBuilder):
    """A `*.load.yaml` file: existing tests as a traffic mix."""

    kind = "load"

    def mix(self, *entries: ValueMap) -> Self:
        """The tests and their weights, `{'test': 'users.crud#listsUsers', 'weight': 3}`; later calls add more."""
        return self._with("mix", list(entries), "append")

    def stages(self, *stages: ValueMap) -> Self:
        """The stages, `{'duration': '30s', 'users': 10}`; later calls add more."""
        return self._with("stages", list(stages), "append")

    def think_time(self, time: str | Mapping[str, str]) -> Self:
        """The pause between iterations: a duration, or `{'min': …, 'max': …}`."""
        return self._with("thinkTime", time)

    def expect(self, scope: Literal["api", "all"]) -> Self:
        """`all` evaluates every test's `expect`; `api` (the default) only the apis'."""
        return self._with("expect", scope)

    def thresholds(
        self, values: Mapping[LoadMetric, Matcher] | None = None, /, **more: Matcher
    ) -> Self:
        """Matchers on the scenario's metrics: `thresholds(p95=is_.lt('300ms'))`; merged."""
        return self._with("thresholds", merged(values, more), "merge")  # type: ignore[arg-type]

    def abort_on(self, *metrics: AbortMetric) -> Self:
        """Stops early when one of these thresholds is breached; later calls add more."""
        return self._with("abortOn", list(metrics), "append")


F = TypeVar("F", bound=FileBuilder)


def _start(cls: type[F], name: str | None) -> F:
    site = capture_site()
    return cls([] if name is None else [Field("name", name, site)], site)


def test_file(name: str | None = None) -> TestFileBuilder:
    """A test file. Its source is the module that calls this, such as `services/users/test_crud.py`."""
    return _start(TestFileBuilder, name)


def api_file(name: str | None = None) -> ApiFileBuilder:
    """An api file. Its source is the module that calls this, such as `services/users/users.py`."""
    return _start(ApiFileBuilder, name)


def load_file(name: str | None = None) -> LoadFileBuilder:
    """A load file. Its source is the module that calls this, such as `load/checkout/peak.py`."""
    return _start(LoadFileBuilder, name)


test_file.__test__ = False  # type: ignore[attr-defined]
