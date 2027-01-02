# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/refs.py
# Responsibility:   Text helpers for the reference solutions in bash and Danaco Nurt.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Text helpers for the reference solutions in bash and Danaco Nurt.

A reference solution is a list of tool calls, written once for bash and once for
Danaco Nurt. The helpers quote values for each notation and render the small
operations that most solutions share, so that both solutions state the same
intent with the idioms of their tool.
"""

from __future__ import annotations

import re

from .tree import Tree

TEST_ARGV = ["python3", "-m", "unittest", "discover", "-s", "tests"]


def sq(text: str) -> str:
    """Quotes a text for bash with single quotes."""
    return "'" + text.replace("'", "'\\''") + "'"


def nq(text: str) -> str:
    """Writes a text as a Danaco Nurt string literal."""
    escaped = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t")
    return f'"{escaped}"'


def nlist(items: list[str]) -> str:
    """Writes a list of texts as a Danaco Nurt list."""
    return "[" + ", ".join(nq(item) for item in items) + "]"


def sed_pattern(text: str) -> str:
    """Escapes a text for the pattern of ``sed s/.../.../`` (basic syntax)."""
    return re.sub(r"([\\/.*\[\]^$])", r"\\\1", text)


def sed_replacement(text: str) -> str:
    """Escapes a text for the replacement of ``sed s/.../.../``."""
    return re.sub(r"([\\/&])", r"\\\1", text)


def sed_replace(path: str, old: str, new: str) -> str:
    """Renders a bash command that replaces a text in one file."""
    return f"sed -i {sq('s/' + sed_pattern(old) + '/' + sed_replacement(new) + '/')} {sq(path)}"


def nurt_replace(path: str, old: str, new: str, expect: int = 1) -> str:
    """Renders a Danaco Nurt command that replaces a literal text in one file."""
    return f"replace {nq(old)} {nq(new)} in: [{nq(path)}] mode: literal expect: {expect}"


def line_of(tree: Tree, path: str, snippet: str) -> int:
    """Returns the 1-based number of the first line that contains a snippet."""
    for number, line in enumerate(tree.text(path).splitlines(), start=1):
        if snippet in line:
            return number
    raise ValueError(f"{path}: no line contains {snippet!r}")


def show_bash(path: str, first: int, last: int) -> str:
    """Renders a bash command that prints a range of lines."""
    return f"sed -n '{first},{last}p' {sq(path)}"


def show_nurt(path: str, first: int, last: int) -> str:
    """Renders a Danaco Nurt command that prints a range of lines."""
    return f"read {nq(path)} lines: {first}..{last}"


CHANGING_START = re.compile(
    r"^(write|replace|remove|erase|move|copy|create|rename|insert|edit|run|set|attributes|compress|decompress|stop"
    r"|code\.(rename|edit)|archive\.(create|extract)|git\.(commit|merge|rebase|switch|restore|push|pull|fetch|reset|clone|init|checkpoint|worktree))\b"
)
CHANGING_PIPE = re.compile(r"\|>\s*(write|replace|remove|erase|move|copy|rename|insert|stop|compress|archive\.create)\b")


def is_changing(statement: str) -> bool:
    """Returns whether a statement of a Danaco Nurt program changes the world.

    A program may hold one changing stage; several go into ``steps``.
    """
    text = statement.strip()
    if CHANGING_START.match(text) or CHANGING_PIPE.search(text):
        return True
    if text.startswith("git.branch"):
        return bool(re.search(r"\b(create|rename|switch): |action: (create|delete|rename)", text))
    if text.startswith("git.stash"):
        return bool(re.search(r"action: (push|pop|apply|drop|clear)", text))
    if text.startswith("git.stage"):
        return bool(re.search(r"action: (add|unstage)", text))
    if text.startswith("git.resolve"):
        return "action: resolve" in text
    if text.startswith("git.tag"):
        return "name:" in text
    return False


def with_steps(program: str) -> str:
    """Wraps a program that holds several changing statements in ``steps { ... }``.

    ``steps`` runs several changes in one call, all or nothing, with one undo, which is the
    way Danaco Nurt takes them; a program with several changing stages that is not wrapped is
    refused with ``E_ONE_EFFECT``.
    """
    lines = [line for line in program.split("\n") if line.strip()]
    if sum(is_changing(line) for line in lines) < 2:
        return program
    return "steps {\n" + "\n".join(f"  {line}" for line in lines) + "\n}"


def tests_bash() -> str:
    """Runs the unit tests and shows the end of the output."""
    return "python3 -m unittest discover -s tests 2>&1 | tail -n 40"


def tests_nurt() -> str:
    """Runs the unit tests as a program, because the test runner of Danaco Nurt has no unittest adapter."""
    return f"run {nlist(TEST_ARGV)} show: both"


def commit_bash(message: str, paths: list[str]) -> str:
    """Renders a bash command that stages paths and commits them."""
    listed = " ".join(sq(path) for path in paths)
    return f"git add -- {listed} && git commit -q -m {sq(message)}"


def commit_nurt(message: str, paths: list[str]) -> str:
    """Renders a Danaco Nurt command that commits paths."""
    return f'git.commit "." message: {nq(message)} paths: {nlist(paths)}'

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
