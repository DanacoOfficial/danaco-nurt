# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/activity/test_activity_map.py
# Responsibility:   Tests of bench/activity/activity_map.py: the programs of shell commands, the shapes of the calls of Nurt and the report.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of bench/activity/activity_map.py on transcripts that the tests write."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import activity_map as activity  # noqa: E402 - the module sits next to this file


def transcript(path, calls):
    """Write a transcript with the calls (id, tool, input, result text)."""
    lines = []
    for identifier, tool, arguments, result in calls:
        lines.append(json.dumps({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": identifier, "name": tool, "input": arguments}]}}))
        lines.append(json.dumps({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": identifier, "content": [{"type": "text", "text": result}]}]}}))
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


class ProgramsTest(unittest.TestCase):
    def test_a_pipe_a_list_and_a_substitution_name_every_program(self):
        names = activity.shell_programs("cd /x && git status | grep -c M; echo $(wc -l < a)")
        self.assertEqual(names, ["git", "grep", "echo", "wc"])

    def test_the_text_of_a_quoted_string_and_of_a_heredoc_names_no_program(self):
        names = activity.shell_programs("grep 'a | b; rm -rf' f\npython3 - <<'EOF'\nimport os; os.remove('x') | y\nEOF\n")
        self.assertEqual(names, ["grep", "python (heredoc)"])

    def test_a_redirection_and_a_wrapper_are_not_programs(self):
        self.assertEqual(shell_names("timeout 60 cargo build 2>&1 | tail -3"), ["cargo", "tail"])
        self.assertEqual(shell_names("FOO=1 sudo env make"), ["make"])

    def test_python_with_the_option_c_is_a_program_of_its_own(self):
        self.assertEqual(shell_names("python3 -I -c 'print(1)'"), ["python -c"])

    def test_the_keywords_of_the_shell_are_not_programs(self):
        self.assertEqual(shell_names("if [ -f a ]; then cat a; fi; for x in 1; do ls; done"), ["cat", "ls"])


def shell_names(command):
    return activity.shell_programs(command)


class ShapesTest(unittest.TestCase):
    def test_a_program_of_nurt_that_runs_a_shell_command_is_a_shell_call_of_its_programs(self):
        shape, names = activity.classify("Nurt", {"program": 'run ["bash","-c","grep a f | sort | uniq -c"]'})
        self.assertEqual(shape, "nurt run shell")
        self.assertEqual(names, ["grep", "sort", "uniq"])

    def test_a_program_run_without_a_shell_is_named_by_its_program(self):
        shape, names = activity.classify("Nurt", {"program": 'run ["git","status","-sb"] cwd: "/x"'})
        self.assertEqual((shape, names), ("nurt run program", ["git"]))

    def test_a_command_of_nurt_and_the_other_tools(self):
        self.assertEqual(activity.classify("Nurt", {"program": 'read "/a" lines: 1..2'}), ("nurt command", []))
        self.assertEqual(activity.classify("Jobs", {}), ("tool Jobs", []))
        self.assertEqual(activity.classify("Bash", {"command": "ls | wc -l"}), ("shell tool Bash", ["ls", "wc"]))

    def test_the_commands_of_nurt_are_the_statements_and_the_stages_outside_strings(self):
        program = 'find "/x" glob: "*.rs"\n|> filter size > 1\n|> count\nwrite "/a" "if then"'
        self.assertEqual(activity.nurt_commands(program), ["find", "filter", "count", "write"])


class ReportTest(unittest.TestCase):
    def test_the_report_counts_calls_programs_and_characters(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "5f04dac1-test.jsonl"
            transcript(path, [
                ("a", "mcp__Danaco__Nurt", {"program": 'run ["bash","-c","grep x f | head -3"]'}, "12345"),
                ("b", "mcp__Danaco__Bash", {"command": "grep y f"}, "123"),
                ("c", "mcp__Danaco__Jobs", {"action": "output"}, "1"),
            ])
            counts = activity.analyse([path])
        self.assertEqual(counts["calls"], 3)
        self.assertEqual(counts["shell_calls"], 2)
        self.assertEqual(counts["errors"], 0)
        self.assertEqual(counts["program_calls"]["grep"], 2)
        self.assertEqual(counts["program_chars"]["grep"], 8)
        self.assertEqual(counts["shape_chars"]["tool Jobs"], 1)
        rows = activity.gap_rows(counts, 1.0)
        self.assertEqual(rows[0][0], "grep")
        self.assertEqual(rows[0][-2:], ("search", "exists"))

    def test_the_command_line_reads_a_session_by_its_prefix(self):
        with tempfile.TemporaryDirectory() as directory:
            transcript(Path(directory) / "aaaa-1.jsonl", [("a", "mcp__Danaco__Bash", {"command": "ls"}, "x")])
            transcript(Path(directory) / "bbbb-2.jsonl", [("a", "mcp__Danaco__Bash", {"command": "ls"}, "x"), ("b", "mcp__Danaco__Bash", {"command": "wc"}, "x")])
            done = subprocess.run(
                [sys.executable, "-I", str(HERE / "activity_map.py"), "--root", directory, "--session", "bbbb", "--format", "json"],
                capture_output=True, text=True, check=False,
            )
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(json.loads(done.stdout)["calls"], 2)

    def test_a_wrong_option_is_a_usage_error(self):
        done = subprocess.run([sys.executable, "-I", str(HERE / "activity_map.py"), "--format", "xml"], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 2)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
