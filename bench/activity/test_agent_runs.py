# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/activity/test_agent_runs.py
# Responsibility:   Tests of bench/activity/agent_runs.py: the selection of the tasks, the files of a run and the collection of the measures.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of bench/activity/agent_runs.py on tasks and transcripts that the tests write."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import agent_runs as runs  # noqa: E402 - the modules sit next to this file

TASK = {
    "format": "nurt-bench-task/1", "domain": 1, "split": "public", "platform": "linux", "nl": "List the yaml files.",
    "fs_before": {"entries": [{"path": "a", "type": "dir"}, {"path": "a/b.yaml", "type": "file", "content_utf8": "x: 1\n"}]},
    "expect": {"answer": {"contains": ["a/b.yaml"]}}, "limits": {"steps": 15, "seconds": 120},
}


def write_tasks(directory, count, platform="linux", split="public"):
    """Write count tasks of the domain 1 in a tasks directory."""
    folder = Path(directory) / "01-search"
    folder.mkdir(parents=True, exist_ok=True)
    for number in range(count):
        task = dict(TASK, id=f"search-{number:03d}", platform=platform, split=split)
        (folder / f"search-{number:03d}.json").write_text(json.dumps(task), encoding="utf-8")


def write_transcript(path, calls):
    """Write a transcript with the calls (id, tool, input, result text, is_error)."""
    lines = []
    for identifier, tool, arguments, result, failed in calls:
        lines.append(json.dumps({"message": {"content": [{"type": "tool_use", "id": identifier, "name": tool, "input": arguments}]}}))
        lines.append(json.dumps({"message": {"content": [{"type": "tool_result", "tool_use_id": identifier, "is_error": failed, "content": result}]}}))
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


class PrepareTest(unittest.TestCase):
    def test_only_public_linux_tasks_are_taken_the_first_ones_of_a_domain(self):
        with tempfile.TemporaryDirectory() as directory:
            write_tasks(directory, 5)
            self.assertEqual([task["id"] for task in runs.selected_tasks(directory, 2)], ["search-000", "search-001"])
        with tempfile.TemporaryDirectory() as directory:
            write_tasks(directory, 2, platform="windows")
            self.assertEqual(runs.selected_tasks(directory, 3), [])

    def test_a_run_has_a_specification_with_the_profile_and_the_initial_tree(self):
        with tempfile.TemporaryDirectory() as tasks, tempfile.TemporaryDirectory() as out:
            write_tasks(tasks, 1)
            manifest = runs.prepare(out, ["bash", "nurt-0.1.5"], 1, tasks)
            self.assertEqual(len(manifest), 2)
            spec = json.loads((Path(out) / "nurt-0.1.5" / "search-000" / "spec.json").read_text(encoding="utf-8"))
            self.assertIn("Nurt tool, version 0.1.5", spec["prompt"])
            self.assertIn("List the yaml files.", spec["prompt"])
            self.assertTrue((Path(out) / "bash" / "search-000" / "root" / "a" / "b.yaml").is_file())
            self.assertIn("Bash tool", json.loads((Path(out) / "bash" / "search-000" / "spec.json").read_text(encoding="utf-8"))["prompt"])

    def test_a_fixture_a_binary_file_a_link_and_a_mode_are_written(self):
        snapshot = {"fixture": "web-logs", "overlay": [
            {"path": "bin.dat", "type": "file", "content_base64": "AAEC", "mode": "0600"},
            {"path": "link", "type": "symlink", "target": "bin.dat"},
        ]}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "root"
            runs.materialize(snapshot, root)
            self.assertTrue((root / "logs" / "app.log").stat().st_size > 0)
            self.assertEqual((root / "bin.dat").read_bytes(), b"\x00\x01\x02")
            self.assertEqual((root / "bin.dat").stat().st_mode & 0o777, 0o600)
            self.assertEqual((root / "link").readlink(), Path("bin.dat"))


class CollectTest(unittest.TestCase):
    def test_the_measures_come_from_the_transcript_of_the_session_of_the_run(self):
        with tempfile.TemporaryDirectory() as tasks, tempfile.TemporaryDirectory() as out, tempfile.TemporaryDirectory() as transcripts:
            write_tasks(tasks, 2)
            runs.prepare(out, ["bash", "nurt-0.1.10"], 1, tasks)
            write_transcript(Path(transcripts) / "abc123-x.jsonl", [("a", "mcp__Danaco__Bash", {"command": "ls | wc -l"}, "12", False), ("b", "mcp__Danaco__Bash", {"command": "false"}, "no", True)])
            write_transcript(Path(transcripts) / "def456-x.jsonl", [("a", "mcp__Danaco__Nurt", {"program": "list \".\""}, "xyz", False)])
            bash_run, nurt_run = Path(out) / "bash" / "search-000", Path(out) / "nurt-0.1.10" / "search-000"
            (bash_run / "session.txt").write_text("abc123\n", encoding="utf-8")
            (bash_run / "verdict.txt").write_text("pass\n", encoding="utf-8")
            (nurt_run / "session.txt").write_text("def456\n", encoding="utf-8")
            results = runs.collect(out, [transcripts])
            self.assertEqual(len(results), 2)
            bash = next(run for run in results if run["profile"] == "bash")
            self.assertEqual((bash["calls"], bash["chars"], bash["errors"], bash["shell_calls"], bash["completed"]), (2, 4, 1, 2, True))
            nurt = next(run for run in results if run["profile"] == "nurt-0.1.10")
            self.assertEqual((nurt["calls"], nurt["errors"], nurt["completed"], nurt["verdict"]), (1, 0, False, "unknown"))
            self.assertEqual(runs.profile_rows(results)[0][:3], ("bash", 1, 1))

    def test_a_run_without_a_session_is_not_collected(self):
        with tempfile.TemporaryDirectory() as tasks, tempfile.TemporaryDirectory() as out:
            write_tasks(tasks, 1)
            runs.prepare(out, ["bash"], 1, tasks)
            self.assertEqual(runs.collect(out, [out]), [])

    def test_the_command_line_refuses_an_unknown_profile_and_a_missing_option(self):
        for arguments in (["prepare", "--out", "x"], ["prepare", "--out", "x", "--profiles", "zsh"], ["other"]):
            with self.subTest(arguments=arguments):
                done = subprocess.run([sys.executable, "-I", str(HERE / "agent_runs.py"), *arguments], capture_output=True, text=True, check=False)
                self.assertEqual(done.returncode, 2)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
