"""`scripts/platform_wheel.py`: a pure wheel retagged for a platform, with `vc` at `vibranium/_bin/vc`."""

from __future__ import annotations

import base64
import hashlib
import importlib.util
import stat
import zipfile
from pathlib import Path
from types import ModuleType

import pytest

from vibranium._binary import vc_binary

SCRIPT = Path(__file__).resolve().parent.parent / "scripts" / "platform_wheel.py"
WHEEL = (
    "Wheel-Version: 1.0\nGenerator: hatchling 1.33.0\nRoot-Is-Purelib: true\nTag: py3-none-any\n"
)


def script() -> ModuleType:
    spec = importlib.util.spec_from_file_location("platform_wheel", SCRIPT)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def pure_wheel(folder: Path) -> Path:
    path = folder / "vibranium-1.2.3-py3-none-any.whl"
    with zipfile.ZipFile(path, "w") as wheel:
        wheel.writestr("vibranium/__init__.py", "")
        wheel.writestr("vibranium-1.2.3.dist-info/METADATA", "Name: vibranium\nVersion: 1.2.3\n")
        wheel.writestr("vibranium-1.2.3.dist-info/WHEEL", WHEEL)
        wheel.writestr("vibranium-1.2.3.dist-info/RECORD", "stale\n")
    return path


@pytest.fixture
def vc(tmp_path: Path) -> Path:
    binary = tmp_path / "vc"
    binary.write_bytes(b"\x7fELF not really")
    return binary


def check_record(wheel: zipfile.ZipFile) -> list[str]:
    record = wheel.read("vibranium-1.2.3.dist-info/RECORD").decode().splitlines()
    for line in record:
        name, digest, size = line.rsplit(",", 2)
        if name.endswith("RECORD"):
            assert (digest, size) == ("", "")
            continue
        data = wheel.read(name)
        raw = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
        assert (digest, size) == (f"sha256={raw}", str(len(data)))
    return [line.split(",")[0] for line in record]


def test_retags_the_pure_wheel_and_bundles_vc_where_the_sdk_looks(tmp_path: Path, vc: Path):
    out = tmp_path / "dist"
    made = script().platform_wheel(vc, "manylinux_2_17_x86_64", out, pure_wheel(tmp_path))
    assert made == out / "vibranium-1.2.3-py3-none-manylinux_2_17_x86_64.whl"
    with zipfile.ZipFile(made) as wheel:
        assert wheel.read("vibranium-1.2.3.dist-info/WHEEL").decode() == (
            "Wheel-Version: 1.0\nGenerator: hatchling 1.33.0\n"
            "Root-Is-Purelib: false\nTag: py3-none-manylinux_2_17_x86_64\n"
        )
        info = wheel.getinfo("vibranium/_bin/vc")
        assert stat.S_IMODE(info.external_attr >> 16) == 0o755
        assert wheel.read(info) == vc.read_bytes()
        assert sorted(check_record(wheel)) == sorted(wheel.namelist())
        wheel.extractall(tmp_path / "site")
    bundled = tmp_path / "site" / "vibranium" / "_bin"
    assert vc_binary({}, bundled, "linux") == str(bundled / "vc")


def test_names_the_binary_vc_exe_in_a_windows_wheel(tmp_path: Path, vc: Path):
    made = script().platform_wheel(vc, "win_amd64", tmp_path / "dist", pure_wheel(tmp_path))
    with zipfile.ZipFile(made) as wheel:
        assert "vibranium/_bin/vc.exe" in wheel.namelist()
        assert "vibranium/_bin/vc" not in wheel.namelist()


def test_refuses_bad_arguments(tmp_path: Path, vc: Path, capsys: pytest.CaptureFixture[str]):
    main = script().main
    pure = str(pure_wheel(tmp_path))
    assert main([str(vc), "any", str(tmp_path), "--from", pure]) == 2
    assert main([str(vc), "linux_x86_64", str(tmp_path), "--from", pure]) == 2
    assert main([str(tmp_path / "missing"), "win_amd64", str(tmp_path), "--from", pure]) == 2
    assert main([str(vc)]) == 2
    err = capsys.readouterr().err
    assert "error: any is not a platform tag of a vc target (D1082)" in err
    assert "is not a file" in err
    assert "usage: python scripts/platform_wheel.py" in err
    assert main([str(vc), "macosx_11_0_arm64", str(tmp_path / "out"), "--from", pure]) == 0
    printed = capsys.readouterr().out.strip()
    assert printed.endswith("vibranium-1.2.3-py3-none-macosx_11_0_arm64.whl")


def test_accepts_every_d1082_target_tag():
    tag = script().TAG
    for good in (
        "macosx_11_0_arm64",
        "macosx_10_12_x86_64",
        "manylinux_2_17_x86_64",
        "musllinux_1_2_aarch64",
        "win_amd64",
    ):
        assert tag.match(good), good
    for bad in ("any", "linux_x86_64", "win32", "manylinux_2_17_x86_64 ", "../x"):
        assert not tag.match(bad), bad
