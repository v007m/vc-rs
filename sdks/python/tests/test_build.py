"""`python -m vibranium build`: code tests found, loaded, exported and written with line maps."""

from __future__ import annotations

import datetime
import json
import random
import sys
import time
import uuid
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Any

import pytest

from vibranium import BUILD_ROOT
from vibranium.__main__ import main
from vibranium._build import BuildResult, build
from vibranium._collect import find_modules
from vibranium._frozen import watch_frozen

Built = Callable[..., tuple[BuildResult, str]]

CRUD = """from vibranium import fn, status, test, test_file

crud = test_file("Users CRUD").tests(
    test("seedsFirst")
    .before(fn(lambda _: {"seeded": True}))  # SITE:inline
    .call("users#list"),
    test("listsUsers")  # SITE:lists
    .call("users#list")
    .expect(status(200)),  # SITE:status
)
"""

ORDERS = """from vibranium import api, api_file

orders = api_file("Orders").apis(api("list").get("/orders"))
"""


def line_in(text: str, marker: str) -> int:
    """The 1-based line of the one line of `text` holding `marker`."""
    found = [n for n, line in enumerate(text.split("\n"), 1) if marker in line]
    assert len(found) == 1, f"{marker} is on {len(found)} lines"
    return found[0]


def project_with(root: Path, files: dict[str, str]) -> Path:
    for path, text in files.items():
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_bytes(text.encode())
    return root


@pytest.fixture(autouse=True)
def forget_modules(tmp_path: Path) -> Iterator[None]:
    """Drops the modules a test loaded from its scratch project, so the next one loads its own."""
    yield
    prefix = str(tmp_path.resolve())
    for name, module in list(sys.modules.items()):
        if str(getattr(module, "__file__", "") or "").startswith(prefix):
            del sys.modules[name]


@pytest.fixture
def built(fake_env: Callable[..., dict[str, str]]) -> Built:
    def run(root: Path, **options: Any) -> tuple[BuildResult, str]:
        lines: list[str] = []
        env = fake_env("", FAKE_VC_EXPORT="echo")
        result = build(root=root, env=env, print=lines.append, **options)
        return result, "\n".join(lines)

    return run


def read(root: Path, path: str) -> str:
    return (root / path).read_bytes().decode()


class TestFind:
    def test_finds_pytest_style_and_vc_modules_skipping_dependencies_and_dot_folders(
        self, tmp_path: Path
    ):
        project_with(
            tmp_path,
            {
                "services/users/test_crud.py": "",
                "services/users/crud_test.py": "",
                "services/users/helper.py": "",
                "load/peak.vc.py": "",
                "node_modules/x/test_a.py": "",
                ".venv/lib/test_b.py": "",
                ".vibranium/build/py/test_c.py": "",
                "env/pyvenv.cfg": "",
                "env/test_d.py": "",
                "services/__pycache__/test_e.py": "",
            },
        )
        assert find_modules(tmp_path) == [
            "load/peak.vc.py",
            "services/users/crud_test.py",
            "services/users/test_crud.py",
        ]


class TestBuild:
    def test_writes_each_file_and_its_line_map_and_lists_tests_with_an_inline_function(
        self, tmp_path: Path, built: Built
    ):
        root = project_with(
            tmp_path,
            {"services/users/test_crud.py": CRUD, "services/orders/orders.vc.py": ORDERS},
        )
        result, out = built(root)
        assert result.exit == 0
        assert result.written == (
            ".vibranium/build/py/services/orders/orders.api.yaml",
            ".vibranium/build/py/services/orders/orders.api.yaml.map.json",
            ".vibranium/build/py/services/users/crud.test.yaml",
            ".vibranium/build/py/services/users/crud.test.yaml.map.json",
        )
        yaml = read(root, ".vibranium/build/py/services/users/crud.test.yaml")
        assert "seedsFirst" not in yaml
        assert "id: listsUsers" in yaml
        assert "\r" not in yaml
        line_map = json.loads(
            read(root, ".vibranium/build/py/services/users/crud.test.yaml.map.json")
        )
        assert (line_map["version"], line_map["source"]) == (1, "services/users/test_crud.py")
        lines = line_map["lines"]

        def at(yaml_line: int) -> int:
            return [src for line, src, _ in lines if line <= yaml_line][-1]

        assert at(line_in(yaml, "id: listsUsers")) == line_in(CRUD, "# SITE:lists")
        assert at(line_in(yaml, "status: 200")) == line_in(CRUD, "# SITE:status")
        assert [line for line, _, _ in lines] == sorted(line for line, _, _ in lines)
        [cut] = result.runner_only
        assert (cut.test, [cb.id for cb in cut.callbacks]) == ("users.crud#seedsFirst", ["cb1"])
        assert (
            "skipped users.crud#seedsFirst: it runs only in the test runner (inline function at "
            f"services/users/test_crud.py:{line_in(CRUD, '# SITE:inline')}:"
        ) in out
        assert "built 2 files into .vibranium/build/py/" in out

    def test_exits_1_under_portable_and_lists_the_whole_files_left_out(
        self, tmp_path: Path, built: Built
    ):
        root = project_with(
            tmp_path,
            {
                "services/orders/orders.vc.py": """from vibranium import api, api_file

orders = api_file("Orders").before_request(lambda ctx: None).apis(api("list").get("/orders"))
""",
            },
        )
        result, out = built(root, portable=True)
        assert (result.exit, result.written) == (1, ())
        assert "skipped .vibranium/build/py/services/orders/orders.api.yaml (the whole file)" in out
        assert "error: --portable: 1 left out, as only the test runner runs them" in out
        plain, _ = built(root)
        assert plain.exit == 0

    def test_clears_only_its_own_build_folder_before_writing(self, tmp_path: Path, built: Built):
        root = project_with(
            tmp_path,
            {
                "services/orders/orders.vc.py": ORDERS,
                ".vibranium/build/py/services/gone/gone.test.yaml": "name: Gone\n",
                ".vibranium/build/ts/services/kept/kept.test.yaml": "name: Kept\n",
                ".vibranium/runs/index.json": "{}",
            },
        )
        assert built(root)[0].exit == 0
        assert not (root / ".vibranium/build/py/services/gone").exists()
        assert read(root, ".vibranium/build/ts/services/kept/kept.test.yaml") == "name: Kept\n"
        assert read(root, ".vibranium/runs/index.json") == "{}"

    def test_refuses_to_clear_a_build_folder_that_leads_outside_the_project(
        self, tmp_path: Path, built: Built
    ):
        outside = tmp_path / "outside"
        (outside / "keep.txt").parent.mkdir(parents=True)
        (outside / "keep.txt").write_text("mine")
        root = project_with(tmp_path / "project", {"services/orders/orders.vc.py": ORDERS})
        (root / ".vibranium/build").mkdir(parents=True)
        (root / BUILD_ROOT).symlink_to(outside, target_is_directory=True)
        result, out = built(root)
        assert result.exit == 2
        assert "leads outside the project; remove it by hand" in out
        assert (outside / "keep.txt").read_text() == "mine"

    @pytest.mark.parametrize("link", [".vibranium", ".vibranium/build"])
    def test_refuses_to_write_through_a_folder_above_the_build_that_leads_outside(
        self, tmp_path: Path, built: Built, link: str
    ):
        outside = tmp_path / "outside"
        outside.mkdir()
        root = project_with(tmp_path / "project", {"services/orders/orders.vc.py": ORDERS})
        (root / link).parent.mkdir(parents=True, exist_ok=True)
        (root / link).symlink_to(outside, target_is_directory=True)
        result, out = built(root)
        assert (result.exit, result.written) == (2, ())
        assert f"{link} leads outside the project; remove it by hand" in out
        assert list(outside.iterdir()) == []

    def test_refuses_a_vibranium_folder_that_links_to_itself(self, tmp_path: Path, built: Built):
        root = project_with(tmp_path / "project", {"services/orders/orders.vc.py": ORDERS})
        (root / ".vibranium").symlink_to(root / ".vibranium", target_is_directory=True)
        result, out = built(root)
        assert (result.exit, result.written) == (2, ())
        assert ".vibranium leads outside the project; remove it by hand" in out

    def test_warns_about_random_and_time_based_values_the_load_freezes(
        self, tmp_path: Path, built: Built
    ):
        code = """import datetime
import random
import time
import uuid

from vibranium import test, test_file

stamp = time.time()  # SITE:time
pick = random.random()  # SITE:random
key = str(uuid.uuid4())  # SITE:uuid
day = datetime.datetime.now().isoformat()  # SITE:now
roll = random.randint(1, 6)  # SITE:randint
fixed = datetime.datetime(2020, 1, 1).isoformat()

frozen = test_file("Frozen").vars(
    stamp=stamp, pick=pick, key=key, day=day, roll=roll, fixed=fixed
).tests(test("usesThem").call("users#list"))
"""
        root = project_with(tmp_path, {"services/users/test_frozen.py": code})
        result, out = built(root)
        assert result.exit == 0
        assert [(v.call, v.site.line) for v in result.frozen] == [
            ("time.time()", line_in(code, "# SITE:time")),
            ("random.random()", line_in(code, "# SITE:random")),
            ("uuid4()", line_in(code, "# SITE:uuid")),
            ("datetime.now()", line_in(code, "# SITE:now")),
            ("random.randint()", line_in(code, "# SITE:randint")),
        ]
        assert f"warning: services/users/test_frozen.py:{line_in(code, '# SITE:time')}:" in out
        assert "calls time.time() while the tests load" in out
        assert "use fake.* for a value per run, or ${now} for the time" in out
        assert sys.getprofile() is None

    def test_exits_2_and_writes_nothing_when_a_code_test_does_not_compile(
        self, tmp_path: Path, built: Built
    ):
        code = """from vibranium import test, test_file

broken = test_file("Broken").tests(
    test("callsNothing").call("BROKEN"),  # SITE:broken
)
"""
        root = project_with(tmp_path, {"services/users/test_broken.py": code})
        result, out = built(root)
        assert (result.exit, result.written) == (2, ())
        assert f"--> services/users/test_broken.py:{line_in(code, '# SITE:broken')}:" in out
        assert "error: the code tests do not compile" in out
        assert not (root / ".vibranium/build/py").exists()

    def test_exits_2_when_a_module_fails_to_load_or_two_files_share_a_path(
        self, tmp_path: Path, built: Built
    ):
        throws = project_with(
            tmp_path / "a", {"services/a/test_a.py": "raise ValueError('no fixtures')\n"}
        )
        failed, out = built(throws)
        assert failed.exit == 2
        assert "error: could not load the code tests: Traceback" in out
        assert "ValueError: no fixtures" in out
        twice = project_with(
            tmp_path / "b",
            {
                "services/a/test_a.py": """from vibranium import test, test_file

one = test_file("One").tests(test("a").call("x#y"))
two = test_file("Two").tests(test("b").call("x#y"))
""",
            },
        )
        clash, out = built(twice)
        assert clash.exit == 2
        assert "two test files map to .vibranium/build/py/services/a/a.test.yaml" in out

    def test_takes_a_builder_from_a_helper_module_with_the_helper_as_its_source(
        self, tmp_path: Path, built: Built
    ):
        helper = """from vibranium import test, test_file


def users_file(name):
    return test_file(name).tests(test("listsUsers").call("users#list"))  # SITE:helper
"""
        root = project_with(
            tmp_path,
            {
                "services/users/vc_helpers_build.py": helper,
                "services/users/test_listing.py": """from vc_helpers_build import users_file

listing = users_file("Listing")
""",
            },
        )
        result, _ = built(root)
        assert result.exit == 0
        line_map = json.loads(
            read(root, ".vibranium/build/py/services/users/listing.test.yaml.map.json")
        )
        assert line_map == {"version": 1, "source": "services/users/test_listing.py", "lines": []}

    def test_loads_each_projects_own_module_when_two_share_a_dotted_name(
        self, tmp_path: Path, built: Built
    ):
        def users(name: str) -> str:
            return f"""from vibranium import test, test_file

users = test_file("{name}").tests(test("lists").call("users#list"))
"""

        first = project_with(tmp_path / "one", {"services/users/test_crud.py": users("One")})
        second = project_with(tmp_path / "two", {"services/users/test_crud.py": users("Two")})
        assert built(first)[0].exit == built(second)[0].exit == 0
        path = ".vibranium/build/py/services/users/crud.test.yaml"
        assert "name: One" in read(first, path)
        assert "name: Two" in read(second, path)

    def test_builds_nothing_and_starts_no_vc_when_no_module_holds_a_file(self, tmp_path: Path):
        root = project_with(tmp_path, {"services/a/test_a.py": "answer = 42\n"})
        lines: list[str] = []
        result = build(root=root, env={"PATH": ""}, print=lines.append)
        assert (result.exit, result.written) == (0, ())
        assert lines == [f"no code tests: no module under {root} matching test_*.py builds a file"]


class TestFrozen:
    def test_notes_each_watched_call_once_per_site_and_only_in_kept_files(self):
        here = str(Path(__file__).resolve())
        with watch_frozen(lambda file: file == here) as found:
            for _ in range(2):
                time.time()
            uuid.uuid4()
            random.Random(1).choice([1, 2])
            datetime.date.today()
            datetime.datetime(2020, 1, 1)
        assert [value.call for value in found] == [
            "time.time()",
            "uuid4()",
            "random.choice()",
            "date.today()",
        ]
        with watch_frozen(lambda _: False) as none:
            time.time()
        assert none == []


class TestMain:
    def test_takes_build_with_portable_and_root_and_nothing_else(
        self, tmp_path: Path, capsys: pytest.CaptureFixture[str]
    ):
        root = project_with(tmp_path, {"services/a/test_a.py": "answer = 42\n"})
        assert main(["build", "--root", str(root), "--portable"]) == 0
        assert main(["build", "--watch"]) == 2
        assert main([]) == 2
        assert main(["--help"]) == 0
        err = capsys.readouterr().err
        assert "unrecognized arguments: --watch" in err
        assert "usage: python -m vibranium" in err
