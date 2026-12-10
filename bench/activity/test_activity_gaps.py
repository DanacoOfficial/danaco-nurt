# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/activity/test_activity_gaps.py
# Responsibility:   Tests of bench/activity/activity_gaps.py: the activities, the pipelines, the names that are written and the document.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of bench/activity/activity_gaps.py on transcripts that the tests write."""

import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import activity_gaps as gaps  # noqa: E402 - the module sits next to this file


def transcript(path, calls):
    """Write a transcript with the calls (id, tool, input, result text)."""
    lines = []
    for identifier, tool, arguments, result in calls:
        lines.append(json.dumps({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": identifier, "name": tool, "input": arguments}]}}))
        lines.append(json.dumps({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": identifier, "content": [{"type": "text", "text": result}]}]}}))
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


class ActivitiesTest(unittest.TestCase):
    def test_a_build_cut_by_a_pipe_and_an_edit_in_place_are_found(self):
        command = "cargo test 2>&1 | grep FAILED | tail -3; sed -i 's/a/b/' f.rs"
        found = gaps.activities_of(gaps.clean(command), gaps.pipelines(command))
        self.assertEqual(found, {"output of a build or a test cut by a pipe", "in-place edit with sed or perl"})

    def test_a_rename_over_a_list_of_files_is_a_gap(self):
        command = "grep -rl oldName src | xargs sed -i 's/\\boldName\\b/newName/g'"
        found = gaps.activities_of(gaps.clean(command), gaps.pipelines(command))
        self.assertIn("rename over a list of files with sed or perl", found)

    def test_a_comparison_of_two_texts_and_an_awk_are_found(self):
        command = "diff <(git show HEAD:a.rs) a.rs; awk '{s+=$1} END {print s}' n"
        found = gaps.activities_of(gaps.clean(command), gaps.pipelines(command))
        self.assertEqual(found, {"comparison of two texts or of a file before and after", "count or sum with awk"})

    def test_the_literals_of_a_text_compared_before_and_after_a_change_are_a_gap(self):
        command = "git diff HEAD~1 -- a.rs | grep '^[-+].*\"'"
        found = gaps.activities_of(gaps.clean(command), gaps.pipelines(command))
        self.assertIn("comparison of the literals of a text before and after a change", found)
        self.assertEqual(gaps.gap_rows(gaps.measure([]), 0.0), [])

    def test_the_purpose_of_a_script_of_python_is_told_by_its_words(self):
        command = "python3 - <<'EOF'\nimport json\nprint(sum(x for x in json.load(open('a'))))\nEOF"
        self.assertEqual(gaps.purposes_of(command), {"JSON", "sums and statistics", "read or write a file"})
        self.assertEqual(gaps.purposes_of("ls | wc -l"), set())


class NamesTest(unittest.TestCase):
    def test_a_private_name_of_a_program_is_written_as_other(self):
        self.assertEqual(gaps.label("grep"), "grep")
        self.assertEqual(gaps.label("build-secret-token.sh"), "other")

    def test_a_pipeline_lists_the_programs_of_one_chain(self):
        self.assertEqual(gaps.pipelines("cd x && git log | head -5; ls"), [["git", "head"], ["ls"]])


class DocumentTest(unittest.TestCase):
    def test_the_document_counts_the_programs_of_run_and_of_the_shell_and_writes_no_command(self):
        with tempfile.TemporaryDirectory() as directory:
            calls = [
                ("1", "Bash", {"command": "cargo build 2>&1 | tail -5 # token-abc123"}, "x" * 10),
                ("2", "Nurt", {"program": 'run ["cargo","test"] cwd: "/home/someone/secret"'}, "y" * 20),
                ("3", "Nurt", {"program": 'run ["bash","-c","grep a f | sort"]'}, "z" * 5),
            ]
            transcript(Path(directory) / "s.jsonl", calls)
            totals = gaps.measure(gaps.MAP.transcript_paths([directory], None))
            text = gaps.render(totals, 0.0)
        self.assertEqual((totals["calls"], totals["external"]), (3, 3))
        self.assertIn("| cargo | 1 | 1 | 66.7 | 30 |", text)
        self.assertIn("| grep | 1 | 0 |", text)
        for private in ("token-abc123", "someone", "secret"):
            self.assertNotIn(private, text)

    def test_the_document_has_the_header_the_named_causes_and_the_footer(self):
        text = gaps.document(gaps.measure([]), 1.0, "2026-12-10")
        self.assertIn("<!-- Version:          0.1.10, 2026-12-10 -->", text)
        self.assertIn("## Causes that Danaco Official named", text)
        self.assertTrue(text.rstrip().endswith("<!-- Support: support@danaco-group.pl -->"))

    def test_the_document_needs_a_date(self):
        with self.assertRaises(gaps.MAP.UsageError):
            gaps.parse_arguments(["--root", "x", "--document"])
        self.assertEqual(gaps.parse_arguments(["--root", "x", "--document", "--date", "2026-12-10"]), (["x"], 1.0, "2026-12-10"))


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
