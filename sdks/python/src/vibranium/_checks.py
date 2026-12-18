"""Checks: the `expect` block of a test or api, built from subjects and matchers."""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import Literal, TypeAlias, TypedDict, Unpack, cast

from vibranium._callback import InlineFunction, hook_ref
from vibranium._matchers import Matchable, Matcher
from vibranium._node import BuildContext, Plain, Valueish, build_value
from vibranium._site import CallSite, capture_site
from vibranium._values import Literal as TemplateLiteral
from vibranium._values import Template

Phase: TypeAlias = Literal[
    "dns",
    "connect",
    "tls",
    "firstByte",
    "download",
    "total",
    "firstToken",
    "firstAnswerToken",
    "perToken",
]
Rate: TypeAlias = Literal["outputTokens"]
Scorer: TypeAlias = Literal[
    "match",
    "numeric",
    "similarity",
    "toolCalls",
    "trajectory",
    "constraints",
    "refusal",
    "leak",
    "choice",
    "judge",
    "embedding",
]


@dataclass(frozen=True)
class Check:
    """One check: a path under `expect`, its value, and where it was written."""

    path: tuple[str, ...]
    value: Valueish
    site: CallSite
    append: bool = False


@dataclass
class _TreeNode:
    site: CallSite
    value: Valueish = None
    items: list[Valueish] | None = None
    children: dict[str, _TreeNode] | None = None


def _place(tree: dict[str, _TreeNode], check: Check) -> None:
    if not check.path:
        raise TypeError("a check needs a path")
    head, rest = check.path[0], check.path[1:]
    node = tree.get(head)
    if rest:
        children = node.children if node is not None else None
        if children is None:
            children = {}
            tree[head] = _TreeNode(check.site, children=children)
        _place(children, Check(rest, check.value, check.site, check.append))
        return
    if check.append:
        earlier = node.items if node is not None and node.items is not None else []
        items = [*earlier, check.value]
        tree[head] = _TreeNode(node.site if node else check.site, items=items)
        return
    tree[head] = _TreeNode(check.site, value=check.value)


def _build_tree(tree: dict[str, _TreeNode], ctx: BuildContext) -> Plain:
    out: dict[str, Plain] = {}
    for key, node in tree.items():
        at = ctx.at(key)
        at.record(node.site)
        if node.children is not None:
            out[key] = _build_tree(node.children, at)
        elif node.items is not None:
            out[key] = build_value(node.items, at)
        else:
            out[key] = build_value(node.value, at)
    return out


@dataclass(frozen=True)
class Expect:
    """A test's or api's checks; a later `expect(…)` adds to the earlier ones."""

    checks: tuple[Check, ...] = field(default_factory=tuple)

    def merge_with(self, next_value: Valueish) -> Valueish:
        if isinstance(next_value, Expect):
            return Expect((*self.checks, *next_value.checks))
        return next_value

    def __vc_build__(self, ctx: BuildContext) -> Plain:
        tree: dict[str, _TreeNode] = {}
        for check in self.checks:
            _place(tree, check)
        return _build_tree(tree, ctx)


class CheckSubject(Matchable[Check]):
    """What a check looks at, waiting for a matcher: `header('content-type')`."""

    def __init__(self, path: Sequence[str]) -> None:
        self._path = tuple(path)

    def _apply(self, matcher: Matcher) -> Check:
        return Check(self._path, matcher, capture_site())

    def equals(self, value: Valueish) -> Check:
        return Check(self._path, value, capture_site())

    def describe(self) -> str:
        return ".".join(self._path)


CheckLike: TypeAlias = Check | Expect | CheckSubject


def checks(items: Iterable[CheckLike]) -> Expect:
    """The checks as one `expect` block; a subject without a matcher is an error."""
    found: list[Check] = []
    for item in items:
        if isinstance(item, Expect):
            found.extend(item.checks)
        elif isinstance(item, CheckSubject):
            raise TypeError(f"{item.describe()} needs a matcher, such as .equals(…) or .exists()")
        elif isinstance(item, Check):
            found.append(item)
        else:
            raise TypeError(f"{item!r} is not a check")
    return Expect(tuple(found))


def body_path(path: str) -> str:
    """A JSONPath without its `$.`: `$.items[0]` is `items[0]`, `$` is empty."""
    if path in {"$", "$."}:
        return ""
    if path.startswith("$."):
        return path[2:]
    if path.startswith("$["):
        return path[1:]
    return path


class BodyPath(CheckSubject):
    """A path into the response body: a check subject, and in a value the template that reads it."""

    def __init__(self, path: str) -> None:
        inner = body_path(path)
        written = "$" if inner == "" else inner if path.startswith("$.") else path
        super().__init__(("body", "match", written))
        sep = "" if inner == "" or inner.startswith("[") else "."
        self._template = Template(f"response.body{sep}{inner}")
        self.path = path

    def pipe(self, name: str, *args: TemplateLiteral) -> Template:
        return self._template.pipe(name, *args)

    def __str__(self) -> str:
        return str(self._template)

    def __repr__(self) -> str:
        return f"body({self.path!r})"

    def __vc_build__(self, ctx: BuildContext) -> Plain:
        return str(self._template)


def body(path: str) -> BodyPath:
    """`body('$.id').type('string')` as a check; `body('$.id')` as a value is `${response.body.id}`."""
    return BodyPath(path)


def status(*codes: int | str | Matcher) -> Check:
    """`status(200)`, `status(204, 404)` or `status(is_.lt(500))`."""
    if not codes:
        raise TypeError("status() needs at least one code or a matcher")
    first = codes[0]
    if isinstance(first, Matcher):
        return Check(("status",), first, capture_site())
    value: Valueish = first if len(codes) == 1 else list(codes)
    return Check(("status",), value, capture_site())


def header(name: str) -> CheckSubject:
    return CheckSubject(("headers", name))


def trailer(name: str) -> CheckSubject:
    return CheckSubject(("trailers", name))


def status_message() -> CheckSubject:
    return CheckSubject(("statusMessage",))


def exit_code() -> CheckSubject:
    """A `command:` step's exit code, `None` when a signal ended it: `exit_code().equals(0)`."""
    return CheckSubject(("exitCode",))


def stdout() -> CheckSubject:
    """A `command:` step's standard output, raw: `stdout().contains('migrated')`."""
    return CheckSubject(("stdout",))


def stderr() -> CheckSubject:
    """A `command:` step's standard error, raw: `stderr().equals('')`."""
    return CheckSubject(("stderr",))


def timing(phase: Phase) -> CheckSubject:
    """A timing phase: `timing('total').lt('500ms')`; the token phases are an `ai` stream's."""
    return CheckSubject(("timing", phase))


def rate(metric: Rate) -> CheckSubject:
    """An `ai` api's output rate in tokens a second: `rate('outputTokens').gte(20)`."""
    return CheckSubject(("rate", metric))


def body_size() -> CheckSubject:
    return CheckSubject(("body", "size"))


def body_equals(value: Valueish) -> Check:
    return Check(("body", "equals"), value, capture_site())


def schema(value: Valueish) -> Check:
    return Check(("body", "schema"), value, capture_site())


def cel(label: str, expression: str) -> Check:
    return Check(("cel", label), expression, capture_site())


def score(label: str, scorer: Scorer, **entry: Valueish) -> Check:
    """A score for a model's answer, by label: `score("cites", "match", value="refund", threshold=1)`.

    `entry` takes `of`, `threshold`, `weight` and the scorer's own keys, as YAML writes them
    (`allowExtra=True`); without a `threshold`, or with `weight=0`, the entry is measured only.
    """
    return Check(("scores", label), {"scorer": scorer, **entry}, capture_site())


def plugin_score(label: str, scorer: str, **entry: Valueish) -> Check:
    """A score from a scorer a plugin adds, by label:
    `plugin_score("civil", "toxicity", attributes=["insult"], threshold=0.5)`.

    `scorer` is the name the plugin's manifest gives it, so it is any text where `score()` takes
    only a built-in name; `entry` takes `of`, `threshold`, `weight` and the keys the plugin's
    schema asks for, as YAML writes them. `vc check` holds those keys to the schema (V2328).
    """
    return Check(("scores", label), {"scorer": scorer, **entry}, capture_site())


JudgeMode: TypeAlias = Literal["single", "reference", "pairwise"]


class ScoreKeys(TypedDict, total=False):
    """The keys every score entry takes."""

    threshold: float
    """From 0 to 1; without one the entry is measured only."""
    weight: float
    """1 unless written; 0 makes the entry measured only."""
    of: Valueish
    """What is scored; the answer's text when left out."""


class JudgeKeys(ScoreKeys, total=False):
    """A `judge` entry's optional keys, as YAML writes them."""

    mode: JudgeMode
    """`single` (the default), `reference` (with `reference`) or `pairwise` (with `against`)."""
    question: Valueish
    conversation: Valueish
    """The turns, a list of messages or a text; the answer's `response.ai.messages` when left out."""
    contexts: Valueish
    """The answer's `response.ai.contexts` when left out."""
    reference: Valueish
    against: Valueish
    criteria: Valueish
    """Criteria added to the rubric's own; a template."""
    samples: int
    """From 1 to 32; the score is the mean of the decided samples."""
    logprobs: bool
    """Weighs the verdict by the judge's token probabilities (G-Eval)."""


def _written(keys: Mapping[str, object]) -> dict[str, Valueish]:
    """`keys` as an entry's values: each is one of the TypedDict's `Valueish` fields."""
    return cast("dict[str, Valueish]", dict(keys))


def judge(label: str, judge: str, rubric: str, **keys: Unpack[JudgeKeys]) -> Check:
    """A model's grade of the answer, by label: `judge("grounded", "judges#strict", "faithfulness")`.

    `judge` names the judge api (`judges#strict`) and `rubric` a preset or a project rubric from
    `rubrics/<name>.yaml`; `keys` are the entry's other keys, as YAML writes them.
    """
    entry = {"scorer": "judge", "judge": judge, "rubric": rubric, **_written(keys)}
    return Check(("scores", label), entry, capture_site())


def embedding(label: str, api: str, expected: Valueish, **keys: Unpack[ScoreKeys]) -> Check:
    """The answer's cosine similarity to `expected` through an embeddings api, by label:
    `embedding("close", "embeddings#small", "Refunds take 5 days.", threshold=0.85)`.
    """
    entry = {"scorer": "embedding", "api": api, "expected": expected, **_written(keys)}
    return Check(("scores", label), entry, capture_site())


def custom(function: str | InlineFunction) -> Check:
    """A check run by a hook, `hooks/checks.ts#isSorted`, or by a Python function (tier 3, D340)."""
    return Check(("custom",), {"script": hook_ref(function)}, capture_site(), append=True)


def errors(value: Valueish) -> Check:
    return Check(("errors",), value, capture_site())


def error(value: Valueish) -> Check:
    """A `jsonrpc` answer's `error`, matched per path as `body.match`: `error({"code": -32001})`."""
    return Check(("error",), value, capture_site())


def messages(value: Valueish) -> Check:
    return Check(("messages",), value, capture_site())


def ai(value: Valueish) -> Check:
    """An `ai` api's answer, matched per path as `body.match`: `ai({"text": {"$contains": "Paris"}})`."""
    return Check(("ai",), value, capture_site())


def replace() -> Check:
    """Replaces the api's checks instead of adding to them."""
    return Check(("replace",), True, capture_site())


def check(path: Sequence[str], value: Valueish) -> Check:
    """Any key under `expect`, as written."""
    return Check(tuple(path), value, capture_site())
