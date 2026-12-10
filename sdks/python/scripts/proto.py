"""Regenerates the SDK's protobuf types from proto/ (D101), or with `--check` fails when they are stale.

Runs `buf generate` (buf and protoc pinned in mise.toml) into a temporary folder with
buf.gen.yaml, then copies the `*_pb2.py` and `*_pb2.pyi` files into src/, or compares them.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
PROTO = HERE.parent.parent / "proto"
GEN_DIRS = ("vibranium/engine/v1", "vibranium/results/v1")


def _generated(root: Path) -> dict[str, bytes]:
    out: dict[str, bytes] = {}
    for folder in GEN_DIRS:
        for path in sorted((root / folder).glob("*_pb2.py*")):
            out[f"{folder}/{path.name}"] = path.read_bytes()
    return out


def _generate(out: Path) -> Path:
    buf = shutil.which("buf")
    if buf is None:
        raise SystemExit("buf is not installed: run `mise install` at the repository root")
    command = [buf, "generate", str(PROTO), "--template", "buf.gen.yaml", "-o", str(out)]
    subprocess.run(command, cwd=HERE, check=True)  # noqa: S603
    return out / "src"


def main(args: list[str]) -> int:
    check = args == ["--check"]
    if args and not check:
        print("usage: python scripts/proto.py [--check]", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory(prefix="vc-sdk-py-proto-") as tmp:
        fresh = _generated(_generate(Path(tmp)))
        have = _generated(HERE / "src")
        if check:
            stale = [f"missing {name}" for name in fresh if name not in have]
            stale += [f"extra {name}" for name in have if name not in fresh]
            stale += [f"changed {n}" for n in fresh if n in have and have[n] != fresh[n]]
            if stale:
                print("src/ is stale; run `uv run python scripts/proto.py`:", file=sys.stderr)
                print("\n".join(f"  {line}" for line in stale), file=sys.stderr)
                return 1
            print(f"src/ matches proto/ ({len(fresh)} files)")
            return 0
        for name, data in fresh.items():
            (HERE / "src" / name).write_bytes(data)
        print(f"wrote {len(fresh)} files")
        return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
