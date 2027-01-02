# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/scenario.py
# Responsibility:   Description of one complex task and its task document.
# Dependencies:     nurt_bench_complex.tree
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Description of one complex task and its task document.

A :class:`Scenario` is the source of a task: the builder of its initial state,
the stages of its evaluation, the permitted changes, the protected content, the
reference solutions in bash and in Danaco Nurt, and the defective solutions the
oracle must reject. ``to_task`` turns it into the JSON document that the runner
and the oracle read.
"""

from __future__ import annotations

import fnmatch
import subprocess
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable

from . import COMPLEX_FORMAT, SUITE
from .gitops import git_environment
from .refs import with_steps
from .tree import Tree

DEFAULT_STEPS = 60
DEFAULT_SECONDS = 1800
SETUP_COMMAND = 'python3 "$NURT_BENCH_COMPLEX/build.py" {id} "$PWD"'


@dataclass
class Negative:
    """A defective solution that the oracle must reject."""

    label: str
    bash: str
    defect: str
    expect: dict[str, Any] = field(default_factory=lambda: {"passed": False})


@dataclass
class Scenario:
    """One complex task."""

    id: str
    domain: int
    family: str
    nl: str
    prepare: Callable[[Path], None]
    stages: list[dict[str, Any]]
    bash: list[str]
    nurt: list[str]
    allowed: list[str] = field(default_factory=list)
    protected: list[dict[str, Any]] = field(default_factory=list)
    negatives: list[Negative] = field(default_factory=list)
    probes: list[dict[str, Any]] = field(default_factory=list)
    hidden: dict[str, str] = field(default_factory=dict)
    tags: list[str] = field(default_factory=list)
    trap: str | None = None
    teardown: str | None = None
    volatile: list[str] = field(default_factory=list)
    steps: int = DEFAULT_STEPS
    seconds: int = DEFAULT_SECONDS

    def __post_init__(self) -> None:
        """Wraps the Danaco Nurt calls that hold several changes in ``steps``."""
        self.nurt = [with_steps(call) for call in self.nurt]

    def state_digest(self) -> dict[str, str]:
        """Builds the initial state in a temporary directory and digests it.

        The digest covers the files of the work tree, except the paths named
        in ``volatile`` (process identifiers, packs written by git), and, when
        the state has a repository, the refs, so a change of a generator shows
        as a change of the task document.
        """
        with tempfile.TemporaryDirectory(prefix="nurt-bench-digest-") as folder:
            root = Path(folder) / "task"
            root.mkdir()
            self.prepare(root)
            if self.teardown:
                # A task that starts processes must not leave them behind.
                subprocess.run(["bash", "--noprofile", "--norc", "-c", self.teardown], cwd=root, check=False, timeout=60)
            tree = Tree.read_from(root, skip=(".git",))
            for path in tree.paths():
                if any(fnmatch.fnmatchcase(path, pattern) for pattern in self.volatile):
                    tree.remove(path)
            result = {"tree_sha256": tree.digest()}
            if (root / ".git").is_dir():
                refs = subprocess.run(
                    ["git", "for-each-ref", "--format=%(objectname) %(refname)"],
                    cwd=root, env=git_environment(), capture_output=True, text=True, check=False,
                ).stdout
                head = subprocess.run(
                    ["git", "rev-parse", "HEAD"], cwd=root, env=git_environment(),
                    capture_output=True, text=True, check=False,
                ).stdout.strip()
                result["git_head"] = head
                result["git_refs"] = str(len(refs.splitlines()))
            return result

    def to_task(self, digest: dict[str, str] | None = None) -> dict[str, Any]:
        """Returns the task document."""
        document: dict[str, Any] = {
            "format": COMPLEX_FORMAT,
            "suite": SUITE,
            "id": self.id,
            "domain": self.domain,
            "family": self.family,
            "platform": "linux",
            "split": "public",
            "nl": self.nl,
            "fs_before": {"format": "nurt-fs-snapshot/1", "entries": []},
            "setup": {
                "description": "The project, its git history and its processes are built from a fixed seed by bench/complex/build.py.",
                "bash": SETUP_COMMAND.format(id=self.id),
            },
            "limits": {"steps": self.steps, "seconds": self.seconds},
            "stages": self.stages,
            "allowed_changes": self.allowed,
            "protected": self.protected,
            "reference": {"bash": self.bash, "nurt": self.nurt},
            "negatives": [
                {"label": n.label, "bash": n.bash, "defect": n.defect, "expect": n.expect} for n in self.negatives
            ],
            "tags": self.tags,
            "license": "CC-BY-4.0",
        }
        if self.probes:
            document["probes"] = self.probes
        if self.hidden:
            document["hidden_files"] = self.hidden
        if self.trap:
            document["trap"] = self.trap
        if self.teardown:
            document["teardown"] = {"bash": self.teardown}
        if digest:
            document["state"] = digest
        return document

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
