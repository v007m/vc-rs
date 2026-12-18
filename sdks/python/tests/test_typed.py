"""The `vc_gen` package `vc sdk generate --lang py` writes (D1078, D1119), used as tests use it.

`tests/fixtures/typed/vc_gen` was written by `vc sdk generate --lang py` from the project beside
it; with a real `vc` in `VIBRANIUM_BIN`, the last test writes it again and compares. The package
must pass `ruff check` (with the builtin and naming rules) and `mypy --strict` (D1134)."""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path

import pytest
from mypy import api as mypy_api
from ruff.__main__ import find_ruff_bin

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
            users.get_user(user_id=v("userId")),
            users.list_users(limit=10),
            users.list_(from_="abc"),
        )
    )
    assert isinstance(users.list_users(limit=10), CallAction)
    assert emit_yaml(made.build().tree) == (
        "name: Users\n"
        "\n"
        "tests:\n"
        "  - id: createsUser\n"
        "    before:\n"
        "      - script: /hooks/seed.ts#seedProducts\n"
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
        "        vars:\n"
        "          limit: 10\n"
        "      - call: users#list\n"
        "        vars:\n"
        "          from: abc\n"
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
        "from vc_gen import hooks, users\n"
        "\n"
        "users.get_user(user_id='1')\n"
        "users.get_user(userId='1')  # the var's own name\n"
        "users.list_users(limit='1')\n"
        "users.list_users('1')  # positional\n"
        "users.create_user(name='Ann')  # no email\n"
        "hooks.hook('seedProducts')\n"
        "hooks.hook('nope')\n",
        encoding="utf-8",
    )
    out, _, status = mypy_api.run(
        ["--strict", "--no-incremental", "--cache-dir", os.devnull, str(script)]
    )
    assert status == 1, out
    assert 'Unexpected keyword argument "userId" for "get_user"' in out
    assert 'Too many positional arguments for "list_users"' in out
    assert 'Missing named argument "email" for "create_user"' in out
    assert "uses_gen.py:9: error: Argument 1 has incompatible type" in out, "a hook name it lacks"
    for fine in (3, 5, 8):
        assert f"uses_gen.py:{fine}:" not in out, f"line {fine} is fine"


def test_mypy_rejects_a_summary_key_or_matrix_value_the_schema_lacks(tmp_path: Path) -> None:
    script = tmp_path / "summarised.py"
    script.write_text(
        "from vibranium import is_, test\n"
        "\n"
        "test('a').summary(scores={'x': {'ci': 97}})\n"
        "test('a').summary(overall={'gap': is_.lte(0.1)})\n"
        "test('a').summary(p75=is_.lt('1s'))\n"
        "test('a').matrix(model=[{'name': 'o3'}])\n"
        "test('a').summary(scores={'x': {'passRate': is_.gte('90%'), 'ci': 95}}, p95=is_.lt('2s'))\n"
        "test('a').summary(baseline={'test': 'a.b#c'}, firstTokenP95=is_.lt('800ms'))\n",
        encoding="utf-8",
    )
    out, _, status = mypy_api.run(
        ["--strict", "--no-incremental", "--cache-dir", os.devnull, str(script)]
    )
    assert status == 1, out
    assert 'TypedDict item "ci" has type "Literal[80, 90, 95, 99]"' in out
    assert 'Extra key "gap" for TypedDict "OverallEntry"' in out
    assert 'Unexpected keyword argument "p75" for "summary"' in out
    assert "summarised.py:6: error: List item 0 has incompatible type" in out
    for fine in (7, 8):
        assert f"summarised.py:{fine}:" not in out, f"line {fine} is fine"


def test_mypy_rejects_a_tool_entry_helper_given_the_wrong_kind(tmp_path: Path) -> None:
    script = tmp_path / "looped.py"
    script.write_text(
        "from vibranium import call, tool, tool_call, tool_error, tool_result\n"
        "\n"
        "call('a').loop().tools(x=tool_call(3))\n"
        "call('a').loop().tools(x=tool_error(['no']))\n"
        "call('a').loop().tools(x=tool_call('o#c', {'id': tool('args.id')}), y=tool_result('ok'))\n",
        encoding="utf-8",
    )
    out, _, status = mypy_api.run(
        ["--strict", "--no-incremental", "--cache-dir", os.devnull, str(script)]
    )
    assert status == 1, out
    assert 'Argument 1 to "tool_call" has incompatible type "int"' in out
    assert 'Argument 1 to "tool_error" has incompatible type "list[str]"' in out
    assert "looped.py:5:" not in out, "line 5 is fine"


def test_the_generated_modules_pass_mypy_strict() -> None:
    out, _, status = mypy_api.run(
        ["--strict", "--no-incremental", "--cache-dir", os.devnull, str(TYPED / "vc_gen")]
    )
    assert status == 0, out


def test_the_generated_modules_pass_ruff() -> None:
    ruff = find_ruff_bin()
    rules = "E,W,F,I,B,UP,N,A,ANN,RUF,SIM,PL"
    for check in (["check", "--select", rules], ["format", "--check"]):
        done = subprocess.run(
            [ruff, *check, "--isolated", "--line-length", "100", str(TYPED / "vc_gen")],
            capture_output=True,
            check=False,
            text=True,
        )
        assert done.returncode == 0, done.stdout + done.stderr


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
