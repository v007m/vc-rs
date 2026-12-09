"""A failed vc test instance as pytest shows it: the failure, each failed check with its diff and
source place, and the request and response as vc gave them, redacted (D338)."""

from __future__ import annotations

import os
from collections.abc import Callable

from vibranium import BUILD_ROOT, CallSite, format_site
from vibranium.results.v1 import results_pb2 as results_pb

SiteOf = Callable[[str, int, int], CallSite | None]
"""Where a place vc gives lies: the builder call for a code test, else `None`."""

_KIND_PREFIX = "CHECK_KIND_"


def _place(span: results_pb.Span, root: str, site_of: SiteOf) -> str | None:
    if not span.file:
        return None
    line, column = span.start_line or 1, span.start_column or 1
    site = site_of(span.file, line, column) if span.file.startswith(BUILD_ROOT) else None
    return format_site(site or CallSite(os.path.join(root, span.file), line, column), root)


def _check_lines(check: results_pb.Check, root: str, site_of: SiteOf) -> list[str]:
    kind = results_pb.CheckKind.Name(check.kind).removeprefix(_KIND_PREFIX).lower()
    what = f"{kind} {check.target}" if check.HasField("target") else kind
    if check.HasField("error"):
        got = check.error
    else:
        actual = check.actual if check.HasField("actual") else "nothing"
        got = f"expected {check.expected or '?'}, got {actual}"
    code = f" [{check.code}]" if check.HasField("code") else ""
    lines = [f"  ✗ {what}: {got}{code}"]
    if check.HasField("diff"):
        lines += [f"      {line}" for line in check.diff.split("\n")]
    at = _place(check.span, root, site_of)
    if at:
        lines.append(f"    --> {at}")
    return lines


def _body(data: bytes) -> str:
    return data.decode("utf-8", errors="replace")


def _exchange_lines(exchange: results_pb.Exchange) -> list[str]:
    status = str(exchange.status) if exchange.HasField("status") else "no response"
    lines = [f"  {exchange.method} {exchange.url} → {status}"]
    lines += [f"    > {h.name}: {h.value}" for h in exchange.request_headers]
    if exchange.request_body:
        lines.append(f"    > {_body(exchange.request_body)}")
    lines += [f"    < {h.name}: {h.value}" for h in exchange.response_headers]
    if exchange.response_body:
        cut = " …" if exchange.body_truncated else ""
        lines.append(f"    < {_body(exchange.response_body)}{cut}")
    return lines


def failure_text(test: results_pb.Test, root: str, site_of: SiteOf) -> str:
    """Why `test` failed or was blocked. The exchanges are vc's, which it redacted (D338)."""
    if test.HasField("blocked_by"):
        headline = f"blocked by {test.blocked_by}"
    else:
        failure = test.failure
        code = f" [{failure.code}]" if failure.HasField("code") else ""
        headline = f"{failure.message or 'failed'}{code}"
    action = f" (in {test.failure.action})" if test.failure.HasField("action") else ""
    lines = [f"{test.label or test.id or 'test'}: {headline}{action}"]
    for check in test.checks:
        if not check.passed:
            lines += _check_lines(check, root, site_of)
    if test.exchanges:
        lines += ["", "exchanges (redacted):"]
    for exchange in test.exchanges:
        lines += _exchange_lines(exchange)
    return "\n".join(lines)


class VcTestFailedError(AssertionError):
    """A vc test instance that failed or was blocked, as pytest's assertion error: the message
    holds the whole story, and pytest shows it without a Python traceback."""

    def __init__(self, test: results_pb.Test, text: str) -> None:
        super().__init__(text)
        self.test = test
        self.text = text
