# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_bump_version.py
# Responsibility:   Tests of tools/release/bump_version.py: the rule of every kind of file that carries the version.
# Dependencies:     git
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/bump_version.py on a repository of its own."""

import importlib.util
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "release" / "bump_version.py"

FILES = {
    "Cargo.toml": '[workspace.package]\nversion = "0.1.9"\n\n[workspace.dependencies]\nnurt-core = { path = "crates/nurt-core", version = "0.1.9" }\nserde = "0.1.9"\nother = { version = "0.1.9" }\n',
    "Cargo.lock": '[[package]]\nname = "nurt-core"\nversion = "0.1.9"\n\n[[package]]\nname = "other-crate"\nversion = "0.1.9"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\n',
    "src/main.rs": "// Version:          0.1.9, 2026-12-09\nfn main() {}\n",
    "src/older.rs": "// Version:          0.1.3, 2026-11-20\nfn older() {}\n",
    "src/newer.rs": "// Version:          0.2.0, 2026-12-10\nfn newer() {}\n",
    "tests/corpus/frozen.rs": "// Version:          0.1.3, 2026-11-20\nfn frozen() {}\n",
    "bindings/go/nurt.go": '// Version:          0.1.9, 2026-12-05\nconst Version = "0.1.9"\nconst Other = "10.1.9"\nconst Next = "0.1.90"\n',
    "bindings/node/package-lock.json": '{"name": "nurt", "version": "0.1.9", "packages": {"": {"version": "0.1.9"}, "node_modules/x": {"version": "0.1.9"}}}\n',
    "docs/guide.md": "<!-- Version:          0.1.9, 2026-12-08 -->\nThe archive nurt-0.1.9-x86_64.tar.gz of release 0.1.9 and the file v0.1.9.\n",
    "tests/golden/hashes.tsv": "# Version:          0.1.9, 2026-12-08\nrecorded\t0.1.9\n",
    "third_party/lib/data.txt": "# Version:          0.1.9, 2026-12-08\nthird party 0.1.9\n",
    "website/src/page.md": "<!-- Version:          0.1.9, 2026-12-08 -->\nwebsite 0.1.9\n",
    "CHANGELOG.md": "<!-- Version:          0.1.9, 2026-12-08 -->\n# Changelog\n\n## [Unreleased]\n\n- a change\n\n## [0.1.9] - 2026-12-09\n\n[Unreleased]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.9...HEAD\n[0.1.9]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.8...v0.1.9\n",
}


def load():
    specification = importlib.util.spec_from_file_location("bump_version", SCRIPT)
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


bump = load()


@unittest.skipIf(shutil.which("git") is None, "git is not installed")
class BumpVersionTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for name, text in FILES.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)

    def run_script(self, *arguments):
        return subprocess.run(
            ["python3", "-I", str(SCRIPT), "0.1.9", "0.1.10", "--root", str(self.root), "--date", "2026-12-11", *arguments],
            capture_output=True, text=True, check=False,
        )

    def read(self, name):
        return (self.root / name).read_text(encoding="utf-8")

    def test_the_header_of_every_file_gets_the_new_version_and_keeps_its_date(self):
        self.assertEqual(self.run_script().returncode, 0)
        self.assertIn("Version:          0.1.10, 2026-12-09", self.read("src/main.rs"))
        self.assertIn("Version:          0.1.10, 2026-12-08", self.read("tests/golden/hashes.tsv"))
        self.assertIn("Version:          0.1.10, 2026-12-08", self.read("third_party/lib/data.txt"))
        self.assertIn("Version:          0.1.10, 2026-12-08", self.read("website/src/page.md"))

    def test_the_header_of_an_older_version_gets_the_new_version_and_a_newer_one_is_kept(self):
        self.assertEqual(self.run_script().returncode, 0)
        self.assertIn("Version:          0.1.10, 2026-11-20", self.read("src/older.rs"))
        self.assertIn("Version:          0.2.0, 2026-12-10", self.read("src/newer.rs"))

    def test_the_header_of_a_frozen_corpus_keeps_its_older_version(self):
        self.assertEqual(self.run_script().returncode, 0)
        self.assertIn("Version:          0.1.3, 2026-11-20", self.read("tests/corpus/frozen.rs"))

    def test_check_fails_while_a_header_of_an_older_version_is_found(self):
        self.assertEqual(self.run_script().returncode, 0)
        (self.root / "src" / "older.rs").write_text("// Version:          0.1.3, 2026-11-20\nfn older() {}\n", encoding="utf-8")
        result = self.run_script("--check")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("src/older.rs", result.stdout + result.stderr)

    def test_cargo_changes_the_packages_of_the_repository_only(self):
        self.run_script()
        manifest = self.read("Cargo.toml")
        self.assertIn('version = "0.1.10"\n', manifest)
        self.assertIn('path = "crates/nurt-core", version = "0.1.10"', manifest)
        self.assertIn('serde = "0.1.9"', manifest)
        self.assertIn('other = { version = "0.1.9" }', manifest)
        lock = self.read("Cargo.lock")
        self.assertIn('name = "nurt-core"\nversion = "0.1.10"', lock)
        self.assertIn('name = "other-crate"\nversion = "0.1.9"', lock)

    def test_a_whole_word_is_changed_and_a_longer_number_is_not(self):
        self.run_script()
        text = self.read("bindings/go/nurt.go")
        self.assertIn('const Version = "0.1.10"', text)
        self.assertIn('"10.1.9"', text)
        self.assertIn('"0.1.90"', text)

    def test_the_files_of_test_data_and_third_party_and_the_website_keep_the_recorded_value(self):
        self.run_script()
        self.assertIn("recorded\t0.1.9", self.read("tests/golden/hashes.tsv"))
        self.assertIn("third party 0.1.9", self.read("third_party/lib/data.txt"))
        self.assertIn("website 0.1.9", self.read("website/src/page.md"))

    def test_the_package_lock_changes_the_package_and_its_root_entry_only(self):
        self.run_script()
        text = self.read("bindings/node/package-lock.json")
        self.assertEqual(text.count("0.1.10"), 2)
        self.assertIn('"node_modules/x": {"version": "0.1.9"}', text)

    def test_the_documentation_changes_the_release_and_the_name_of_the_archive_but_not_a_tag(self):
        self.run_script()
        text = self.read("docs/guide.md")
        self.assertIn("nurt-0.1.10-x86_64.tar.gz of release 0.1.10", text)
        self.assertIn("v0.1.9", text)

    def test_a_file_that_states_what_the_old_release_was_keeps_its_text(self):
        """The header follows the release; the sentence about the old release stays true."""
        (self.root / "docs/integrators").mkdir(parents=True)
        (self.root / "docs/integrators/README.md").write_text("<!-- Version:          0.1.9, 2026-12-05 -->\nUp to 0.1.9 the library had no front end.\n", encoding="utf-8")
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)
        self.run_script()
        text = self.read("docs/integrators/README.md")
        self.assertIn("Version:          0.1.10, 2026-12-05", text)
        self.assertIn("Up to 0.1.9 the library", text)

    def test_the_mark_of_the_current_version_follows_the_release_outside_the_test_data(self):
        """A sentence about the current release carries the mark, also in a historical file."""
        mark = "<!-- current-version -->{}<!-- /current-version -->"
        (self.root / "docs/integrators").mkdir(parents=True)
        (self.root / "docs/integrators/README.md").write_text(f"Up to 0.1.9 the library had no front end; the build of release {mark.format('0.1.9')} has one.\n", encoding="utf-8")
        (self.root / "tests/corpus/mark.md").write_text(f"recorded {mark.format('0.1.9')}\n", encoding="utf-8")
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)
        self.assertEqual(self.run_script().returncode, 0)
        text = self.read("docs/integrators/README.md")
        self.assertIn("Up to 0.1.9 the library", text)
        self.assertIn(mark.format("0.1.10"), text)
        self.assertIn(mark.format("0.1.9"), self.read("tests/corpus/mark.md"))
        self.assertEqual(bump.mark_problems(self.root, "0.1.10"), [])

    def test_a_mark_of_the_current_version_that_names_another_version_is_a_problem(self):
        (self.root / "docs/note.md").write_text("release <!-- current-version -->0.1.9<!-- /current-version -->\n", encoding="utf-8")
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)
        self.assertEqual(
            bump.mark_problems(self.root, "0.1.10"),
            ["docs/note.md:1: the mark of the current version names 0.1.9, expected 0.1.10"],
        )

    def test_the_changelog_opens_the_section_of_the_new_version(self):
        self.run_script()
        text = self.read("CHANGELOG.md")
        self.assertIn("## [Unreleased]\n\n## [0.1.10] - 2026-12-11\n\n- a change", text)
        self.assertIn("[0.1.10]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.9...v0.1.10\n[0.1.9]:", text)
        self.assertIn("## [0.1.9] - 2026-12-09", text)
        self.assertIn("[Unreleased]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.10...HEAD", text)
        self.assertIn("Version:          0.1.10, 2026-12-08", text)

    def test_running_it_twice_changes_nothing_the_second_time(self):
        self.run_script()
        done = self.run_script("--check")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_check_changes_nothing_and_fails_while_the_old_version_is_found(self):
        done = self.run_script("--check")
        self.assertEqual(done.returncode, 1)
        self.assertIn("Cargo.toml", done.stdout)
        self.assertIn('version = "0.1.9"', self.read("Cargo.toml"))

    def test_a_version_that_is_not_three_numbers_is_a_usage_error(self):
        done = subprocess.run(["python3", "-I", str(SCRIPT), "0.1", "0.2.0"], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 2)


@unittest.skipIf(shutil.which("git") is None, "git is not installed")
class ComponentsTest(unittest.TestCase):
    """The check of the versions of the components on the repository itself."""

    def test_the_components_of_this_repository_agree(self):
        done = subprocess.run(
            ["python3", "-I", str(SCRIPT), "--components", "--root", str(support.PACKAGING.parent)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_a_component_that_differs_is_named(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.1.10"\n', encoding="utf-8")
            (root / "bindings/go").mkdir(parents=True)
            (root / "bindings/go/nurt.go").write_text('const Version = "0.1.9"\n', encoding="utf-8")
            (root / "CONTRIBUTING.md").write_text("| `integrations/vscode/package.json` | `0.1.0` | x |\n", encoding="utf-8")
            done = subprocess.run(["python3", "-I", str(SCRIPT), "--components", "--root", str(root)], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 1)
        self.assertIn("bindings/go/nurt.go: version 0.1.9, expected 0.1.10", done.stdout)
        self.assertIn("integrations/vscode/package.json: no version found", done.stdout)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
