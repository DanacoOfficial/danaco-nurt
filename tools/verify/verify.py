#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/verify/verify.py
# Responsibility:   Entry point of the project verification in a repository: passes the call to the danaco_git_test package (command danaco-git-test).
# Dependencies:     python3 (standard library), danaco_git_test package (this repository or the command danaco-git-test on PATH)
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Verification of a Danaco project in a repository: the script passes the call to the package danaco_git_test (command danaco-git-test) and holds no checks of its own.

The package is searched in this order: the directory `services/git-test/src` of this repository (the repository that develops the package), then the command
`danaco-git-test` on PATH (on the Danaco server it points to the production release of the MCP server). Without the package the script ends with exit code 2 and an instruction.
Without `--root` and `--path` the root is the repository that holds the script. Options and exit codes: `python3 -I tools/verify/verify.py --help`.
The variable `NURT_CHECK_SCOPE` (`changed` or `full`), set from the options `--level` and `--scope`, gives the scope to the script `tests/run-all.sh`, which the program runs in its area `shell-tests`.
The area `race` builds the whole workspace a second time under ThreadSanitizer and runs Miri, and the file `.github/git-test.json` cannot give an area a scope of its own, so outside the scope `release` the script turns the two checks off with the variables `DANACO_CODE_MCP_GIT_TEST_AREA_RACE_THREAD_SANITIZER` and `DANACO_CODE_MCP_GIT_TEST_AREA_RACE_MIRI` (the override of a key of an area that the program offers), unless the call names the area `race` or the caller has set them."""
from __future__ import annotations

import os
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.realpath(__file__))
REPOSITORY = os.path.dirname(os.path.dirname(HERE))
PACKAGE = "danaco_git_test"
COMMAND = "danaco-git-test"
REPOSITORY_PACKAGE = os.path.join(REPOSITORY, "services", "git-test", "src")
ROOT_OPTIONS = ("--root", "--path")
# Time budgets in seconds of the levels of the check (the table of tools/release/README.md): the hook of a commit,
# the check of a change, the full check and the check of the release.
BUDGETS = {"PRE_COMMIT": 30, "PRE_PUSH": 300, "FULL": 900, "RELEASE": 1800}
# The variables that override the keys `thread_sanitizer` and `miri` of the area `race`.
RACE_PREFIX = "DANACO_CODE_MCP_GIT_TEST_AREA_RACE_"
RACE_KEYS = ("THREAD_SANITIZER", "MIRI")


def holds_package(directory: str) -> bool:
    """Return true when the directory holds the package danaco_git_test with its command."""
    return os.path.isfile(os.path.join(directory, PACKAGE, "cli.py"))


def with_root(argv: list[str]) -> list[str]:
    """Add `--root` with the root of the repository of the script when the call names no directory."""
    if any(item in ROOT_OPTIONS or item.startswith(tuple(option + "=" for option in ROOT_OPTIONS)) for item in argv):
        return argv
    return ["--root", REPOSITORY, *argv]


def set_budgets() -> None:
    """Set the time budget of every level in the variables of danaco-git-test unless the caller has set them."""
    for level, seconds in BUDGETS.items():
        os.environ.setdefault(f"DANACO_CODE_MCP_GIT_TEST_BUDGET_{level}_SECONDS", str(seconds))


def scope_value(argv: list[str]) -> str:
    """Return the value of the last option `--level` or `--scope` of the call; without them the scope is `full`."""
    value = "full"
    for index, item in enumerate(argv):
        if item in ("--level", "--scope") and index + 1 < len(argv):
            value = argv[index + 1]
        elif item.startswith(("--level=", "--scope=")):
            value = item.split("=", 1)[1]
    return value


def check_scope(argv: list[str]) -> str:
    """Return the scope of the script `tests/run-all.sh` (`changed` or `full`) from the options `--level` and `--scope` of the call; without them the scope is `full`."""
    return "changed" if scope_value(argv) in ("changed", "pre-push") else "full"


def names_race(argv: list[str]) -> bool:
    """Return true when the call names the area `race` in the options `--areas` or `--only`."""
    for index, item in enumerate(argv):
        value = argv[index + 1] if item in ("--areas", "--only") and index + 1 < len(argv) else ""
        value = item.split("=", 1)[1] if item.startswith(("--areas=", "--only=")) else value
        if "race" in value.split(","):
            return True
    return False


def limit_race(argv: list[str]) -> None:
    """Turn off the sanitizer and Miri of the area `race` outside the scope `release`, unless the call names the area or the caller has set the keys."""
    if scope_value(argv) in ("release", "pre-release") or names_race(argv):
        return
    for key in RACE_KEYS:
        os.environ.setdefault(f"{RACE_PREFIX}{key}", "false")


def run_package(directory: str, argv: list[str]) -> int:
    """Run the command of the package from `directory` in this process and return its exit code."""
    sys.path.insert(0, directory)
    from danaco_git_test.cli import main as verify

    return verify(argv)


def main(argv: list[str] | None = None) -> int:
    """Pass the arguments to the package and return its exit code; without the package the exit code is 2."""
    arguments = with_root(list(sys.argv[1:] if argv is None else argv))
    os.environ.setdefault("NURT_CHECK_SCOPE", check_scope(arguments))
    limit_race(arguments)
    set_budgets()
    if holds_package(REPOSITORY_PACKAGE):
        return run_package(REPOSITORY_PACKAGE, arguments)
    command = shutil.which(COMMAND)
    if command is not None:
        return subprocess.run([command, *arguments], check=False).returncode
    print(f"verify: brak pakietu {PACKAGE}: nie ma go w {REPOSITORY_PACKAGE} ani polecenia {COMMAND} na PATH; "
          f"dodaj do PATH katalog /danaco-nexus/danaco-programs/bin z poleceniem {COMMAND}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
