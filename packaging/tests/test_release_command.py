# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_release_command.py
# Responsibility:   Tests of tools/release/release.sh: the arguments, the refusals before any change and the functions of the notes and of the checksums.
# Dependencies:     bash, git
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/release.sh.

The command is sourced for the functions that build the notes of the release and the file of
the checksums; the refusals before any change run the command itself.
"""

import hashlib
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "release" / "release.sh"

# Stand-in for the GitHub CLI: the run list holds only the run of an earlier attempt until the
# second poll after `workflow run`, then the new run 101 for the commit of the tag.
GITHUB_CLI_STUB = r'''
root="$1"; dir="$2"; sha="$3"
sleep() { :; }
gh() {
  case "$1 $2" in
    "workflow run") touch "$dir/started" ;;
    "run list")
      local filter="" data
      while [ $# -gt 0 ]; do if [ "$1" = --jq ]; then filter="$2"; fi; shift; done
      if [ ! -e "$dir/started" ]; then
        data='[{"databaseId":100,"headSha":"old"}]'
      else
        polls=$(( $(cat "$dir/polls" 2>/dev/null || echo 0) + 1 )); echo "$polls" > "$dir/polls"
        if [ "$polls" -lt 2 ]; then
          data='[{"databaseId":100,"headSha":"old"}]'
        else
          data="[{\"databaseId\":101,\"headSha\":\"$sha\"},{\"databaseId\":100,\"headSha\":\"old\"}]"
        fi
      fi
      printf '%s' "$data" | jq -r "$filter" ;;
    "run watch") echo "$3" > "$dir/watched" ;;
    "run download") mkdir -p "$5/x"; touch "$5/x/nurt-0.1.10-aarch64-apple-darwin.tar.gz" ;;
  esac
}
release_macos_archives 0.1.10 "$dir/macos"
'''


@unittest.skipIf(shutil.which("bash") is None, "bash is not installed")
class ReleaseArgumentsTest(unittest.TestCase):
    def run_script(self, *arguments):
        return subprocess.run(["bash", str(SCRIPT), *arguments], capture_output=True, text=True, check=False)

    def test_the_script_is_valid_bash_and_executable(self):
        done = subprocess.run(["bash", "-n", str(SCRIPT)], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertTrue(SCRIPT.stat().st_mode & stat.S_IXUSR)

    def test_the_usage_names_the_option_and_the_version(self):
        done = self.run_script("--help")
        self.assertEqual(done.returncode, 2)
        self.assertIn("release.sh <version> [--publish]", done.stderr)

    def test_a_missing_or_invalid_version_is_refused(self):
        self.assertEqual(self.run_script().returncode, 2)
        done = self.run_script("1.2")
        self.assertEqual(done.returncode, 1)
        self.assertIn("invalid version", done.stderr)

    def test_the_command_runs_on_the_branch_of_the_release_only(self):
        done = self.run_script("9.9.9")
        self.assertEqual(done.returncode, 1)
        self.assertIn("the command runs on the branch release-9.9.9", done.stderr)

    def test_the_steps_of_the_release_are_in_the_documented_order(self):
        text = SCRIPT.read_text(encoding="utf-8")
        order = [text.index(marker) for marker in ('release_step "preflight"', 'release_step "version', 'release_step "push of the branch"', 'release_step "full check and build', 'release_step "publish"')]
        self.assertEqual(order, sorted(order))

    def test_nothing_is_published_without_the_option(self):
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertIn('if [ "$publish" -eq 1 ]; then', text)
        self.assertIn("nothing is published without --publish", text)


@unittest.skipIf(shutil.which("bash") is None, "bash is not installed")
class ReleaseFunctionsTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)

    def call(self, body):
        script = f'. "{SCRIPT}"; {body}'
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=False)

    def test_the_notes_are_the_section_of_the_version_without_its_heading(self):
        done = self.call(f'root="{self.dir}"; release_notes 0.1.10')
        self.assertEqual(done.stdout, "")
        (self.dir / "CHANGELOG.md").write_text(
            "# Changelog\n\n## [Unreleased]\n\n## [0.1.10] - 2026-12-11\n\n### Changed\n\n- a change\n\n## [0.1.9] - 2026-12-09\n\n- older\n",
            encoding="utf-8",
        )
        done = self.call(f'root="{self.dir}"; release_notes 0.1.10')
        self.assertEqual(done.stdout, "\n### Changed\n\n- a change\n\n")

    def test_the_merge_needs_the_status_danaco_git_test_with_the_state_success(self):
        override = 'release_head() { echo abc123; }; release_status_state() { echo "$STATE"; }; '
        passing = subprocess.run(["bash", "-c", f'. "{SCRIPT}"; {override} STATE=success release_require_status; echo done'], capture_output=True, text=True, check=False)
        self.assertEqual(passing.returncode, 0, passing.stderr)
        self.assertIn("done", passing.stdout)
        for state in ("failure", "pending", "missing"):
            with self.subTest(state=state):
                failing = subprocess.run(["bash", "-c", f'. "{SCRIPT}"; {override} STATE={state} release_require_status; echo done'], capture_output=True, text=True, check=False)
                self.assertEqual(failing.returncode, 1)
                self.assertIn(f"has the status danaco/git-test {state}, not success", failing.stderr)
                self.assertNotIn("done", failing.stdout)

    def test_the_check_of_a_release_that_is_published_posts_its_status(self):
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertIn("release_check_arguments=(--post-status)", text)
        self.assertIn('"${release_check_arguments[@]}" >"$logs/check.log"', text)
        publish = text[text.index("release_publish() {"):]
        self.assertLess(publish.index("release_require_status"), publish.index('tag -s "v$version"'))
        self.assertLess(publish.index('tag -s "v$version"'), publish.index("gh release create"))
        self.assertNotIn('push origin "$branch"', publish)


    def test_the_macos_archives_come_from_the_run_that_the_call_started(self):
        """The run of an earlier attempt, still the newest while the new run is not registered, is never taken."""
        repo = self.dir / "repo"
        repo.mkdir()
        git = ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false", "-C", str(repo)]
        for command in (["init", "-q"], ["commit", "-q", "--allow-empty", "-m", "x"], ["tag", "v0.1.10"]):
            subprocess.run([*git, *command], check=True, capture_output=True)
        sha = subprocess.run([*git, "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
        stub = self.dir / "stub.sh"
        stub.write_text(GITHUB_CLI_STUB, encoding="utf-8")
        done = self.call(f'. "{stub}" "{repo}" "{self.dir}" "{sha}"')
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((self.dir / "watched").read_text().strip(), "101")
        self.assertTrue((self.dir / "macos" / "nurt-0.1.10-aarch64-apple-darwin.tar.gz").is_file())

    def test_the_macos_archives_replace_their_lines_and_the_checksums_stay_sorted_and_valid(self):
        output = self.dir / "output"
        macos = self.dir / "macos"
        output.mkdir()
        macos.mkdir()
        linux = output / "nurt-0.1.10-x86_64-unknown-linux-gnu.tar.gz"
        linux.write_bytes(b"linux")
        stale = output / "nurt-0.1.10-aarch64-apple-darwin.tar.gz"
        stale.write_bytes(b"stale")
        (macos / "nurt-0.1.10-aarch64-apple-darwin.tar.gz").write_bytes(b"new arm")
        (macos / "nurt-0.1.10-x86_64-apple-darwin.tar.gz").write_bytes(b"new intel")
        lines = [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}" for path in (linux, stale)]
        (output / "checksums.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        done = self.call(f'root="{self.dir}"; release_merge_checksums "{output}" "{macos}"')
        self.assertEqual(done.returncode, 0, done.stderr)
        text = (output / "checksums.txt").read_text(encoding="utf-8")
        names = [line.split("  ")[1] for line in text.splitlines()]
        self.assertEqual(names, sorted(names))
        self.assertEqual(len(names), 3)
        self.assertEqual(stale.read_bytes(), b"new arm")
        self.assertIn(hashlib.sha256(b"new intel").hexdigest(), text)
        self.assertNotIn(hashlib.sha256(b"stale").hexdigest(), text)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
