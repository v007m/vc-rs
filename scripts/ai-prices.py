"""Regenerates crates/model/data/ai-prices.json, the vendored price table of `response.ai.cost` (D1176).

Reads LiteLLM's model_prices_and_context_window.json (MIT, credited in NOTICE) at one commit, keeps
the models named in MODELS and every dated snapshot of them (`gpt-4o-mini-2024-07-18`), since an
api answers with the snapshot's name, and converts USD per token to USD per 1M tokens. The gates
never run it: a refresh is a reviewed change to the table.

    python3 scripts/ai-prices.py                 # the latest commit on main
    python3 scripts/ai-prices.py --commit <sha>  # one commit
    python3 scripts/ai-prices.py --from <file> --commit <sha>  # a copy already downloaded
"""

from __future__ import annotations

import argparse
import datetime
import json
import re
import urllib.request
from decimal import Decimal
from pathlib import Path

REPO = "BerriAI/litellm"
FILE = "model_prices_and_context_window.json"
OUT = Path(__file__).resolve().parent.parent / "crates" / "model" / "data" / "ai-prices.json"
AGENT = {"User-Agent": "ai-prices-refresh"}

# The text models the table keeps, by the name each provider's api answers with.
MODELS = (
    # OpenAI
    "gpt-4o", "gpt-4o-mini", "gpt-4.1", "gpt-4.1-mini", "gpt-4.1-nano",
    "o1", "o3", "o3-mini", "o4-mini",
    "gpt-5", "gpt-5-mini", "gpt-5-nano", "gpt-5.1", "gpt-5.2",
    "gpt-5.4", "gpt-5.4-mini", "gpt-5.4-nano", "gpt-5.5", "gpt-5.6",
    # Anthropic
    "claude-haiku-4-5", "claude-sonnet-4-5", "claude-sonnet-4-6",
    "claude-opus-4-5", "claude-opus-4-6", "claude-opus-4-7",
    "claude-sonnet-5", "claude-opus-5", "claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5",
    # Gemini, whose keys LiteLLM writes as `gemini/<model>`
    "gemini-2.5-pro", "gemini-2.5-flash", "gemini-2.5-flash-lite",
    "gemini-3.1-flash-lite", "gemini-3.5-flash", "gemini-3.5-flash-lite",
)

# LiteLLM's field for each of the table's prices.
FIELDS = (
    ("input", "input_cost_per_token"),
    ("output", "output_cost_per_token"),
    ("cachedInput", "cache_read_input_token_cost"),
    ("cacheWrite", "cache_creation_input_token_cost"),
)

DATED = re.compile(r"-(\d{4}-\d{2}-\d{2}|\d{8})$")


def _get(url: str) -> bytes:
    request = urllib.request.Request(url, headers=AGENT)
    with urllib.request.urlopen(request, timeout=60) as response:  # noqa: S310 - a fixed https url
        return response.read()


def _latest() -> str:
    url = f"https://api.github.com/repos/{REPO}/commits/main"
    request = urllib.request.Request(url, headers={**AGENT, "Accept": "application/vnd.github.sha"})
    with urllib.request.urlopen(request, timeout=60) as response:  # noqa: S310 - a fixed https url
        return response.read().decode().strip()


def _per_million(per_token: float) -> float:
    return float(Decimal(repr(per_token)) * 1_000_000)


def _row(entry: dict) -> dict | None:
    row = {}
    for ours, theirs in FIELDS:
        value = entry.get(theirs)
        if value is not None:
            row[ours] = _per_million(value)
    return row if "input" in row and "output" in row else None


def _rows(source: dict) -> dict[str, dict]:
    rows: dict[str, dict] = {}
    for key, entry in source.items():
        if not isinstance(entry, dict) or entry.get("mode") != "chat":
            continue
        name = key.removeprefix("gemini/") if entry.get("litellm_provider") == "gemini" else key
        if "/" in name or DATED.sub("", name) not in MODELS:
            continue
        row = _row(entry)
        if row is not None:
            rows[name] = row
    return dict(sorted(rows.items()))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--commit", help="the LiteLLM commit to read; the latest on main when left out")
    parser.add_argument("--from", dest="source", type=Path, help="a downloaded copy of the file at --commit")
    args = parser.parse_args()
    if args.source and not args.commit:
        parser.error("--from needs the --commit it was downloaded at")
    commit = args.commit or _latest()
    text = args.source.read_bytes() if args.source else _get(f"https://raw.githubusercontent.com/{REPO}/{commit}/{FILE}")
    rows = _rows(json.loads(text))
    missing = [model for model in MODELS if model not in rows]
    if missing:
        raise SystemExit(f"not in LiteLLM at {commit}: {', '.join(missing)}")
    table = {
        "snapshot": datetime.date.today().isoformat(),
        "source": f"https://github.com/{REPO}/blob/{commit}/{FILE}",
        "license": "MIT, Copyright (c) 2023 Berri AI; see NOTICE",
        "currency": "USD",
        "unit": "1M tokens",
        "models": rows,
    }
    OUT.write_text(json.dumps(table, indent=2) + "\n", encoding="utf-8", newline="")
    print(f"wrote {len(rows)} models from {commit} to {OUT}")


if __name__ == "__main__":
    main()
