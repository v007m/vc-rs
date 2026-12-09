"""The errors the engine layer raises."""

from __future__ import annotations

ENGINE_ERROR = -32000
METHOD_NOT_FOUND = -32601
INVALID_PARAMS = -32602
"""JSON-RPC's invalid-params code; vc answers a refused `initialize` with it."""
BUSY = -32001
"""vc's answer to a request past `MOST_CALLS`."""


class RpcError(Exception):
    """A JSON-RPC error the sidecar answered with."""

    def __init__(self, code: int, message: str, data: object = None) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.data = data


class EngineError(RpcError):
    """An engine error (-32000), with the Connect code name (`not_found`, `invalid_argument`, …)."""

    def __init__(self, message: str, connect_code: str, data: object = None) -> None:
        super().__init__(ENGINE_ERROR, message, data)
        self.connect_code = connect_code


class ConnectionLost(ConnectionError):  # noqa: N818
    """The connection to the sidecar is gone or broke the protocol."""


class SidecarError(Exception):
    """No `vc` binary was found, or the sidecar could not start."""


class VersionMismatchError(SidecarError):
    """The sidecar speaks a different major contract version."""


class OptionError(ValueError):
    """An option the call cannot take, refused before anything is sent to the engine."""

    def __init__(self, option: str, message: str) -> None:
        super().__init__(f"{option}: {message}")
        self.option = option
