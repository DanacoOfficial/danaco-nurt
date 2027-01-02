# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/gitops.py
# Responsibility:   Deterministic git history of a generated project.
# Dependencies:     git
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Deterministic git history of a generated project.

Every commit gets a fixed author, a fixed date and a fixed message, so the
object identifiers of a project built from the same seed are the same on
every machine and with every git version that writes the same object format.
"""

from __future__ import annotations

import os
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

from .tree import Tree

AUTHOR_NAME = "Bench Author"
AUTHOR_EMAIL = "author@example.org"
EPOCH = 1_772_442_000  # 2026-03-02T09:00:00Z
HOUR = 3600


def git_environment(extra: dict[str, str] | None = None) -> dict[str, str]:
    """Returns the environment of every git call of the generator."""
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(
        {
            "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_TERMINAL_PROMPT": "0",
            "GIT_AUTHOR_NAME": AUTHOR_NAME,
            "GIT_AUTHOR_EMAIL": AUTHOR_EMAIL,
            "GIT_COMMITTER_NAME": AUTHOR_NAME,
            "GIT_COMMITTER_EMAIL": AUTHOR_EMAIL,
            "LC_ALL": "C.UTF-8",
            "TZ": "UTC",
        }
    )
    if extra:
        env.update(extra)
    return env


def stamp(index: int) -> str:
    """Returns the commit date of the commit with the given ordinal."""
    return f"{EPOCH + index * HOUR * 7} +0000"


class GitError(RuntimeError):
    """A git command of the generator failed."""


def git(root: Path, *args: str, date_index: int | None = None, check: bool = True) -> str:
    """Runs git in ``root`` and returns its standard output."""
    extra: dict[str, str] = {}
    if date_index is not None:
        extra["GIT_AUTHOR_DATE"] = stamp(date_index)
        extra["GIT_COMMITTER_DATE"] = stamp(date_index)
    done = subprocess.run(
        ["git", *args], cwd=root, env=git_environment(extra), capture_output=True, text=True, check=False
    )
    if check and done.returncode != 0:
        raise GitError(f"git {' '.join(args)} failed: {done.stderr.strip()}")
    return done.stdout


@dataclass
class Commit:
    """One commit of a history: files written or removed, then a message."""

    message: str
    write: dict[str, bytes] = field(default_factory=dict)
    remove: list[str] = field(default_factory=list)
    modes: dict[str, int] = field(default_factory=dict)


def init_repository(root: Path) -> None:
    """Creates an empty repository without templates and sets the identity."""
    git(root, "init", "-q", "--template=", "-b", "main")
    git(root, "config", "user.name", AUTHOR_NAME)
    git(root, "config", "user.email", AUTHOR_EMAIL)
    git(root, "config", "commit.gpgsign", "false")
    git(root, "config", "core.autocrlf", "false")


def apply_commit(root: Path, commit: Commit, date_index: int) -> None:
    """Writes the files of a commit into the work tree and commits them."""
    for path, data in commit.write.items():
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        os.chmod(target, commit.modes.get(path, 0o644))
    for path in commit.remove:
        (root / path).unlink()
    git(root, "add", "-A", "--", ".")
    git(root, "commit", "-q", "--allow-empty", "-m", commit.message, date_index=date_index)


def build_history(root: Path, commits: list[Commit], start_index: int = 0) -> list[str]:
    """Replays commits in a repository and returns their identifiers."""
    identifiers: list[str] = []
    for offset, commit in enumerate(commits):
        apply_commit(root, commit, start_index + offset)
        identifiers.append(git(root, "rev-parse", "HEAD").strip())
    return identifiers


def commits_from_tree(
    tree: Tree,
    groups: list[tuple[str, list[str]]],
    older: list[tuple[str, str, str, str]] | None = None,
) -> list[Commit]:
    """Splits a final tree into commits.

    ``groups`` lists ``(message, path patterns)``; every file belongs to the
    first group that names it, and files named by no group go into the last
    commit. ``older`` lists ``(path, old, new, message)``: the file is first
    committed with ``new`` in place of ``old`` and corrected by an extra commit
    with ``message`` that follows the commit of its group, so that the history
    has a real change to find with ``log`` and ``blame``.
    """
    import fnmatch

    remaining = set(tree.files)
    assigned: list[tuple[str, list[str]]] = []
    for message, patterns in groups:
        chosen = sorted(
            path for path in remaining if any(fnmatch.fnmatchcase(path, pattern) for pattern in patterns)
        )
        remaining -= set(chosen)
        assigned.append((message, chosen))
    if remaining:
        message, chosen = assigned[-1]
        assigned[-1] = (message, sorted(set(chosen) | remaining))
    variants = {path: (old, new, message) for path, old, new, message in (older or [])}
    commits: list[Commit] = []
    corrections: list[Commit] = []
    for message, chosen in assigned:
        commit = Commit(message)
        for path in chosen:
            data = tree.files[path]
            old, new, fix_message = variants.get(path, ("", "", ""))
            text = data.decode("utf-8", errors="replace")
            if old and old in text:
                commit.write[path] = text.replace(old, new, 1).encode("utf-8")
                corrections.append(Commit(fix_message, {path: data}, modes={path: tree.modes.get(path, 0o644)}))
            else:
                commit.write[path] = data
            if path in tree.modes:
                commit.modes[path] = tree.modes[path]
        commits.append(commit)
    return commits + corrections

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
