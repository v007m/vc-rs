"""The `vc_gen` package `vc sdk generate --lang py` writes (D1078, D1119), used as tests use it.

`tests/fixtures/typed/vc_gen` was written by `vc sdk generate --lang py` from the project beside
it; with a real `vc` in `VIBRANIUM_BIN`, the last test writes it again and compares."""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path

import pytest
from mypy import api as mypy_api

from vibranium import CallAction, body, emit_yaml, fake, fn, test, test_file, v

TYPED = Path(__file__).resolve().parent / "fixtures" / "typed"


@pytest.fixture
def vc_gen() -> Iterator[None]:
    sys.path.insert(0, str(TYPED))
    try:
        yield
    finally:
        sys.path.remove(str(TYPED))
        for name in [n for n in sys.modules if n == "vc_gen" or n.startswith("vc_gen.")]:
            del sys.modules[name]


@pytest.mark.usefixtures("vc_gen")
def test_an_api_function_writes_the_call_its_api_id_names() -> None:
    from vc_gen import hooks, users  # noqa: PLC0415 - from the fixture project

    made = test_file("Users").tests(
        test("createsUser")
        .before(fn(hooks.hook("seedProducts")))
        .steps(
            users.create_user(email=fake.internet.email()).save(userId=body("$.id")),
            users.get_user(userId=v("userId")),
            users.list_users(),
        )
    )
    assert isinstance(users.list_users(), CallAction)
    assert emit_yaml(made.build().tree) == (
        "name: Users\n"
        "\n"
        "tests:\n"
        "  - id: createsUser\n"
        "    before:\n"
        "      - function: /hooks/seed.ts#seedProducts\n"
        "    steps:\n"
        "      - call: users#createUser\n"
        "        vars:\n"
        "          email: ${fake.internet.email}\n"
        "        save:\n"
        "          userId: ${response.body.id}\n"
        "      - call: users#getUser\n"
        "        vars:\n"
        "          userId: ${var.userId}\n"
        "      - call: users#listUsers\n"
    )


@pytest.mark.usefixtures("vc_gen")
def test_a_hook_name_the_hook_files_do_not_export_raises() -> None:
    from vc_gen import hooks  # noqa: PLC0415 - from the fixture project

    assert hooks.hook("checkTotal") == "/hooks/seed.ts#checkTotal"
    with pytest.raises(KeyError, match="no hook is named nope"):
        hooks.hook("nope")


def test_mypy_rejects_a_var_the_api_does_not_have(tmp_path: Path) -> None:
    shutil.copytree(TYPED / "vc_gen", tmp_path / "vc_gen")
    script = tmp_path / "uses_gen.py"
    script.write_text(
        "from vc_gen import users\n"
        "\n"
        "users.get_user(userId='1')\n"
        "users.get_user(userid='1')  # wrong case\n"
        "users.list_users('1')  # positional\n",
        encoding="utf-8",
    )
    out, _, status = mypy_api.run(
        ["--strict", "--no-incremental", "--cache-dir", os.devnull, str(script)]
    )
    assert status == 1, out
    assert 'Unexpected keyword argument "userid" for "get_user"' in out
    assert 'Too many positional arguments for "list_users"' in out
    assert "uses_gen.py:3:" not in out, "a var the api has is fine"


def test_the_generated_modules_pass_mypy_strict() -> None:
    out, _, status = mypy_api.run(
        ["--strict", "--no-incremental", "--cache-dir", os.devnull, str(TYPED / "vc_gen")]
    )
    assert status == 0, out


def _real_vc() -> str | None:
    found = os.environ.get("VIBRANIUM_BIN")
    if not found or not Path(found).is_file() or Path(found).suffix:
        return None
    return found if Path(found).name in {"vc", "vc.exe", "vibranium"} else None


def test_vc_writes_the_same_package_again(tmp_path: Path) -> None:
    vc = _real_vc()
    if vc is None:
        pytest.skip("needs a real vc in VIBRANIUM_BIN")
    copy = tmp_path / "typed"
    shutil.copytree(TYPED, copy, ignore=shutil.ignore_patterns("vc_gen", "__pycache__"))
    done = subprocess.run(
        [vc, "sdk", "generate", "--lang", "py"], cwd=copy, capture_output=True, check=False
    )
    assert done.returncode == 0, done.stderr.decode()
    for written in sorted((TYPED / "vc_gen").glob("*.py")):
        again = copy / "vc_gen" / written.name
        assert again.read_bytes() == written.read_bytes(), f"vc_gen/{written.name} is stale"
