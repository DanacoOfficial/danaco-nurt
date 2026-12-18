# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_release_command.py
# Responsibility:   Tests of tools/release/release.sh and tools/release/github-runs.sh: the arguments, the refusals before any change, the order of the steps, the notes and the choice and the result of the runs of GitHub Actions.
# Dependencies:     bash, git, jq
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/release.sh and tools/release/github-runs.sh.

The command is sourced for its functions; the refusals before any change run the command
itself. The GitHub CLI is replaced by a shell function, so no test reaches GitHub.
"""

import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "release" / "release.sh"
RUNS = support.PACKAGING.parent / "tools" / "release" / "github-runs.sh"
AFTER = support.PACKAGING.parent / "tools" / "release" / "after-publish.sh"

# Stand-in for the GitHub CLI: the run list holds only the run of an earlier attempt until the
# second poll after `workflow run`, then the new run 101 for the given commit. `run view` reports
# the run as complete with the conclusion of the file conclusion (success when it is missing).
GITHUB_CLI_STUB = r'''
dir="$1"; sha="$2"
sleep() { :; }
gh() {
  local filter="" data
  case "$1 $2" in
    "workflow run") touch "$dir/started" ;;
    "run list")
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
    "run rerun") echo "$3" > "$dir/rerun"; echo success > "$dir/conclusion" ;;
    "run view")
      while [ $# -gt 0 ]; do if [ "$1" = --json ]; then filter="$2"; fi; shift; done
      case "$filter" in
        url) echo "https://example.invalid/run" ;;
        status) echo completed ;;
        conclusion) cat "$dir/conclusion" 2>/dev/null || echo success ;;
      esac ;;
  esac
}
'''

# A changelog with the sections Unreleased, 0.1.10 and 0.1.9; \x23 is the number sign.
CHANGELOG = (
    "\x23 Changelog\n\n\x23# [Unreleased]\n\n\x23# [0.1.10] - 2026-12-11\n\n\x23## Changed\n\n- a change\n\n"
    "\x23# [0.1.9] - 2026-12-09\n\n- older\n"
)


@unittest.skipIf(shutil.which("bash") is None, "bash is not installed")
class ReleaseArgumentsTest(unittest.TestCase):
    def run_script(self, *arguments):
        return subprocess.run(["bash", str(SCRIPT), *arguments], capture_output=True, text=True, check=False)

    def test_the_scripts_are_valid_bash_and_the_command_is_executable(self):
        for script in (SCRIPT, RUNS):
            with self.subTest(script=script.name):
                done = subprocess.run(["bash", "-n", str(script)], capture_output=True, text=True, check=False)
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
        markers = (
            'release_step "preflight"',
            'release_step "version',
            'release_step "pull request into main"',
            'release_step "release check on GitHub"',
            'release_step "publish"',
        )
        order = [text.index(marker) for marker in markers]
        self.assertEqual(order, sorted(order))

    def test_nothing_is_published_without_the_option(self):
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertIn('if [ "$publish" -eq 1 ]; then', text)
        self.assertIn("nothing is published without --publish", text)

    def test_the_command_builds_linux_and_windows_here_and_macos_on_github(self):
        # The local build is build-release.sh with the signing configuration of the account;
        # the release check runs on GitHub and the command runs no test of its own.
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertIn('build-release.sh" "$1" "$2" --release --keep-output', text)
        self.assertIn('--release --preflight', text)
        for local in ("cargo ", "full-check.sh", "--codesign", "osslsigncode sign"):
            with self.subTest(local=local):
                self.assertNotIn(local, text)
        self.assertIn("github_dispatch release-prepare.yml", text)
        self.assertIn("github_start release.yml", text)
        self.assertIn("--pattern 'macos-archive-*'", text)

    def test_the_steps_after_the_publication_verify_the_signatures_and_sign_nothing(self):
        # The preflight of the release names osslsigncode as a program of the steps after
        # the publication; those steps only verify the Authenticode signatures.
        self.assertIn("osslsigncode", SCRIPT.read_text(encoding="utf-8"))
        text = AFTER.read_text(encoding="utf-8")
        self.assertIn("osslsigncode verify", text)
        for local in ("cargo ", "build-release.sh", "full-check.sh", "--detach-sign", "--codesign", "osslsigncode sign"):
            with self.subTest(local=local):
                self.assertNotIn(local, text)

    def test_the_preflight_refuses_a_release_branch_without_the_hotfixes_of_main(self):
        # A hotfix reaches main without a release; the release branch must contain main,
        # or the merge of the release would leave main different from the tag.
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertIn('merge-base --is-ancestor "$(release_remote_head main)" "$head"', text)
        self.assertIn("does not contain main (a hotfix)", text)


@unittest.skipIf(shutil.which("bash") is None or shutil.which("jq") is None, "bash or jq is not installed")
class ReleaseFunctionsTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)

    def call(self, body):
        script = f'. "{SCRIPT}"; {body}'
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=False)

    def with_stub(self, body, sha="abc123"):
        stub = self.dir / "stub.sh"
        stub.write_text(GITHUB_CLI_STUB, encoding="utf-8")
        return self.call(f'. "{stub}" "{self.dir}" "{sha}"; {body}')

    def test_the_notes_are_the_section_of_the_version_without_its_heading(self):
        done = self.call(f'root="{self.dir}"; release_notes 0.1.10')
        self.assertEqual(done.stdout, "")
        (self.dir / "CHANGELOG.md").write_text(CHANGELOG, encoding="utf-8")
        done = self.call(f'root="{self.dir}"; release_notes 0.1.10')
        self.assertEqual(done.stdout, "\n\x23## Changed\n\n- a change\n\n")

    def test_the_publication_needs_the_status_nurt_release_check_with_the_state_success(self):
        override = 'release_head() { echo abc123; }; release_status_state() { echo "$STATE"; }; '
        passing = self.call(f'{override} STATE=success release_require_status; echo done')
        self.assertEqual(passing.returncode, 0, passing.stderr)
        self.assertIn("done", passing.stdout)
        for state in ("failure", "pending", "missing"):
            with self.subTest(state=state):
                failing = self.call(f'{override} STATE={state} release_require_status; echo done')
                self.assertEqual(failing.returncode, 1)
                self.assertIn(f"has the status nurt/release-check {state}, not success", failing.stderr)
                self.assertNotIn("done", failing.stdout)

    def test_the_publication_checks_tags_builds_publishes_and_merges_in_this_order(self):
        text = SCRIPT.read_text(encoding="utf-8")
        publish = text[text.index("release_publish() {"):]
        order = [
            publish.index("release_require_status"),
            publish.index('release_tag "$version"'),
            publish.index("github_start release.yml"),
            publish.index("release_build_local"),
            publish.index('github_follow "$macos_run"'),
            publish.index("release_add_macos_archives"),
            publish.index("release_sign_checksums"),
            publish.index("release_upload_draft"),
            publish.index("--draft=false"),
            publish.index('gh pr merge "$branch"'),
            publish.index("release_verify_published"),
        ]
        self.assertEqual(order, sorted(order))

    def test_a_workflow_that_github_does_not_know_is_missing(self):
        failing = self.call('gh() { printf %s "{\"message\":\"Not Found\"}"; return 1; }; release_workflow_state o/r release-check.yml')
        self.assertEqual(failing.stdout, "missing\n")
        active = self.call('gh() { echo active; }; release_workflow_state o/r release.yml')
        self.assertEqual(active.stdout, "active\n")

    def test_the_run_that_is_followed_is_the_run_that_the_call_started(self):
        """The run of an earlier attempt, still the newest while the new run is not registered, is never taken."""
        done = self.with_stub('github_dispatch release.yml v0.1.10 abc123 -f version=0.1.10; echo "run=$github_run_id"')
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("run=101", done.stdout)
        self.assertEqual((self.dir / "watched").read_text().strip(), "101")

    def test_the_start_of_a_run_does_not_wait_for_its_end(self):
        done = self.with_stub('github_start release.yml v0.1.10 abc123 -f version=0.1.10; echo "run=$github_run_id"')
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("run=101", done.stdout)
        self.assertFalse((self.dir / "watched").exists())

    def test_the_macos_archives_join_the_archives_and_checksums_txt(self):
        out = self.dir / "out"
        macos = self.dir / "macos"
        out.mkdir()
        for name in ("nurt-0.1.10-x86_64-unknown-linux-gnu.tar.gz", "nurt-0.1.10-x86_64-pc-windows-msvc.zip"):
            (out / name).write_text(name, encoding="utf-8")
        (out / "checksums.txt").write_text("old\n", encoding="utf-8")
        names = []
        for target in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
            artifact = macos / f"macos-archive-{target}"
            artifact.mkdir(parents=True)
            for kind in ("nurt", "nurt-lib"):
                name = f"{kind}-0.1.10-{target}.tar.gz"
                (artifact / name).write_text(name, encoding="utf-8")
                names.append(name)
        done = self.call(f'release_add_macos_archives "{out}" "{macos}"; echo returned=$?')
        self.assertIn("returned=0", done.stdout, done.stderr)
        listed = [line.split("  ", 1)[1] for line in (out / "checksums.txt").read_text(encoding="utf-8").splitlines()]
        self.assertEqual(listed, sorted(listed))
        self.assertEqual(len(listed), 6)
        for name in names:
            self.assertIn(name, listed)

    def test_a_missing_macos_archive_stops_the_publication(self):
        out = self.dir / "out"
        artifact = self.dir / "macos" / "macos-archive-x86_64-apple-darwin"
        out.mkdir()
        artifact.mkdir(parents=True)
        (artifact / "nurt-0.1.10-x86_64-apple-darwin.tar.gz").write_text("x", encoding="utf-8")
        done = self.call(f'release_add_macos_archives "{out}" "{self.dir / "macos"}"; echo returned=$?')
        self.assertEqual(done.returncode, 1)
        self.assertIn("gave 1 macOS archives, not 4", done.stderr)

    def test_a_failed_run_fails_the_dispatch(self):
        (self.dir / "conclusion").write_text("failure\n", encoding="utf-8")
        done = self.with_stub("if github_dispatch release.yml v0.1.10 abc123 -f version=0.1.10; then echo returned=0; else echo returned=1; fi")
        self.assertIn("returned=1", done.stdout)

    def test_the_release_check_is_started_on_request_once_for_the_head(self):
        """An open pull request into main does not matter: the check is started on request on the branch."""
        override = (
            'github_release_pull_request() { echo 42; }; '
            f'github_status_state() {{ if [ -e "{self.dir}/started" ]; then echo success; else echo failure; fi; }}; '
        )
        done = self.with_stub(f"{override} github_release_check release-0.1.10 abc123; echo returned=$?")
        self.assertIn("returned=0", done.stdout, done.stderr)
        self.assertTrue((self.dir / "started").exists())
        self.assertEqual((self.dir / "watched").read_text().strip(), "101")
        self.assertFalse((self.dir / "rerun").exists())

    def test_a_release_check_of_the_head_in_progress_is_followed_and_not_started_again(self):
        body = (
            'github_latest_run() { echo 77; }; '
            'gh() { case "$*" in *"workflow run"*) touch "$DIR/started" ;; *status*) echo in_progress ;; esac; }; '
            'github_follow() { echo "$1" > "$DIR/followed"; }; '
            'github_status_state() { echo pending; }; '
            'if github_release_check release-0.1.10 abc123; then echo returned=0; else echo returned=1; fi'
        )
        done = self.call(f'DIR="{self.dir}"; {body}')
        self.assertIn("returned=1", done.stdout, done.stderr)
        self.assertEqual((self.dir / "followed").read_text().strip(), "77")
        self.assertFalse((self.dir / "started").exists())

    def test_the_release_command_checks_the_readiness_before_the_pull_request_and_the_check(self):
        text = SCRIPT.read_text(encoding="utf-8")
        main = text[text.index("release_main() {"):]
        order = [
            main.index('release_prepare_version "$old"'),
            main.index('release_ready "$version"'),
            main.index('release_open_pull_request "$version"'),
            main.index('release_check "$version"'),
        ]
        self.assertEqual(order, sorted(order))

    def test_an_open_pull_request_into_the_release_branch_stops_the_readiness(self):
        body = (
            'gh() { echo "#7"; }; '
            'release_ready 0.1.10; echo returned=$?'
        )
        done = self.call(f'root="{self.dir}"; {body}')
        self.assertEqual(done.returncode, 1)
        self.assertIn("the pull requests #7 into release-0.1.10 are open", done.stderr)
        self.assertNotIn("returned=", done.stdout)

    def test_a_passed_check_is_not_run_again(self):
        override = 'github_status_state() { echo success; }; '
        done = self.with_stub(f"{override} github_release_check release-0.1.10 abc123; echo returned=$?")
        self.assertIn("returned=0", done.stdout)
        self.assertFalse((self.dir / "started").exists())
        self.assertFalse((self.dir / "rerun").exists())


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
