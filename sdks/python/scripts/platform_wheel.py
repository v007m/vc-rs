"""Builds a platform wheel of `vibranium` with the `vc` binary at `vibranium/_bin/vc` (D1082).

    python scripts/platform_wheel.py <vc-binary> <wheel-platform-tag> <out-dir> [--from <pure-wheel>]

It takes the pure wheel (`uv build --wheel` makes one when `--from` is absent), retags it
`py3-none-<tag>`, marks it not pure, adds the binary with mode 0755 and writes a fresh RECORD.
It prints the new wheel's path. The release workflow runs it once per target (D1082).
"""

from __future__ import annotations

import base64
import hashlib
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent

TAG = re.compile(
    r"^(?:(?:manylinux|musllinux)_\d+_\d+_(?:x86_64|aarch64)"
    r"|macosx_\d+_\d+_(?:x86_64|arm64|universal2)"
    r"|win_(?:amd64|arm64))$"
)
"""The platform tags of D1082's targets."""

USAGE = (
    "usage: python scripts/platform_wheel.py <vc-binary> <wheel-platform-tag> <out-dir> "
    "[--from <pure-wheel>]"
)
_FIXED_TIME = (1980, 1, 1, 0, 0, 0)


def _digest(data: bytes) -> str:
    raw = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=")
    return f"sha256={raw.decode()}"


def _wheel_text(text: str, tag: str) -> str:
    """The WHEEL file, not pure, with the one tag `py3-none-<tag>`."""
    lines = [
        line
        for line in text.splitlines()
        if not line.startswith(("Tag:", "Root-Is-Purelib:")) and line.strip()
    ]
    return "\n".join([*lines, "Root-Is-Purelib: false", f"Tag: py3-none-{tag}"]) + "\n"


def _pure_wheel(work: Path) -> Path:
    uv = shutil.which("uv")
    if uv is None:
        raise SystemExit("error: uv is not installed; pass --from <pure-wheel>")
    subprocess.run([uv, "build", "--wheel", "--out-dir", str(work)], cwd=HERE, check=True)  # noqa: S603
    return next(work.glob("vibranium-*-py3-none-any.whl"))


def _entries(pure: zipfile.ZipFile, tag: str) -> tuple[str, list[tuple[zipfile.ZipInfo, bytes]]]:
    """The pure wheel's entries with WHEEL retagged and RECORD left out, and its dist-info folder."""
    kept: list[tuple[zipfile.ZipInfo, bytes]] = []
    dist_info = ""
    for info in pure.infolist():
        data = pure.read(info)
        folder, _, name = info.filename.partition("/")
        if folder.endswith(".dist-info"):
            dist_info = folder
            if name == "RECORD":
                continue
            if name == "WHEEL":
                data = _wheel_text(data.decode(), tag).encode()
        kept.append((info, data))
    if not dist_info:
        raise SystemExit("error: the pure wheel has no .dist-info folder")
    return dist_info, kept


def _binary_entry(binary: Path, tag: str) -> tuple[zipfile.ZipInfo, bytes]:
    name = "vc.exe" if tag.startswith("win_") else "vc"
    info = zipfile.ZipInfo(f"vibranium/_bin/{name}", _FIXED_TIME)
    info.external_attr = (0o100755 & 0xFFFF) << 16
    info.compress_type = zipfile.ZIP_DEFLATED
    return info, binary.read_bytes()


def platform_wheel(binary: Path, tag: str, out_dir: Path, pure: Path) -> Path:
    """Writes the platform wheel for `tag` into `out_dir` and gives its path."""
    with zipfile.ZipFile(pure) as source:
        dist_info, entries = _entries(source, tag)
    entries.append(_binary_entry(binary, tag))
    stem = pure.name.removesuffix("-py3-none-any.whl")
    target = out_dir / f"{stem}-py3-none-{tag}.whl"
    out_dir.mkdir(parents=True, exist_ok=True)
    record = [f"{info.filename},{_digest(data)},{len(data)}" for info, data in entries]
    record.append(f"{dist_info}/RECORD,,")
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as wheel:
        for info, data in entries:
            wheel.writestr(info, data)
        wheel.writestr(
            zipfile.ZipInfo(f"{dist_info}/RECORD", _FIXED_TIME), "\n".join(record) + "\n"
        )
    return target


def main(args: list[str]) -> int:
    pure_from = None
    if len(args) == 5 and args[3] == "--from":
        pure_from = Path(args[4])
        args = args[:3]
    if len(args) != 3:
        print(USAGE, file=sys.stderr)
        return 2
    binary, tag, out_dir = Path(args[0]), args[1], Path(args[2])
    if not TAG.match(tag):
        print(f"error: {tag} is not a platform tag of a vc target (D1082)", file=sys.stderr)
        return 2
    if not binary.is_file():
        print(f"error: {binary} is not a file", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory() as work:
        pure = pure_from or _pure_wheel(Path(work))
        print(platform_wheel(binary, tag, out_dir, pure))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
