# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_cycle_tools.py
# Responsibility:   Tests of the tools of the development cycle: the scope of a change and the build directory.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/cycle_scope.py, cycle_disk.py, cycle_result.py and cycle-lib.sh."""

import importlib.util
import fcntl
import json
import os
import shutil
import signal
import subprocess
import tempfile
import time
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
result = load("cycle_result")
LIBRARY = TOOLS / "cycle-lib.sh"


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

    def test_a_page_of_the_documentation_and_the_script_of_the_steps_need_the_steps_that_check_them(self):
        """The examples of the pages are checked against the catalog, and the tests of run-all are in the release tests."""
        self.assertIn("docgen-repository", scope.needed_steps(["docs/commands/summarize.md"], set(), False))
        steps = scope.needed_steps(["tests/run-all.sh"], set(), False)
        for name in ("release-tests", "shell-scripts"):
            self.assertIn(name, steps)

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
        steps = scope.needed_steps(["tools/release/build-release.sh"], set(), False)
        for name in ("shell-scripts", "release-tests", "generated-files"):
            self.assertIn(name, steps)


class DiskTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.target = Path(self.temp.name) / "target"

    def profile(self, path, files):
        """Create a profile directory of cargo with files of the given sizes in kibibytes and ages in seconds."""
        for part in ("deps", ".fingerprint"):
            (self.target / path / part).mkdir(parents=True, exist_ok=True)
        (self.target / path / ".cargo-lock").write_bytes(b"")
        now = time.time()
        for name, kibibytes, age in files:
            file = self.target / path / name
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(b"x" * 1024 * kibibytes)
            os.utime(file, (now - age, now - age))

    def test_a_directory_under_the_limit_is_left_alone(self):
        self.profile("debug", [("deps/a", 100, 10)])
        self.assertEqual(disk.prune(self.target, 10 * 1024 * 1024), 0)
        self.assertTrue((self.target / "debug/deps/a").exists())

    def test_the_incremental_caches_go_first(self):
        self.profile("debug", [("deps/a", 100, 10), ("incremental/x/y", 300, 10)])
        removed = disk.prune(self.target, 150 * 1024)
        self.assertGreaterEqual(removed, 300 * 1024)
        self.assertFalse((self.target / "debug/incremental").exists())
        self.assertTrue((self.target / "debug/deps/a").exists())

    def test_the_profiles_of_other_targets_go_before_the_host_profiles(self):
        self.profile("debug", [("deps/a", 100, 10)])
        self.profile("aarch64-unknown-linux-gnu/debug", [("deps/b", 300, 10)])
        disk.prune(self.target, 150 * 1024)
        self.assertFalse((self.target / "aarch64-unknown-linux-gnu/debug/deps/b").exists())
        self.assertTrue((self.target / "debug/deps/a").exists())

    def test_the_oldest_files_of_the_host_profile_go_last_and_the_directory_stays(self):
        self.profile("debug", [("deps/old", 200, 1000), ("deps/new", 200, 10)])
        disk.prune(self.target, 250 * 1024)
        self.assertFalse((self.target / "debug/deps/old").exists())
        self.assertTrue((self.target / "debug/deps/new").exists())
        self.assertTrue(self.target.is_dir())

    def test_a_profile_that_another_process_holds_is_skipped(self):
        self.profile("debug", [("deps/a", 500, 1000)])
        with open(self.target / "debug/.cargo-lock", "a+b") as holder:
            fcntl.flock(holder.fileno(), fcntl.LOCK_EX)
            self.assertEqual(disk.prune(self.target, 10 * 1024), 0)
        self.assertTrue((self.target / "debug/deps/a").exists())

    def test_a_dry_run_removes_nothing(self):
        self.profile("debug", [("deps/a", 500, 1000)])
        disk.prune(self.target, 10 * 1024, dry_run=True)
        self.assertTrue((self.target / "debug/deps/a").exists())

    def test_the_guard_stops_when_the_disk_stays_below_the_minimum(self):
        self.profile("debug", [("deps/a", 10, 10)])
        ok, message = disk.guard(self.target, 1 << 60, 1 << 60)
        self.assertFalse(ok)
        self.assertIn("free space on the disk", message)

    def test_the_guard_passes_when_the_disk_has_room(self):
        self.profile("debug", [("deps/a", 10, 10)])
        ok, _ = disk.guard(self.target, 1, 1 << 40)
        self.assertTrue(ok)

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


class ResultTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        saved = os.environ.get("NURT_CHECK_RESULTS_DIR")
        os.environ["NURT_CHECK_RESULTS_DIR"] = str(Path(self.temp.name) / "results")
        self.addCleanup(lambda: os.environ.pop("NURT_CHECK_RESULTS_DIR") if saved is None else os.environ.update(NURT_CHECK_RESULTS_DIR=saved))

    def test_a_scope_that_covers_another(self):
        self.assertTrue(result.covers("all", "a,b"))
        self.assertTrue(result.covers("a,b,c", "a,b"))
        self.assertFalse(result.covers("a,b", "a,c"))
        self.assertFalse(result.covers("a,b", "all"))

    def test_the_scope_text_is_canonical(self):
        self.assertEqual(result.normalize_scope("b, a,b"), "a,b")
        self.assertEqual(result.normalize_scope(""), "all")

    def test_a_recorded_pass_answers_for_the_same_tree_only(self):
        result.record("tree1", "clippy", "PASS", 12, "all")
        self.assertEqual(result.cached_pass("tree1", "clippy", "a,b")["seconds"], 12)
        self.assertIsNone(result.cached_pass("tree2", "clippy", "all"))
        self.assertIsNone(result.cached_pass("tree1", "fmt", "all"))

    def test_a_failure_is_not_a_cached_pass(self):
        result.record("tree1", "clippy", "PASS", 12, "a")
        result.record("tree1", "clippy", "FAIL", 3, "a")
        self.assertIsNone(result.cached_pass("tree1", "clippy", "a"))

    def test_the_tree_hash_ignores_the_commit_and_follows_the_content(self):
        with tempfile.TemporaryDirectory() as directory:
            repository = Path(directory)

            def git(*arguments):
                return subprocess.run(["git", "-c", "commit.gpgsign=false", *arguments], cwd=repository, check=True, capture_output=True, text=True)

            git("init", "-q")
            (repository / "a.txt").write_text("one\n", encoding="utf-8")
            git("add", ".")
            git("-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", "first")
            clean = result.tree_hash(repository)
            git("-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "--allow-empty", "-m", "second")
            self.assertEqual(result.tree_hash(repository), clean)
            (repository / "a.txt").write_text("two\n", encoding="utf-8")
            self.assertNotEqual(result.tree_hash(repository), clean)


@unittest.skipIf(shutil.which("bash") is None, "bash is not installed")
class CleanupTest(unittest.TestCase):
    """The functions of cycle-lib.sh that remove the temporary files of a script."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.marker = Path(self.temp.name) / "temporary"
        self.hook = Path(self.temp.name) / "hook-called"

    def run_script(self, ending):
        script = (
            f'. "{LIBRARY}"\nmkdir "{self.marker}"\ntouch "{self.marker}/file"\n'
            f'cycle_remove_at_exit "{self.marker}"\nhook() {{ touch "{self.hook}"; }}\ncycle_call_at_exit hook\n{ending}\n'
        )
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=False)

    def test_the_path_and_the_function_are_cleaned_at_a_normal_end(self):
        self.assertEqual(self.run_script("exit 0").returncode, 0)
        self.assertFalse(self.marker.exists())
        self.assertTrue(self.hook.exists())

    def test_the_path_is_cleaned_after_an_error(self):
        self.assertEqual(self.run_script("exit 3").returncode, 3)
        self.assertFalse(self.marker.exists())

    def test_the_path_is_cleaned_after_a_termination(self):
        done = self.run_script("kill -TERM $$; sleep 5")
        self.assertEqual(done.returncode, 143)
        self.assertFalse(self.marker.exists())
        self.assertNotEqual(done.returncode, -signal.SIGKILL)

    def test_the_temporary_directory_exists_while_the_script_runs_and_goes_at_its_end(self):
        script = f'. "{LIBRARY}"; cycle_make_temp_dir nurt-test-cycle; test -d "$cycle_temp_dir"; echo "$cycle_temp_dir"'
        done = subprocess.run(
            ["bash", "-c", script], capture_output=True, text=True, check=False, env=dict(os.environ, TMPDIR=self.temp.name),
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        created = Path(done.stdout.strip())
        self.assertTrue(created.name.startswith("nurt-test-cycle-"))
        self.assertFalse(created.exists())


@unittest.skipIf(shutil.which("bash") is None, "bash is not installed")
class BudgetTest(unittest.TestCase):
    """The budget line of cycle-lib.sh."""

    def text(self, seconds, budget):
        script = f'. "{LIBRARY}"; cycle_budget_text {seconds} {budget} "full check"'
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=True).stdout

    def test_a_run_within_the_budget_says_so(self):
        self.assertEqual(self.text(100, 900), "budget full check: 100s of 900s, within the budget")

    def test_a_run_over_the_budget_names_the_excess(self):
        self.assertEqual(self.text(1000, 900), "budget full check: 1000s of 900s, OVER THE BUDGET by 100s")

    def test_the_budgets_are_those_of_the_cycle(self):
        script = f'. "{LIBRARY}"; echo $cycle_budget_hook_commit $cycle_budget_changed_check $cycle_budget_full_check $cycle_budget_release_build $cycle_budget_release'
        done = subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=True)
        self.assertEqual(done.stdout.split(), ["30", "300", "900", "1200", "1800"])


@unittest.skipIf(shutil.which("bash") is None, "bash is not installed")
class CopyListedFilesTest(unittest.TestCase):
    """The copy of the files of a list, which the hygiene steps of a change scan."""

    def test_the_listed_files_are_copied_with_their_directories_and_the_others_are_left_out(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "repository"
            (root / "a" / "b").mkdir(parents=True)
            (root / "a" / "b" / "listed.txt").write_text("one\n", encoding="utf-8")
            (root / "top.txt").write_text("two\n", encoding="utf-8")
            (root / "other.txt").write_text("three\n", encoding="utf-8")
            (root / "link.txt").symlink_to(root / "top.txt")
            list_file = Path(directory) / "list"
            list_file.write_text("a/b/listed.txt\ntop.txt\ngone.txt\nlink.txt\na\n", encoding="utf-8")
            copy = Path(directory) / "copy"
            copy.mkdir()
            script = f'root="{root}"; . "{LIBRARY}"; cycle_copy_listed_files "{list_file}" "{copy}"'
            subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=True)
            copied = sorted(str(path.relative_to(copy)) for path in copy.rglob("*") if path.is_file())
        self.assertEqual(copied, ["a/b/listed.txt", "top.txt"])


@unittest.skipIf(shutil.which("bash") is None, "bash is not installed")
class PreflightTest(unittest.TestCase):
    """The preflight of the release in cycle-lib.sh, run in a repository of its own with a stand-in for build-release.sh; the checks of the signatures and of the versions are replaced by empty ones, which have tests of their own."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / "repository"
        release = self.root / "tools" / "release"
        release.mkdir(parents=True)
        (release / "cycle_disk.py").symlink_to(TOOLS / "cycle_disk.py")
        (release / "cycle-lib.sh").symlink_to(LIBRARY)
        self.toolchain = release / "build-release.sh"
        self.toolchain.write_text("#!/bin/bash\nexit 0\n", encoding="utf-8")
        (self.root / "CHANGELOG.md").write_text("# Changelog\n\n## [Unreleased]\n\n## [0.1.9] - 2026-12-08\n", encoding="utf-8")
        (self.root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.1.9"\n', encoding="utf-8")
        (release / "measures_gate.py").symlink_to(TOOLS / "measures_gate.py")
        (self.root / ".cargo").mkdir()
        (self.root / ".cargo" / "config.toml").write_text(f'[build]\ntarget-dir = "{self.temp.name}/target"\n', encoding="utf-8")

    def preflight(self, version="0.1.10", minimum="0", extra=""):
        quiet = "cycle_check_signing() { :; }; cycle_check_versions() { :; };"
        script = f'root="{self.root}"; cycle_name=test; . "{self.root}/tools/release/cycle-lib.sh"; {quiet} {extra} cycle_preflight {version}'
        env = dict(os.environ, NURT_MIN_FREE_GIB=minimum)
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=False, env=env)

    def test_a_repository_without_a_problem_passes(self):
        done = self.preflight()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("the preflight passed", done.stderr)

    def test_every_problem_is_printed_in_one_run(self):
        self.toolchain.write_text("#!/bin/bash\necho 'zig is not installed'\nexit 1\n", encoding="utf-8")
        (self.root / "CHANGELOG.md").write_text("# Changelog\n\n## [0.1.9]\n", encoding="utf-8")
        done = self.preflight(minimum="100000000")
        self.assertEqual(done.returncode, 1)
        self.assertIn("3 problem(s)", done.stderr)
        self.assertIn("toolchain: zig is not installed", done.stderr)
        self.assertIn("CHANGELOG.md has no section [0.1.10]", done.stderr)
        self.assertIn("less than the minimum", done.stderr)

    def test_the_section_of_the_version_satisfies_the_changelog(self):
        (self.root / "CHANGELOG.md").write_text("# Changelog\n\n## [0.1.10] - 2026-12-10\n", encoding="utf-8")
        self.assertEqual(self.preflight().returncode, 0)

    def write_measures(self, name, report):
        directory = self.root / "bench" / "measures"
        directory.mkdir(parents=True, exist_ok=True)
        (directory / name).write_text(json.dumps(report), encoding="utf-8")

    def test_without_measures_of_the_version_the_check_says_so_and_passes(self):
        done = self.preflight()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("no measures are recorded for 0.1.10", done.stderr)

    def test_a_measure_that_is_worse_than_in_the_previous_release_is_a_problem(self):
        report = {"scenario": "s", "condition": "nurt", "steps": [], "totals": {"calls": 10, "chars": 100, "seconds": 1, "errors": 0, "repeats": 0, "disk": 0}}
        self.write_measures("session-s-nurt-0.1.9.json", report)
        worse = json.loads(json.dumps(report))
        worse["totals"]["calls"] = 11
        self.write_measures("session-s-nurt-0.1.10.json", worse)
        done = self.preflight()
        self.assertEqual(done.returncode, 1)
        self.assertIn("a measure is worse than in 0.1.9", done.stderr)
        self.write_measures("session-s-nurt-0.1.10.json", report)
        self.assertEqual(self.preflight().returncode, 0)

    def test_the_checks_of_the_signatures_and_of_the_versions_run_when_they_are_defined(self):
        extra = 'cycle_check_signing() { cycle_problem "the signature is not ready"; }; cycle_check_versions() { cycle_problem "version $1 differs"; };'
        done = self.preflight(extra=extra)
        self.assertEqual(done.returncode, 1)
        self.assertIn("the signature is not ready", done.stderr)
        self.assertIn("version 0.1.10 differs", done.stderr)


@unittest.skipIf(shutil.which("bash") is None or shutil.which("openssl") is None, "bash or openssl is not installed")
class SigningCheckTest(unittest.TestCase):
    """The check of the signatures of the release in cycle-lib.sh, with a stand-in for gpg."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)
        self.bin = self.dir / "bin"
        self.bin.mkdir()
        self.password = self.dir / "pass.txt"
        self.password.write_text("secret\n", encoding="utf-8")
        self.p12 = self.dir / "key.p12"
        key, certificate = self.dir / "key.pem", self.dir / "certificate.pem"
        for command in (
            ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", str(key), "-out", str(certificate), "-subj", "/CN=test", "-days", "2"],
            ["openssl", "pkcs12", "-export", "-out", str(self.p12), "-inkey", str(key), "-in", str(certificate), "-passout", f"file:{self.password}"],
        ):
            subprocess.run(command, capture_output=True, check=True)
        self.set_gpg(0)

    def set_gpg(self, code):
        gpg = self.bin / "gpg"
        gpg.write_text(f"#!/bin/bash\necho \"gpg $*\" >> \"{self.dir}/gpg.log\"\nexit {code}\n", encoding="utf-8")
        gpg.chmod(0o755)

    def check(self, config):
        path = self.dir / "release-signing.conf"
        if config is not None:
            path.write_text(config, encoding="utf-8")
        script = f'root="{self.dir}"; cycle_name=test; . "{LIBRARY}"; cycle_check_signing; printf "%s\\n" "${{cycle_problems[@]}}"'
        env = dict(os.environ, PATH=f"{self.bin}:{os.environ['PATH']}", NURT_RELEASE_SIGNING_CONFIG=str(path), TMPDIR=str(self.dir))
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=False, env=env).stdout

    def complete(self):
        return f"GNUPGHOME={self.dir}/home\nSIGNING_KEY_ID=ABCD\nCODESIGN_P12={self.p12}\nCODESIGN_PASSWORD_FILE={self.password}\n"

    def test_a_complete_and_working_configuration_has_no_problem(self):
        self.assertEqual(self.check(self.complete()).strip(), "")
        log = (self.dir / "gpg.log").read_text(encoding="utf-8")
        self.assertIn("--detach-sign -u ABCD", log)
        self.assertIn("--verify", log)

    def test_a_missing_configuration_is_a_problem_that_names_the_file(self):
        self.assertIn("no signing configuration", self.check(None))

    def test_a_key_that_cannot_sign_a_probe_file_is_a_problem(self):
        self.set_gpg(2)
        self.assertIn("gpg cannot sign a probe file with the key ABCD", self.check(self.complete()))

    def test_an_unreadable_or_wrong_certificate_is_a_problem(self):
        text = self.check(f"CODESIGN_P12={self.dir}/none.p12\nCODESIGN_PASSWORD_FILE={self.password}\n")
        self.assertIn("is not readable", text)
        wrong = self.dir / "wrong.txt"
        wrong.write_text("other\n", encoding="utf-8")
        text = self.check(f"CODESIGN_P12={self.p12}\nCODESIGN_PASSWORD_FILE={wrong}\n")
        self.assertIn("openssl cannot read the certificate", text)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
