"""Text scalars, quoted exactly as the npm `yaml` 2.9.1 library quotes them (D1057, D1113).

The TypeScript SDK emits with that library; this port of its string rules (lineWidth 0,
no folding, YAML 1.2 core schema) makes both SDKs write the same bytes for the same tree.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass, replace

MIN_MULTILINE = 40

_DOC_MARKER = re.compile(r"^(%|---|\.\.\.)", re.MULTILINE)
_CONTROL = re.compile("[\x00-\x08\x0b-\x1f\x7f-\x9f\ud800-\udfff]")
_FLOW_INDICATOR = re.compile(r"[\[\]{},]")
_PLAIN_BAD = re.compile(
    r"^[\n\t ,\[\]{}#&*!|>'\"%@`]|^[?-]\Z|^[?-][ \t]|[\n:][ \t]|[ \t]\n|[\n\t ]#|[\n\t :]\Z"
)
_NOT_TEXT = [
    re.compile(r"(?:[Tt]rue|TRUE|[Ff]alse|FALSE)"),
    re.compile(r"(?:~|[Nn]ull|NULL)?"),
    re.compile(r"0o[0-7]+"),
    re.compile(r"[-+]?[0-9]+"),
    re.compile(r"0x[0-9a-fA-F]+"),
    re.compile(r"(?:[-+]?\.(?:inf|Inf|INF)|\.nan|\.NaN|\.NAN)"),
    re.compile(r"[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)[eE][-+]?[0-9]+"),
    re.compile(r"[-+]?(?:\.[0-9]+|[0-9]+\.[0-9]*)"),
]
_SPECIAL_ESCAPES = {
    "0000": "\\0",
    "0007": "\\a",
    "000b": "\\v",
    "001b": "\\e",
    "0085": "\\N",
    "00a0": "\\_",
    "2028": "\\L",
    "2029": "\\P",
}
_BLOCK_END_NEWLINES = re.compile(r"(^|(?<!\n))\n+(?!\n|\Z)")


@dataclass(frozen=True)
class Ctx:
    """The parts of the library's stringify context that text scalars read."""

    indent: str = ""
    implicit_key: bool = False
    in_flow: bool = False
    force_block_indent: bool = False


@dataclass
class Text:
    """A written scalar, and whether it ends with a keep (`+`) chomp."""

    text: str
    chomp_keep: bool = False


def _has_marker(value: str) -> bool:
    return _DOC_MARKER.search(value) is not None


def _json(value: str) -> str:
    text = json.dumps(value, ensure_ascii=False)
    return re.sub("[\ud800-\udfff]", lambda m: f"\\u{ord(m.group(0)):04x}", text)


def _unicode_escape(code: str) -> str:
    if code in _SPECIAL_ESCAPES:
        return _SPECIAL_ESCAPES[code]
    return "\\x" + code[2:] if code.startswith("00") else "\\u" + code


def _newline_escape(text: str, i: int, indent: str) -> tuple[str, int]:
    """Turn the `\\n` at i into real line breaks; returns the text and the new i."""
    out = "\n\n"
    while text[i + 2 : i + 4] == "\\n" and text[i + 4 : i + 5] != '"':
        out += "\n"
        i += 2
    out += indent
    if text[i + 2 : i + 3] == " ":
        out += "\\"
    return out, i + 1


def double_quoted(value: str, ctx: Ctx) -> str:
    """The library's doubleQuotedString, without folding."""
    text = _json(value)
    indent = ctx.indent or ("  " if _has_marker(value) else "")
    out, start, i = "", 0, 0
    while i < len(text):
        if text[i] == " " and text[i + 1 : i + 3] == "\\n":
            out += text[start:i] + "\\ "
            i += 1
            start = i
        if text[i] == "\\":
            nxt = text[i + 1 : i + 2]
            if nxt == "u":
                out += text[start:i] + _unicode_escape(text[i + 2 : i + 6])
                i += 5
                start = i + 1
            elif nxt == "n" and not (
                ctx.implicit_key or text[i + 2 : i + 3] == '"' or len(text) < MIN_MULTILINE
            ):
                out += text[start:i]
                breaks, i = _newline_escape(text, i, indent)
                out += breaks
                start = i + 1
            else:
                i += 1
        i += 1
    return out + text[start:] if start else text


def single_quoted(value: str, ctx: Ctx) -> str:
    """The library's singleQuotedString, without folding."""
    if (ctx.implicit_key and "\n" in value) or re.search(r"[ \t]\n|\n[ \t]", value):
        return double_quoted(value, ctx)
    indent = ctx.indent or ("  " if _has_marker(value) else "")
    body = re.sub(r"\n+", lambda m: f"{m.group(0)}\n{indent}", value.replace("'", "''"))
    return f"'{body}'"


def quoted(value: str, ctx: Ctx) -> str:
    """Single quotes when the text holds only double quotes, else double quotes."""
    if '"' in value and "'" not in value:
        return single_quoted(value, ctx)
    return double_quoted(value, ctx)


def _chomp(value: str) -> tuple[str, str, str]:
    """The chomp indicator, the value without its trailing whitespace, and that whitespace."""
    end_start = len(value)
    while end_start > 0 and value[end_start - 1] in "\n\t ":
        end_start -= 1
    end = value[end_start:]
    newline = end.find("\n")
    if newline == -1:
        return "-", value[:end_start], end
    if value == end or newline != len(end) - 1:
        return "+", value[:end_start], end
    return "", value[:end_start], end


def _lead(value: str) -> tuple[bool, str, str]:
    """Whether the text starts with a space, its leading line breaks, and the rest."""
    with_space, newline_at, at = False, -1, 0
    while at < len(value):
        ch = value[at]
        if ch == " ":
            with_space = True
        elif ch == "\n":
            newline_at = at
        else:
            break
        at += 1
    start = value[: newline_at + 1 if newline_at < at else at]
    return with_space, start, value[len(start) :]


def block_literal(value: str, ctx: Ctx) -> Text:
    """The library's blockString as a literal (`|`) block; lineWidth 0 never folds."""
    if re.search(r"\n[\t ]+\Z", value):
        return Text(quoted(value, ctx))
    indent = ctx.indent or ("  " if ctx.force_block_indent or _has_marker(value) else "")
    if not value:
        return Text("|\n")
    chomp, value, end = _chomp(value)
    if end:
        end = end[:-1] if end.endswith("\n") else end
        end = _BLOCK_END_NEWLINES.sub(lambda m: m.group(0) + indent, end)
    with_space, start, value = _lead(value)
    start = re.sub(r"\n+", lambda m: m.group(0) + indent, start)
    header = ("2" if indent else "1") * with_space + chomp
    value = re.sub(r"\n+", lambda m: m.group(0) + indent, value)
    return Text(f"|{header}\n{indent}{start}{value}{end}", chomp_keep=chomp == "+")


def _reads_as_other_type(text: str) -> bool:
    return any(pattern.fullmatch(text) for pattern in _NOT_TEXT)


def _plain(value: str, ctx: Ctx) -> Text:  # noqa: PLR0911 -- one return per rule of yaml 2.9.1
    if (ctx.implicit_key and "\n" in value) or (ctx.in_flow and _FLOW_INDICATOR.search(value)):
        return Text(quoted(value, ctx))
    if _PLAIN_BAD.search(value):
        if ctx.implicit_key or ctx.in_flow or "\n" not in value:
            return Text(quoted(value, ctx))
        return block_literal(value, ctx)
    if not ctx.implicit_key and not ctx.in_flow and "\n" in value:
        return block_literal(value, ctx)
    if _has_marker(value):
        if ctx.indent == "":
            return block_literal(value, replace(ctx, force_block_indent=True))
        if ctx.implicit_key and ctx.indent == "  ":
            return Text(quoted(value, ctx))
    text = re.sub(r"\n+", lambda m: f"{m.group(0)}\n{ctx.indent}", value)
    if _reads_as_other_type(text):
        return Text(quoted(value, ctx))
    return Text(text)


def text_scalar(value: str, ctx: Ctx) -> Text:
    """A text scalar: plain where it reads back as the same text, quoted or a block otherwise."""
    if _CONTROL.search(value):
        return Text(double_quoted(value, ctx))
    return _plain(value, ctx)
