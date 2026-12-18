# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_run_all.py
# Responsibility:   Tests of tests/run-all.sh and tools/release/full-check.sh: the list of steps, the coverage of the workflows of the bindings, the arguments, the log files, the summary and the exit code.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-14
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of the steps of the check of the repository, tests/run-all.sh, and of the full check, tools/release/full-check.sh.

The tests run the script with a stand-in for cargo that records its arguments
and fails on demand, so that the steps, the logs, the summary and the exit code
are checked without a build. The step that scans the repository for generated
files reads files only and runs on the repository itself.
"""

import json
import os
import re
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

ROOT = support.PACKAGING.parent
SCRIPT = ROOT / "tests" / "run-all.sh"


def script_limit(name):
    """Returns the number that tests/run-all.sh assigns to the limit `name`; the limits only fall, so the tests read them."""
    match = re.search(rf"(?m)^{name}=(\d+)$", SCRIPT.read_text(encoding="utf-8"))
    if match is None:
        raise AssertionError(f"{name} is not set in tests/run-all.sh")
    return int(match.group(1))


FULL_CHECK = ROOT / "tools" / "release" / "full-check.sh"
WORKFLOWS = ROOT / ".github" / "workflows"

REQUIRED_STEPS = (
    "head",
    "fmt",
    "patterns",
    "clippy",
    "build",
    "test",
    "doctest",
    "differential",
    "doc",
    "deny",
    "advisories",
    "hygiene-content",
    "hygiene-style",
    "hygiene-headers",
    "shell-scripts",
    "actionlint",
    "release-tests",
)

# Tools that the script itself needs; the tests give it these and nothing else
# when a step must find a tool missing.
SCRIPT_TOOLS = ("bash", "env", "dirname", "sed", "tr", "ls", "date", "mkdir", "cat", "rm", "uname", "grep", "head", "tail", "sha256sum", "python3", "git", "stat", "seq", "tee", "cut", "sort", "uniq", "wc", "awk")

CARGO = """#!/bin/bash
echo "cargo $*" >> "$STUB_LOG"
if [ "$1" = machete ]; then
  echo "nurt-doc -- ./crates/nurt-doc/Cargo.toml:"
  for index in $(seq 1 "${STUB_UNUSED:-0}"); do printf '\\tunused%s\\n' "$index"; done
  exit 0
fi
if [ "$1" = tree ]; then
  for index in $(seq 1 "${STUB_DUPLICATES:-0}"); do printf 'package%s v1.0.0\\npackage%s v2.0.0\\n' "$index" "$index"; done
  exit 0
fi
if [ -n "${STUB_CARGO_FAIL_WORD:-}" ]; then
  case " $* " in *" $STUB_CARGO_FAIL_WORD "*) echo "stub failure" >&2; exit 1 ;; esac
fi
exit 0
"""


def listed_steps():
    done = subprocess.run(["bash", str(SCRIPT), "--list"], capture_output=True, text=True, check=False)
    assert done.returncode == 0, done.stderr
    return done.stdout.split()


class ScriptTextTest(unittest.TestCase):
    def setUp(self):
        self.text = SCRIPT.read_text(encoding="utf-8")

    def test_the_script_is_valid_bash_and_executable(self):
        done = subprocess.run(["bash", "-n", str(SCRIPT)], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertTrue(SCRIPT.stat().st_mode & stat.S_IXUSR)

    def test_the_required_steps_are_listed_once_and_in_order(self):
        steps = listed_steps()
        self.assertEqual(len(steps), len(set(steps)))
        positions = [steps.index(name) for name in REQUIRED_STEPS]
        self.assertEqual(positions, sorted(positions))

    def test_the_commands_of_the_continuous_integration_are_run(self):
        for command in (
            "cargo fmt --all --check",
            'cargo clippy "${packages[@]}" --all-targets --locked -- -D warnings',
            'cargo build "${packages[@]}" --all-targets --locked',
            "cargo nextest run --workspace --locked --no-fail-fast --no-tests=fail",
            'cargo nextest run "${packages[@]}" --locked --no-fail-fast --no-tests=pass',
            'cargo test "${library_packages[@]}" --doc --locked',
            "cargo test -p nurt-files --features differential --locked --no-fail-fast --test 'differential_*'",
            'RUSTDOCFLAGS="-D warnings" cargo doc "${packages[@]}" --no-deps --locked',
            "cargo deny --locked check bans licenses sources",
            "cargo deny --locked check advisories",
            'bash tools/ci/repo-hygiene.sh --only "$group"',
            "run_hygiene content",
            "run_hygiene style",
            "run_hygiene headers",
        ):
            with self.subTest(command=command):
                self.assertIn(command, self.text)

    def test_the_patterns_are_refreshed_and_compared(self):
        for command in (
            "NURT_BLESS=1 cargo test --locked -p nurt-contracts",
            "NURT_REGENERATE_GOLDEN=1 cargo test --locked -p nurt-bind --test bind_golden",
            "NURT_REGENERATE_CORPUS=1 cargo test --locked -p nurt-correct",
            "NURT_BLESS=1 cargo test --locked -p nurt-syntax --test hash_golden",
            "NURT_BLESS=1 cargo test --locked -p nurt-tooldef",
        ):
            with self.subTest(command=command):
                self.assertIn(command, self.text)
        self.assertIn('[ "$before" != "$after" ]', self.text)

    def test_the_checks_of_the_python_binding_are_run(self):
        for command in (
            "tools/gen_types.py --check",
            "unittest discover -s tests",
            "-m mypy",
            "ruff=(python3 -m ruff)",
            "ruff=(ruff)",
            '"${ruff[@]}" check src tools tests',
        ):
            with self.subTest(command=command):
                self.assertIn(command, self.text)

    def test_the_tests_of_the_bindings_run_on_the_real_artifacts(self):
        # The tests of the real engine and of the stub library are skipped by
        # the bindings when the artifacts are not named; every step of a
        # binding names them, and a skipped test of the real artifacts fails.
        for command in (
            'export NURT_TEST_EXECUTABLE="$target_dir/debug/nurt"',
            "cargo build --locked --release -p nurt-ffi --features stub",
            'NURT_TEST_LIBRARY="$stub_library"',
            'NURT_TEST_LIBRARY="$target_dir/debug/libnurt_ffi.so"',
            "tests of the real artifacts were skipped",
        ):
            with self.subTest(command=command):
                self.assertIn(command, self.text)
        for step in ("python_test", "node", "go", "dotnet", "java"):
            with self.subTest(step=step):
                body = self.text[self.text.index(f"step_bindings_{step}()"):]
                body = body[: body.index("\n}\n")]
                self.assertIn("engine_artifacts", body)

    def test_every_workflow_of_a_binding_has_a_step(self):
        steps = listed_steps()
        workflows = sorted(path.stem[len("bindings-"):] for path in WORKFLOWS.glob("bindings-*.yml"))
        self.assertTrue(workflows)
        for language in workflows:
            with self.subTest(language=language):
                self.assertTrue(
                    [step for step in steps if step.startswith(f"bindings-{language}")],
                    f"no step runs the checks of .github/workflows/bindings-{language}.yml",
                )

    def test_a_check_of_a_workflow_of_a_binding_is_in_the_script(self):
        """The commands that bindings-*.yml run before the merge into main are named in the script."""
        for workflow in sorted(WORKFLOWS.glob("bindings-*.yml")):
            text = workflow.read_text(encoding="utf-8")
            for command in re.findall(r"run: (go (?:vet|test)[^\n]*|npm test|mvn -B -ntp verify|dotnet build [^\n]*)", text):
                head = command.split()[0:2]
                with self.subTest(workflow=workflow.name, command=command):
                    self.assertIn(" ".join(head), self.text)

    def test_a_skip_names_the_missing_tool(self):
        self.assertIn('skip_step "tool not installed: $tool"', self.text)

    def test_the_usage_names_the_options(self):
        done = subprocess.run(["bash", str(SCRIPT), "--help"], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 2)
        for text in ("--out", "--base", "--only", "--skip", "--scope", "--allow-dirty", "--keep-logs", "--list"):
            self.assertIn(text, done.stderr)


class FullCheckTest(unittest.TestCase):
    """The full check is one call of danaco-git-test with the scope release."""

    def test_the_script_is_valid_bash_and_executable(self):
        done = subprocess.run(["bash", "-n", str(FULL_CHECK)], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertTrue(FULL_CHECK.stat().st_mode & stat.S_IXUSR)

    def test_the_script_calls_the_program_with_the_scope_release(self):
        text = FULL_CHECK.read_text(encoding="utf-8")
        self.assertIn('tools/verify/verify.py" --scope release --mode block', text)

    def test_the_check_names_the_platforms_of_the_release(self):
        configuration = json.loads((ROOT / ".github" / "git-test.json").read_text(encoding="utf-8"))
        self.assertEqual(configuration["platforms"], ["linux", "windows-x64"])

    def test_the_budgets_of_the_levels_are_those_of_the_cycle(self):
        code = (
            "import sys, os; sys.path.insert(0, sys.argv[1]); import verify; verify.set_budgets(); "
            "print(*[os.environ[f'DANACO_CODE_MCP_GIT_TEST_BUDGET_{name}_SECONDS'] for name in ('PRE_COMMIT', 'PRE_PUSH', 'FULL', 'RELEASE')])"
        )
        environment = {key: value for key, value in os.environ.items() if "BUDGET" not in key}
        done = subprocess.run(
            ["python3", "-I", "-c", code, str(ROOT / "tools" / "verify")],
            capture_output=True, text=True, check=True, env=environment,
        )
        self.assertEqual(done.stdout.split(), ["30", "300", "900", "1800"])

    def test_a_budget_that_the_caller_set_is_kept(self):
        code = (
            "import sys, os; sys.path.insert(0, sys.argv[1]); import verify; verify.set_budgets(); "
            "print(os.environ['DANACO_CODE_MCP_GIT_TEST_BUDGET_RELEASE_SECONDS'])"
        )
        environment = dict(os.environ, DANACO_CODE_MCP_GIT_TEST_BUDGET_RELEASE_SECONDS="60")
        done = subprocess.run(
            ["python3", "-I", "-c", code, str(ROOT / "tools" / "verify")],
            capture_output=True, text=True, check=True, env=environment,
        )
        self.assertEqual(done.stdout.strip(), "60")

    def test_the_scope_of_the_program_reaches_the_script_of_the_steps(self):
        done = subprocess.run(
            ["python3", "-I", "-c", "import sys; sys.path.insert(0, sys.argv[1]); import verify; print(verify.check_scope(sys.argv[2:]))", str(ROOT / "tools" / "verify"), "--level", "pre-push"],
            capture_output=True, text=True, check=True,
        )
        self.assertEqual(done.stdout.strip(), "changed")
        done = subprocess.run(
            ["python3", "-I", "-c", "import sys; sys.path.insert(0, sys.argv[1]); import verify; print(verify.check_scope(sys.argv[2:]))", str(ROOT / "tools" / "verify"), "--scope", "release"],
            capture_output=True, text=True, check=True,
        )
        self.assertEqual(done.stdout.strip(), "full")


class GeneratedFilesTest(unittest.TestCase):
    def test_every_use_of_check_in_the_repository_is_known(self):
        with tempfile.TemporaryDirectory() as directory:
            done = subprocess.run(
                ["bash", str(SCRIPT), "--only", "generated-files", "--out", str(Path(directory) / "out")],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertIn("PASS\tgenerated-files", done.stdout)


class RunTest(unittest.TestCase):
    """The script with a stand-in for cargo."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)
        self.bin = self.dir / "bin"
        self.bin.mkdir()
        for name in SCRIPT_TOOLS:
            path = shutil.which(name)
            self.assertIsNotNone(path, name)
            (self.bin / name).symlink_to(path)
        cargo = self.bin / "cargo"
        cargo.write_text(CARGO, encoding="utf-8")
        cargo.chmod(cargo.stat().st_mode | stat.S_IXUSR)
        machete = self.bin / "cargo-machete"
        machete.write_text("#!/bin/bash\nexit 0\n", encoding="utf-8")
        machete.chmod(machete.stat().st_mode | stat.S_IXUSR)
        self.log = self.dir / "stub.log"
        self.log.write_text("")
        self.out = self.dir / "out"

    def run_script(self, *arguments, **extra):
        # The stubs build nothing, so the check of free disk space must not
        # depend on the disk of the machine that runs the tests.
        env = {
            "PATH": str(self.bin),
            "STUB_LOG": str(self.log),
            "HOME": str(self.dir),
            "TMPDIR": str(self.dir),
            "NURT_MIN_FREE_GIB": "0",
        }
        env.update({key: str(value) for key, value in extra.items()})
        return subprocess.run(
            [shutil.which("bash"), str(SCRIPT), "--out", str(self.out), "--keep-logs", *arguments],
            capture_output=True,
            text=True,
            check=False,
            env=env,
        )

    def summary(self):
        rows = {}
        for line in (self.out / "summary.txt").read_text(encoding="utf-8").splitlines():
            status, name, _seconds, reason = line.split("\t")
            rows[name] = (status, reason)
        return rows

    def test_a_passing_step_is_logged_summarised_and_exits_with_zero(self):
        done = self.run_script("--only", "fmt")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(self.summary()["fmt"][0], "PASS")
        self.assertTrue((self.out / "fmt.log").is_file())
        self.assertEqual((self.out / "exit-code.txt").read_text().strip(), "0")
        self.assertIn("cargo fmt --all --check", self.log.read_text())

    def test_a_failing_step_fails_the_check_and_the_next_steps_still_run(self):
        done = self.run_script("--only", "fmt,doctest", STUB_CARGO_FAIL_WORD="fmt")
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        rows = self.summary()
        self.assertEqual(rows["fmt"][0], "FAIL")
        self.assertEqual(rows["doctest"][0], "PASS")
        self.assertIn("stub failure", (self.out / "fmt.log").read_text())
        self.assertEqual((self.out / "exit-code.txt").read_text().strip(), "1")

    def test_a_step_fails_when_its_first_command_fails_and_the_next_ones_pass(self):
        """The step patterns runs five commands; a failure of the first one fails the step."""
        done = self.run_script("--only", "patterns", "--no-cache", STUB_CARGO_FAIL_WORD="nurt-contracts")
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertEqual(self.summary()["patterns"][0], "FAIL")
        self.assertIn("stub failure", (self.out / "patterns.log").read_text())

    def test_the_logs_are_printed_in_the_summary_and_removed_without_keep_logs(self):
        env = {
            "PATH": str(self.bin),
            "STUB_LOG": str(self.log),
            "HOME": str(self.dir),
            "TMPDIR": str(self.dir),
            "STUB_CARGO_FAIL_WORD": "fmt",
            "NURT_MIN_FREE_GIB": "0",
        }
        done = subprocess.run(
            [shutil.which("bash"), str(SCRIPT), "--out", str(self.out), "--only", "fmt"],
            capture_output=True, text=True, check=False, env=env,
        )
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn("last lines of the log of fmt", done.stdout)
        self.assertIn("stub failure", done.stdout)
        self.assertFalse(self.out.exists())

    def test_a_step_that_passed_for_the_tree_is_not_run_again(self):
        results = self.dir / "results"
        first = self.run_script("--only", "fmt", NURT_CHECK_RESULTS_DIR=results)
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        self.assertEqual(self.log.read_text().count("cargo fmt --all"), 1)
        shutil.rmtree(self.out)
        second = self.run_script("--only", "fmt", NURT_CHECK_RESULTS_DIR=results)
        self.assertEqual(second.returncode, 0, second.stdout + second.stderr)
        self.assertEqual(self.log.read_text().count("cargo fmt --all"), 1)
        self.assertIn("cached", self.summary()["fmt"][1])
        shutil.rmtree(self.out)
        third = self.run_script("--only", "fmt", "--no-cache", NURT_CHECK_RESULTS_DIR=results)
        self.assertEqual(third.returncode, 0, third.stdout + third.stderr)
        self.assertEqual(self.log.read_text().count("cargo fmt --all"), 2)

    def test_the_step_advisories_is_run_again_for_the_same_tree(self):
        """The database of advisories changes daily, so a passed run is not kept."""
        results = self.dir / "results"
        for _ in range(2):
            shutil.rmtree(self.out, ignore_errors=True)
            done = self.run_script("--only", "advisories", NURT_CHECK_RESULTS_DIR=results)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(self.log.read_text().count("deny --locked check advisories"), 2)

    def test_a_failed_step_is_not_cached(self):
        results = self.dir / "results"
        self.run_script("--only", "fmt", STUB_CARGO_FAIL_WORD="fmt", NURT_CHECK_RESULTS_DIR=results)
        shutil.rmtree(self.out)
        again = self.run_script("--only", "fmt", NURT_CHECK_RESULTS_DIR=results)
        self.assertEqual(again.returncode, 0, again.stdout + again.stderr)
        self.assertEqual(self.log.read_text().count("cargo fmt --all"), 2)

    def test_the_unused_dependencies_may_not_exceed_the_limit(self):
        limit = script_limit("UNUSED_DEPENDENCIES_LIMIT")
        passing = self.run_script("--only", "unused-dependencies", "--no-cache", STUB_UNUSED=limit)
        self.assertEqual(passing.returncode, 0, passing.stdout + passing.stderr)
        shutil.rmtree(self.out)
        failing = self.run_script("--only", "unused-dependencies", "--no-cache", STUB_UNUSED=limit + 1)
        self.assertEqual(failing.returncode, 1, failing.stdout + failing.stderr)
        self.assertEqual(self.summary()["unused-dependencies"][0], "FAIL")

    def test_the_packages_in_two_versions_may_not_exceed_the_limit(self):
        limit = script_limit("DUPLICATE_DEPENDENCIES_LIMIT")
        passing = self.run_script("--only", "duplicate-dependencies", "--no-cache", STUB_DUPLICATES=limit)
        self.assertEqual(passing.returncode, 0, passing.stdout + passing.stderr)
        shutil.rmtree(self.out)
        failing = self.run_script("--only", "duplicate-dependencies", "--no-cache", STUB_DUPLICATES=limit + 1)
        self.assertEqual(failing.returncode, 1, failing.stdout + failing.stderr)

    def test_a_missing_tool_skips_the_step_with_the_tool_in_the_reason(self):
        done = self.run_script("--only", "actionlint")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        status, reason = self.summary()["actionlint"]
        self.assertEqual(status, "SKIP")
        self.assertIn("actionlint", reason)

    def test_skip_leaves_out_the_listed_steps(self):
        done = self.run_script("--skip", ",".join(step for step in listed_steps() if step not in ("fmt", "doctest")))
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(sorted(self.summary()), ["doctest", "fmt"])

    def test_an_unknown_step_is_a_usage_error(self):
        done = self.run_script("--only", "no-such-step")
        self.assertEqual(done.returncode, 2)
        self.assertIn("unknown step", done.stderr)

    def test_only_and_skip_together_are_a_usage_error(self):
        done = self.run_script("--only", "fmt", "--skip", "doctest")
        self.assertEqual(done.returncode, 2)

    def test_a_non_empty_output_directory_is_a_usage_error(self):
        self.out.mkdir()
        (self.out / "old.log").write_text("x")
        done = self.run_script("--only", "fmt")
        self.assertEqual(done.returncode, 2)
        self.assertIn("not empty", done.stderr)
        self.assertEqual(os.listdir(self.out), ["old.log"])


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
