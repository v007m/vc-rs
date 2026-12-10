"""Numbers written the way JavaScript writes them, so both SDKs emit the same text (D1113)."""

from __future__ import annotations

import math

_PLAIN_LIMIT = 21
_SMALL_LIMIT = -6


def _digits(value: float) -> tuple[str, int]:
    """The shortest round-trip digits of a positive float, and n with value = 0.d1d2… * 10^n."""
    mantissa, _, exponent = repr(value).partition("e")
    whole, _, fraction = mantissa.partition(".")
    digits = (whole + fraction).lstrip("0")
    leading = len(whole + fraction) - len(digits)
    n = len(whole) - leading + (int(exponent) if exponent else 0)
    return digits.rstrip("0") or "0", n


def _float_text(value: float) -> str:
    digits, n = _digits(value)
    k = len(digits)
    if k <= n <= _PLAIN_LIMIT:
        return digits + "0" * (n - k)
    if 0 < n <= _PLAIN_LIMIT:
        return f"{digits[:n]}.{digits[n:]}"
    if _SMALL_LIMIT < n <= 0:
        return f"0.{'0' * -n}{digits}"
    sign = "+" if n - 1 >= 0 else "-"
    head = digits[0] + (f".{digits[1:]}" if k > 1 else "")
    return f"{head}e{sign}{abs(n - 1)}"


def js_number(value: int | float) -> str:
    """`String(value)` in JavaScript; ints keep every digit."""
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        return str(value)
    if not math.isfinite(value):
        raise TypeError(f"{value} has no YAML form")
    if value == 0:
        return "-0" if math.copysign(1.0, value) < 0 else "0"
    text = _float_text(abs(value))
    return f"-{text}" if value < 0 else text
