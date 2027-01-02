# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/families/common.py
# Responsibility:   Builders of initial states and stages shared by the task families.
# Dependencies:     nurt_bench_complex.projects.shopkit
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Builders of initial states and stages shared by the task families."""

from __future__ import annotations

import tempfile
from functools import lru_cache
from pathlib import Path
from typing import Any, Callable

from ..gitops import Commit, apply_commit, git
from ..projects import shopkit
from ..statecache import cached
from ..tree import Tree

TreeEdit = Callable[[shopkit.ShopParams, Tree], None]
RootStep = Callable[[Path, shopkit.ShopParams, Tree], None]
FOLLOW_UP_INDEX = 300


def prepare_shop(seed: int, edit: TreeEdit | None = None, after: RootStep | None = None) -> Callable[[Path], None]:
    """Returns the builder of a shop project with a history.

    ``edit`` changes the final tree before it is written and committed;
    ``after`` runs on the finished repository, for example to leave local work.
    """

    def prepare(root: Path) -> None:
        params, base = shopkit.cached_build(seed)
        tree = base.copy()
        if edit is not None:
            edit(params, tree)
        shopkit.write_repository(root, params, tree)
        if after is not None:
            after(root, params, tree)

    return prepare


@lru_cache(maxsize=None)
def build_state(seed: int, builder: Callable[[Path, shopkit.ShopParams], dict[str, Any]]) -> dict[str, Any]:
    """Builds a shop project with a state builder once and returns what the builder reports.

    The builder runs in a temporary directory; the identifiers it reports are
    the same in every build because dates and authors are fixed.
    """
    def compute() -> dict[str, Any]:
        with tempfile.TemporaryDirectory(prefix="nurt-bench-state-") as folder:
            root = Path(folder) / "p"
            params, tree = shopkit.cached_build(seed)
            shopkit.write_repository(root, params, tree)
            return builder(root, params)

    return cached(f"state:{builder.__name__}:{seed}", compute)


def prepare_with(seed: int, builder: Callable[[Path, shopkit.ShopParams], dict[str, Any]]) -> Callable[[Path], None]:
    """Returns the builder of a shop project in the state a state builder leaves."""

    def prepare(root: Path) -> None:
        params, tree = shopkit.cached_build(seed)
        shopkit.write_repository(root, params, tree)
        builder(root, params)

    return prepare


def commit_files(root: Path, message: str, files: dict[str, bytes], removed: list[str] | None = None, index: int = FOLLOW_UP_INDEX) -> str:
    """Commits files into a repository with a fixed date and returns the commit identifier."""
    apply_commit(root, Commit(message, dict(files), list(removed or [])), index)
    return git(root, "rev-parse", "HEAD").strip()


def stage_tests(weight: int = 3, hidden: bool = False, restore: bool = True, label: str = "unit tests") -> dict[str, Any]:
    """Stage: the unit tests pass; the original test files are restored first when asked."""
    check: dict[str, Any] = {"label": label, "argv": ["python3", "-m", "unittest", "discover", "-s", "tests"]}
    if restore:
        check["restore"] = ["tests/**"]
    if hidden:
        check["hidden"] = True
    return {"id": "tests-pass", "weight": weight, "run": [check]}


def stage_committed(subject_regex: str, weight: int = 1, base: str | None = None) -> dict[str, Any]:
    """Stage: the last commit has a subject and the work tree is clean."""
    checks: list[dict[str, Any]] = [
        {"label": "subject", "argv": ["git", "log", "-1", "--format=%s"], "stdout_regex": [subject_regex]},
        {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
    ]
    if base:
        checks.append({"label": "after the initial head", "argv": ["git", "merge-base", "--is-ancestor", base, "HEAD"]})
        checks.append({"label": "new commit", "argv": ["git", "rev-list", "--count", f"{base}..HEAD"], "stdout_regex": [r"^[1-9]\d*$"]})
    return {"id": "committed", "weight": weight, "run": checks}


def python_check(label: str, script: str, expected: str, restore: list[str] | None = None) -> dict[str, Any]:
    """Returns a command check that runs a short Python program and compares its output."""
    check: dict[str, Any] = {"label": label, "argv": ["python3", "-c", script], "stdout_equals": expected}
    if restore:
        check["restore"] = restore
    return check

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
