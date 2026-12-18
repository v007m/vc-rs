"""One api of a `*.api.yaml` file."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Literal, NewType, Self, TypeAlias

from vibranium._callback import InlineFunction, hook_ref
from vibranium._matchers import Matcher
from vibranium._node import UNSET, Field, Unset, Valueish, ValueMap, merged
from vibranium._request import RequestNode
from vibranium._site import capture_site

HttpMethod: TypeAlias = Literal["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]
ApiType: TypeAlias = Literal["http", "graphql", "sse", "websocket", "grpc", "jsonrpc"]
HookRef: TypeAlias = str | InlineFunction
AiFormat: TypeAlias = Literal[
    "openai-chat", "openai-responses", "anthropic", "gemini", "custom", "openai-embeddings"
]

PluginFormat = NewType("PluginFormat", str)
"""A format a format plugin adds, by the name its manifest gives it (D1442)."""


def plugin_format(name: str) -> PluginFormat:
    """A format plugin's format for `ai`: `api("ask").ai(plugin_format("gemini-array"))`.

    Any name passes here; `vc check` knows it once `vc plugin add` records the plugin (V2302
    before).
    """
    return PluginFormat(name)


def fn_list(refs: Sequence[HookRef]) -> Valueish:
    """`beforeRequest`/`afterResponse` entries: hook references, or inline functions (D340)."""
    return [{"script": hook_ref(ref)} for ref in refs]


def _opt(value: Valueish | None) -> Valueish:
    return UNSET if value is None else value


def ai_block(
    format: AiFormat | PluginFormat | None, price: str | None, paths: ValueMap | None
) -> Valueish:
    """An `ai` block: the answer's format, its price key, and a `custom` body's `paths`."""
    return {"format": _opt(format), "price": _opt(price), "paths": _opt(paths)}


class ApiBuilder(RequestNode):
    """One api of a `*.api.yaml` file."""

    def type(self, api_type: ApiType) -> Self:
        return self._with("type", api_type)

    def method(self, method: HttpMethod) -> Self:
        return self._with("method", method)

    def path(self, path: str) -> Self:
        """Appended to the file's `baseUrl`: `path(f"/users/{v('userId')}")`."""
        return self._with("path", path)

    def get(self, path: str) -> Self:
        """A `GET`: the default, so only `path` is written, and a method set before is dropped."""
        return self._with_all(
            [("method", UNSET, "replace"), ("path", path, "replace")], capture_site()
        )

    def post(self, path: str) -> Self:
        return self.method("POST").path(path)

    def put(self, path: str) -> Self:
        return self.method("PUT").path(path)

    def patch(self, path: str) -> Self:
        return self.method("PATCH").path(path)

    def delete(self, path: str) -> Self:
        return self.method("DELETE").path(path)

    def http_retry(self, retry: int | ValueMap) -> Self:
        """Transport retry for this api (`http.retry`): a count, or `{max, on, methods, backoff}`."""
        return self._with("http", {"retry": retry}, "merge")

    def save_on(self, status: int | str | Sequence[int | str] | Matcher) -> Self:
        """The statuses on which `save` applies."""
        return self._with("saveOn", status)

    def effect(self, effect: Literal["read", "change", "delete"]) -> Self:
        return self._with("effect", effect)

    def cleanup(self, api: str, values: ValueMap | None = None, /, **more: Valueish) -> Self:
        """How to undo a successful call: `cleanup('delete', userId=body('$.id'))`."""
        extra = merged(values, more)
        return self._with("cleanup", {"call": api, "vars": extra or UNSET})

    def operation_id(self, operation_id: str) -> Self:
        return self._with("operationId", operation_id)

    def before_request(self, *refs: HookRef) -> Self:
        """Request hooks, `path#export` or Python functions; later calls add more."""
        return self._with("beforeRequest", fn_list(refs), "append")

    def after_response(self, *refs: HookRef) -> Self:
        return self._with("afterResponse", fn_list(refs), "append")

    def deprecated(self, deprecated: bool = True) -> Self:
        return self._with("deprecated", deprecated)

    def graphql(
        self,
        document: Valueish,
        *,
        operation_name: str | None = None,
        variables: Valueish | Unset = UNSET,
    ) -> Self:
        """A `graphql` api's operation: its document (text or `file('…')`), name and variables."""
        value = {
            "document": document,
            "operationName": _opt(operation_name),
            "variables": variables,
        }
        return self._with("graphql", value)

    def jsonrpc(self, method: str, *, params: Valueish | Unset = UNSET) -> Self:
        """A `jsonrpc` api's method, sent as written, and its params (a map or a list)."""
        return self._with("jsonrpc", {"method": method, "params": params})

    def grpc(self, rpc: str) -> Self:
        """A `grpc` api's method on the file's service."""
        return self._with("grpc", {"rpc": rpc})

    def sse(self, *, reconnect: bool | None = None) -> Self:
        """This api's `sse` options, over the file's."""
        return self._with("sse", {"reconnect": _opt(reconnect)})

    def ai(
        self,
        format: AiFormat | PluginFormat | Literal[False] | None = None,
        *,
        price: str | None = None,
        paths: ValueMap | None = None,
    ) -> Self:
        """How a model's answer is read, key by key over the file's; `ai(False)` reads none."""
        if format is False:
            return self._with("ai", False)
        return self._with("ai", ai_block(format, price, paths))


def api(api_id: str, name: str | None = None) -> ApiBuilder:
    """An api: `api('create', 'Create a user').post('/users')`."""
    site = capture_site()
    fields = [Field("id", api_id, site)]
    if name is not None:
        fields.append(Field("name", name, site))
    return ApiBuilder(fields, site)
