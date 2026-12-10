# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/sessions/fixture.py
# Responsibility:   Builds the project that the scenarios of the benchmark of long sessions work on: a Python project with four packages, tests, a configuration, build outputs and a git history with a second branch.
# Dependencies:     git
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Build the project of the scenarios of the benchmark of long sessions.

The project is a Python project of 24 modules in four packages (core, storage, net and util), one
test file per package, a configuration file, 40 build outputs, 20 logs and a git history of
two commits on `main` and a branch `feature` with three changed files and a new one. The
module 7 has a defect that its test finds, so the first run of the tests fails.

Usage:

  fixture.py DIRECTORY

The directory must not exist or must be empty.
"""

import json
import subprocess
import sys
from pathlib import Path

PACKAGES = ("core", "storage", "net", "util")
MODULES_PER_PACKAGE = 6
DEFECT_MODULE = 7
IDENTITY = ("-c", "user.name=Bench", "-c", "user.email=bench@example.com", "-c", "commit.gpgsign=false")


def module_text(package, number):
    """Return the text of the module `number` of a package."""
    product = f"value * {number}" if number == DEFECT_MODULE else f"value * {number} + 1"
    constants = "\n".join(f"LIMIT_{index} = {index * number}" for index in range(1, 25))
    return (
        f'"""Module {number} of the package {package}."""\n\n{constants}\n\n\n'
        f"# TODO: tune the module {number}\n"
        f"def compute_{number:02d}(value):\n    return {product}\n\n\n"
        f"def helper_{number:02d}(items):\n    return [compute_{number:02d}(item) for item in items]\n"
    )


def test_text(package, numbers):
    """Return the text of the test file of a package."""
    lines = ["import sys\nimport unittest\nfrom pathlib import Path\n", "sys.path.insert(0, str(Path(__file__).resolve().parents[1] / \"src\"))\n"]
    lines.extend(f"from {package}.mod_{number:02d} import compute_{number:02d}, helper_{number:02d}" for number in numbers)
    lines.append(f"\n\nclass {package.capitalize()}Test(unittest.TestCase):")
    for number in numbers:
        lines.append(f"    def test_{number:02d}(self):")
        lines.append(f"        self.assertEqual(compute_{number:02d}(2), {2 * number + 1})")
        lines.append(f"        self.assertEqual(helper_{number:02d}([1]), [{number + 1}])")
    lines.append("\n\nif __name__ == \"__main__\":\n    unittest.main()")
    return "\n".join(lines) + "\n"


def write_sources(root):
    """Write the packages and the tests."""
    number = 0
    for package in PACKAGES:
        directory = root / "src" / package
        directory.mkdir(parents=True)
        (directory / "__init__.py").write_text("", encoding="utf-8")
        numbers = []
        for _ in range(MODULES_PER_PACKAGE):
            number += 1
            numbers.append(number)
            (directory / f"mod_{number:02d}.py").write_text(module_text(package, number), encoding="utf-8")
        (root / "tests").mkdir(exist_ok=True)
        (root / "tests" / f"test_{package}.py").write_text(test_text(package, numbers), encoding="utf-8")


def write_extras(root):
    """Write the configuration, the readme, the build outputs and the logs."""
    (root / "config").mkdir()
    configuration = {"name": "demo", "retries": 3, "timeout": 30, "features": {"cache": True, "trace": False}}
    (root / "config" / "app.json").write_text(json.dumps(configuration, indent=2) + "\n", encoding="utf-8")
    (root / "README.md").write_text("# Demo project\n\nFour packages with six modules each.\n", encoding="utf-8")
    (root / "build").mkdir()
    (root / "logs").mkdir()
    for index in range(40):
        (root / "build" / f"out_{index:02d}.o").write_bytes(b"\0" * (2048 + index))
    for index in range(20):
        (root / "logs" / f"run_{index:02d}.log").write_text(f"run {index}\n" * 50, encoding="utf-8")


def git(root, *arguments):
    """Run git in the project."""
    subprocess.run(["git", *IDENTITY, *arguments], cwd=root, check=True, capture_output=True)


def write_history(root):
    """Create the repository: two commits on main and a branch feature with changes."""
    git(root, "init", "-q", "-b", "main")
    git(root, "config", "user.name", "Bench")
    git(root, "config", "user.email", "bench@example.com")
    (root / ".gitignore").write_text("build/\nlogs/\n__pycache__/\n", encoding="utf-8")
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "initial project")
    (root / "README.md").write_text("# Demo project\n\nFour packages with six modules each.\n\nRun the tests with unittest.\n", encoding="utf-8")
    git(root, "commit", "-q", "-am", "describe the tests")
    git(root, "checkout", "-q", "-b", "feature")
    for name in ("core/mod_02.py", "net/mod_14.py", "util/mod_20.py"):
        path = root / "src" / name
        path.write_text(path.read_text(encoding="utf-8") + "\n# feature note\n", encoding="utf-8")
    (root / "src" / "core" / "extra.py").write_text('"""Extra module."""\n', encoding="utf-8")
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "feature work")
    git(root, "checkout", "-q", "main")


def build(root):
    """Build the whole project in the directory `root`."""
    root = Path(root)
    root.mkdir(parents=True, exist_ok=True)
    if any(root.iterdir()):
        raise ValueError(f"the directory is not empty: {root}")
    write_sources(root)
    write_extras(root)
    write_history(root)


def main(argv):
    """Build the project in the directory of the argument and return the exit code of the script."""
    if len(argv) != 2:
        print(__doc__.split("Usage:")[1].strip(), file=sys.stderr)
        return 2
    build(argv[1])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
