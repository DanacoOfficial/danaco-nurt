# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/tree.py
# Responsibility:   In-memory file tree of a generated project.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""In-memory file tree of a generated project.

A :class:`Tree` holds the files of a project as bytes with their modes. It is
the unit that the project builders produce, that the git helpers turn into a
history and that the oracle compares. Its digest is recorded in every task, so
that a change of a generator is detected as a change of the task.
"""

from __future__ import annotations

import fnmatch
import hashlib
import os
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Iterable

FILE_MODE = 0o644
EXECUTABLE_MODE = 0o755


@dataclass
class Tree:
    """Files of a project: relative path to bytes, with modes and links."""

    files: dict[str, bytes] = field(default_factory=dict)
    modes: dict[str, int] = field(default_factory=dict)
    links: dict[str, str] = field(default_factory=dict)

    def put(self, path: str, content: str | bytes, mode: int | None = None) -> None:
        """Adds or replaces a file; text is stored as UTF-8 with LF endings."""
        data = content.encode("utf-8") if isinstance(content, str) else content
        self.files[path] = data
        if mode is not None:
            self.modes[path] = mode
        elif path in self.modes and path not in self.files:
            del self.modes[path]

    def text(self, path: str) -> str:
        """Returns the content of a file decoded as UTF-8."""
        return self.files[path].decode("utf-8")

    def exists(self, path: str) -> bool:
        """Returns whether a file exists."""
        return path in self.files

    def edit(self, path: str, old: str, new: str, count: int = 1) -> None:
        """Replaces ``old`` with ``new`` in a file, which must contain ``old``.

        Raises ``ValueError`` when ``old`` is absent, so that a generator whose
        template changed fails loudly instead of producing a task that cannot
        be solved.
        """
        text = self.text(path)
        if text.count(old) < 1:
            raise ValueError(f"{path}: the text to replace is absent: {old!r}")
        self.files[path] = text.replace(old, new, count if count > 0 else -1).encode("utf-8")

    def remove(self, path: str) -> None:
        """Removes a file."""
        del self.files[path]
        self.modes.pop(path, None)

    def move(self, source: str, target: str) -> None:
        """Moves a file."""
        self.files[target] = self.files.pop(source)
        if source in self.modes:
            self.modes[target] = self.modes.pop(source)

    def link(self, path: str, target: str) -> None:
        """Adds a symbolic link."""
        self.links[path] = target

    def paths(self, pattern: str | None = None) -> list[str]:
        """Returns the sorted paths of the files, optionally matching a glob."""
        names = sorted(self.files)
        if pattern is None:
            return names
        return [name for name in names if fnmatch.fnmatchcase(name, pattern)]

    def copy(self) -> "Tree":
        """Returns an independent copy."""
        return Tree(dict(self.files), dict(self.modes), dict(self.links))

    def merge(self, other: "Tree", prefix: str = "") -> None:
        """Adds the files of another tree, optionally below a prefix."""
        for path, data in other.files.items():
            self.files[prefix + path] = data
        for path, mode in other.modes.items():
            self.modes[prefix + path] = mode
        for path, target in other.links.items():
            self.links[prefix + path] = target

    def transform(self, path: str, change: Callable[[str], str]) -> None:
        """Replaces the text of a file with the result of a function."""
        self.files[path] = change(self.text(path)).encode("utf-8")

    def digest(self) -> str:
        """Returns a SHA-256 over paths, modes, links and contents."""
        outer = hashlib.sha256()
        for path in sorted(self.files):
            mode = self.modes.get(path, FILE_MODE)
            outer.update(f"f {mode:04o} {path}\0".encode("utf-8"))
            outer.update(hashlib.sha256(self.files[path]).digest())
        for path in sorted(self.links):
            outer.update(f"l {path} {self.links[path]}\0".encode("utf-8"))
        return outer.hexdigest()

    def write_to(self, root: Path) -> None:
        """Writes the tree below a directory, which must exist."""
        for path in sorted(self.files):
            target = root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(self.files[path])
            os.chmod(target, self.modes.get(path, FILE_MODE))
        for path in sorted(self.links):
            target = root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            os.symlink(self.links[path], target)

    @classmethod
    def read_from(cls, root: Path, skip: Iterable[str] = (".git",)) -> "Tree":
        """Reads the regular files below a directory, skipping top-level names."""
        tree = cls()
        skipped = set(skip)
        for current, directories, names in os.walk(root):
            relative_dir = Path(current).relative_to(root)
            if relative_dir == Path("."):
                directories[:] = [name for name in directories if name not in skipped]
            directories.sort()
            for name in sorted(names):
                full = Path(current) / name
                relative = (relative_dir / name).as_posix() if relative_dir != Path(".") else name
                if full.is_symlink():
                    tree.links[relative] = os.readlink(full)
                else:
                    tree.files[relative] = full.read_bytes()
                    mode = full.stat().st_mode & 0o777
                    if mode != FILE_MODE:
                        tree.modes[relative] = mode
        return tree

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
