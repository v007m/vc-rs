"""Which `vc` binary the SDK starts: `VIBRANIUM_BIN`, else the one bundled in the wheel; never PATH (D1082)."""

from __future__ import annotations

import sys
from collections.abc import Mapping
from pathlib import Path

from vibranium._errors import SidecarError

BUNDLED_DIR = Path(__file__).resolve().parent / "_bin"
"""Where a platform wheel puts `vc` (`scripts/platform_wheel.py`)."""


def bundled_binary(folder: Path = BUNDLED_DIR, platform: str = sys.platform) -> Path:
    """The path a platform wheel's `vc` is at, whether or not it is there."""
    return folder / ("vc.exe" if platform == "win32" else "vc")


def vc_binary(
    env: Mapping[str, str], folder: Path = BUNDLED_DIR, platform: str = sys.platform
) -> str:
    """The `vc` binary: `VIBRANIUM_BIN`, else the one the platform wheel bundles."""
    given = env.get("VIBRANIUM_BIN")
    if given:
        return given
    bundled = bundled_binary(folder, platform)
    if bundled.is_file():
        return str(bundled)
    raise SidecarError(
        "VIBRANIUM_BIN is not set and this vibranium install has no bundled vc (a wheel built "
        "for no platform, or a source install): set VIBRANIUM_BIN to the path of the vc binary, "
        "or install a platform wheel of vibranium (the SDK never looks on PATH)"
    )
