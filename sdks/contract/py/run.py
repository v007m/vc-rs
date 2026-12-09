"""The contract suite's Python side (D339): runs one scenario's code tests through the SDK.

Usage: python sdks/contract/py/run.py <scenarioDir> <projectRoot> <outDir>

`scenarioDir/scenario.py` holds `files`, a list of (file builder, source path) pairs. Each pair is
added to a project at projectRoot, whose own YAML (config and apis) the run uses, and the run's
ctrf.json lands in outDir. The run is recorded, as an unrecorded run writes no report files (D670).
vc writes reports only inside the project (V5132), so an outDir outside it is filled from
.vibranium/contract/py. Exits 0 once the run returns, whatever its status; non-zero only when the
SDK raises. VIBRANIUM_BIN names the vc, as `ts/run.mjs` expects.
"""

from __future__ import annotations

import importlib.util
import shutil
import sys
from pathlib import Path

from vibranium import FileBuilder, project


def _scenario(folder: Path) -> list[tuple[FileBuilder, str]]:
    spec = importlib.util.spec_from_file_location("contract_scenario", folder / "scenario.py")
    if spec is None or spec.loader is None:
        raise ImportError(f"no scenario.py in {folder}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    files: list[tuple[FileBuilder, str]] = module.files
    return files


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print("usage: python run.py <scenarioDir> <projectRoot> <outDir>", file=sys.stderr)
        return 2
    files = _scenario(Path(argv[0]).resolve())
    root, out = Path(argv[1]).resolve(), Path(argv[2]).resolve()
    outside = not out.is_relative_to(root)
    folder = ".vibranium/contract/py" if outside else out.relative_to(root).as_posix()
    with project(root) as p:
        for builder, source in files:
            p.add(builder, source)
        result = p.run(reports=["ctrf"], out=folder).result()
    if outside:
        shutil.copytree(root / folder, out, dirs_exist_ok=True)
    print(f"{result.status}: {len(files)} files")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
