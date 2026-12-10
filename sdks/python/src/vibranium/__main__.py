"""`python -m vibranium build [--portable]`, the entry `vc build` runs for Python (D1080)."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence

from vibranium._build import build


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="python -m vibranium")
    commands = parser.add_subparsers(dest="command", required=True)
    built = commands.add_parser(
        "build", help="write the code tests as YAML to .vibranium/build/py/, as vc build does"
    )
    built.add_argument(
        "--portable", action="store_true", help="exit 1 when a test runs only in the test runner"
    )
    built.add_argument("--root", default=".", help="the project root (default: this folder)")
    return parser


def main(args: Sequence[str] | None = None) -> int:
    """Runs the command; gives its exit code: 0 built, 1 runner-only tests under --portable, 2 failed."""
    try:
        parsed = _parser().parse_args(args)
    except SystemExit as stop:
        return stop.code if isinstance(stop.code, int) else 2
    return build(root=parsed.root, portable=parsed.portable).exit


if __name__ == "__main__":
    sys.exit(main())
