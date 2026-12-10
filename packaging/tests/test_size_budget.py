# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_size_budget.py
# Responsibility:   Tests of tools/release/size_budget.py: the size of the archives and of their files, the dependency trees and the register of the dependencies.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/size_budget.py."""

import importlib.util
import io
import json
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "release" / "size_budget.py"
BUDGET = SCRIPT.with_name("size-budget.json")
TARGET = "x86_64-unknown-linux-gnu"
KIB = 1024


def load_module():
    """Return the module of the tool."""
    spec = importlib.util.spec_from_file_location("size_budget", SCRIPT)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def write_archive(path, members):
    """Write a tar.gz with files of the given sizes in bytes."""
    with tarfile.open(path, "w:gz") as handle:
        for name, size in members.items():
            info = tarfile.TarInfo(name)
            info.size = size
            handle.addfile(info, io.BytesIO(b"\0" * size))


class ArchivesTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)
        self.budget = self.dir / "budget.json"
        entry = {"kind": "nurt-lib", "targets": [TARGET], "baseline_mib": 0.01, "budget_mib": 0.02,
                 "members": {"libnurt.so.1": {"baseline_mib": 0.01, "budget_mib": 0.02}}}
        self.budget.write_text(json.dumps({"archives": [entry]}), encoding="utf-8")
        self.output = self.dir / "output"
        self.output.mkdir()

    def run_tool(self, *extra):
        arguments = ["python3", "-I", str(SCRIPT), "--budget", str(self.budget), "archives", str(self.output), "--version", "1.0.0", *extra]
        return subprocess.run(arguments, capture_output=True, text=True, check=False)

    def test_archive_inside_the_budget_passes_and_is_tabulated(self):
        write_archive(self.output / f"nurt-lib-1.0.0-{TARGET}.tar.gz", {"nurt/libnurt.so.1": 5 * KIB})
        done = self.run_tool()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn(f"nurt-lib-1.0.0-{TARGET}.tar.gz:libnurt.so.1", done.stdout)
        self.assertIn("| File | Size, MiB |", done.stdout)

    def test_file_over_the_budget_fails(self):
        write_archive(self.output / f"nurt-lib-1.0.0-{TARGET}.tar.gz", {"nurt/libnurt.so.1": 40 * KIB})
        done = self.run_tool()
        self.assertEqual(done.returncode, 1)
        self.assertIn("libnurt.so.1", done.stderr)

    def test_missing_archive_fails_only_when_all_are_required(self):
        self.assertEqual(self.run_tool().returncode, 0)
        done = self.run_tool("--require-all")
        self.assertEqual(done.returncode, 1)
        self.assertIn("the archive is missing", done.stderr)

    def test_unreadable_budget_is_a_usage_error(self):
        self.budget.write_text("not json", encoding="utf-8")
        self.assertEqual(self.run_tool().returncode, 2)


class DependenciesTest(unittest.TestCase):
    def setUp(self):
        self.module = load_module()
        self.budget = {"trees": {"nurt-ffi": {"baseline": 10, "budget": 12}}, "baseline_dependencies": ["serde"], "added_dependencies": {}}
        self.module.tree_size = lambda package: 11
        self.module.direct_dependencies = lambda: ["serde"]

    def test_tree_and_register_inside_the_budget(self):
        rows, failures = self.module.check_dependencies(self.budget)
        self.assertEqual(rows, [("nurt-ffi", 11, 10, 12)])
        self.assertEqual(failures, [])

    def test_tree_over_the_budget_fails(self):
        self.module.tree_size = lambda package: 13
        self.assertEqual(len(self.module.check_dependencies(self.budget)[1]), 1)

    def test_new_dependency_needs_an_entry_with_a_reason(self):
        self.module.direct_dependencies = lambda: ["serde", "wasmtime"]
        self.assertIn("wasmtime", self.module.check_dependencies(self.budget)[1][0])
        self.budget["added_dependencies"] = {"wasmtime": ""}
        self.assertIn("no reason", self.module.check_dependencies(self.budget)[1][0])
        self.budget["added_dependencies"] = {"wasmtime": "runs the extensions in a sandbox"}
        self.assertEqual(self.module.check_dependencies(self.budget)[1], [])


class RepositoryBudgetTest(unittest.TestCase):
    def test_budget_of_the_repository_names_every_target(self):
        budget = json.loads(BUDGET.read_text(encoding="utf-8"))
        covered = {(entry["kind"], target) for entry in budget["archives"] for target in entry["targets"]}
        for kind in ("nurt", "nurt-lib"):
            for target in ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-musl",
                           "aarch64-unknown-linux-musl", "x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"):
                self.assertIn((kind, target), covered)
        for limits in budget["trees"].values():
            self.assertGreaterEqual(limits["budget"], limits["baseline"])


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
