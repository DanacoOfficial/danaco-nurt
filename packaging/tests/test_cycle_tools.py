# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_cycle_tools.py
# Responsibility:   Tests of the tools of the development cycle: the scope of a change and the build directory.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.9, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/cycle_scope.py and cycle_disk.py."""

import importlib.util
import os
import tempfile
import unittest
from pathlib import Path
from pathlib import Path

import packaging_support as support

TOOLS = support.PACKAGING.parent / "tools" / "release"


def load(name):
    specification = importlib.util.spec_from_file_location(name, TOOLS / f"{name}.py")
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


scope = load("cycle_scope")
disk = load("cycle_disk")


class ScopeTest(unittest.TestCase):
    directories = {"crates/core": "core", "crates/syntax": "syntax", "crates/cli": "cli", "crates/cli/vendored": "vendored"}
    dependents = {"core": {"syntax", "cli"}, "syntax": {"cli"}, "cli": set(), "vendored": set()}

    def classify(self, *files):
        return scope.classify(list(files), self.directories, self.dependents)

    def test_a_file_belongs_to_the_crate_with_the_longest_directory(self):
        self.assertEqual(scope.owning_crate("crates/cli/vendored/src/lib.rs", self.directories), "vendored")
        self.assertEqual(scope.owning_crate("crates/cli/src/main.rs", self.directories), "cli")
        self.assertIsNone(scope.owning_crate("docs/readme.md", self.directories))

    def test_the_scope_holds_the_crates_that_depend_on_a_touched_crate(self):
        crates, everything = self.classify("crates/syntax/src/lib.rs")
        self.assertEqual(crates, {"syntax", "cli"})
        self.assertFalse(everything)

    def test_a_leaf_crate_has_no_dependents(self):
        crates, _ = self.classify("crates/cli/src/main.rs")
        self.assertEqual(crates, {"cli"})

    def test_the_workspace_files_touch_every_crate(self):
        for name in ("Cargo.lock", "Cargo.toml", "rust-toolchain.toml", ".cargo/config.toml"):
            with self.subTest(name=name):
                self.assertTrue(self.classify(name)[1])

    def test_a_documentation_change_touches_no_crate_and_needs_no_rust_step(self):
        crates, everything = self.classify("docs/guide.md")
        self.assertEqual((crates, everything), (set(), False))
        steps = scope.needed_steps(["docs/guide.md"], crates, everything)
        for name in ("clippy", "build", "test", "fmt"):
            self.assertNotIn(name, steps)
        self.assertIn("hygiene-style", steps)

    def test_a_change_of_a_crate_needs_the_rust_steps_but_not_the_dependency_audit(self):
        crates, everything = self.classify("crates/core/src/lib.rs")
        steps = scope.needed_steps(["crates/core/src/lib.rs"], crates, everything)
        for name in ("fmt", "clippy", "build", "test", "doctest", "doc"):
            self.assertIn(name, steps)
        self.assertNotIn("deny", steps)

    def test_a_change_of_the_lock_file_needs_the_dependency_audit_and_every_binding(self):
        crates, everything = self.classify("Cargo.lock")
        steps = scope.needed_steps(["Cargo.lock"], crates, everything)
        for name in ("deny", "advisories", "bindings-go", "bindings-java"):
            self.assertIn(name, steps)

    def test_a_script_of_the_release_tools_needs_the_shell_check_and_the_release_tests(self):
        steps = scope.needed_steps(["tools/release/full-check.sh"], set(), False)
        for name in ("shell-scripts", "release-tests", "generated-files"):
            self.assertIn(name, steps)


class DiskTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)

    def test_the_configuration_of_the_project_names_the_build_directory(self):
        root = Path(self.temp.name) / "repository" / "checkout"
        (root).mkdir(parents=True)
        (root.parent / ".cargo").mkdir()
        (root.parent / ".cargo" / "config.toml").write_text('[build]\ntarget-dir = "/shared/build"\n', encoding="utf-8")
        self.assertEqual(disk.configured_target_directory(root), Path("/shared/build"))
        (root / ".cargo").mkdir()
        (root / ".cargo" / "config.toml").write_text('[build]\ntarget-dir = "own"\n', encoding="utf-8")
        self.assertEqual(disk.configured_target_directory(root), root.resolve() / "own")

    def test_a_variable_with_another_directory_is_a_problem(self):
        root = Path(self.temp.name) / "checkout"
        (root / ".cargo").mkdir(parents=True)
        (root / ".cargo" / "config.toml").write_text('[build]\ntarget-dir = "/shared/build"\n', encoding="utf-8")
        saved = {name: os.environ.pop(name, None) for name in ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR")}
        self.addCleanup(lambda: [os.environ.__setitem__(name, value) for name, value in saved.items() if value is not None])
        self.assertEqual(disk.environment_problem(root), "")
        os.environ["CARGO_TARGET_DIR"] = "/shared/build"
        self.assertEqual(disk.environment_problem(root), "")
        os.environ["CARGO_TARGET_DIR"] = "/elsewhere"
        self.assertIn("CARGO_TARGET_DIR=/elsewhere", disk.environment_problem(root))
        del os.environ["CARGO_TARGET_DIR"]


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
