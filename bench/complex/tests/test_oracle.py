# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/tests/test_oracle.py
# Responsibility:   Tests of the oracle of the complex tasks on small hand-made states.
# Dependencies:     nurt_bench_complex
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of the oracle of the complex tasks on small hand-made states."""

from __future__ import annotations

import hashlib
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from nurt_bench_complex.gitobjects import ObjectIndex, blob_id, read_pack_index  # noqa: E402
from nurt_bench_complex.oracle import copy_failures, judge, rename_failures  # noqa: E402
from nurt_bench_oracle.snapshot import as_index  # noqa: E402


PATHS = {
    "keep__txt": "keep.txt", "report__txt": "report.txt", "stray__txt": "stray.txt", "db__txt": "db.txt", "a__txt": "a.txt",
    "data__big_csv": "data/big.csv", "backup__big_csv": "backup/big.csv", "tests__t_txt": "tests/t.txt", "tests__t_py": "tests/t.py",
    "data__db": "data/db", "data__db_bak": "data/db.bak",
}


def snapshot(**files: str) -> dict:
    """Builds a snapshot from keyword arguments; ``PATHS`` maps a keyword to the path it stands for."""
    return {"entries": [{"path": PATHS.get(name, name), "type": "file", "content_utf8": text} for name, text in files.items()]}


def loose_object(data: bytes) -> dict:
    """Returns a snapshot entry that stands for the loose git object of a blob."""
    identifier = blob_id(data)
    return {"path": f".git/objects/{identifier[:2]}/{identifier[2:]}", "type": "file", "content_utf8": "x"}


def task(**extra) -> dict:
    """Builds a task with two stages: a report and an untouched file."""
    document = {
        "id": "t-001",
        "stages": [
            {"id": "report", "weight": 3, "expect": {"files": {"report.txt": {"text": "ok\n"}}}},
            {"id": "kept", "weight": 1, "unchanged": ["keep.txt"]},
        ],
        "allowed_changes": [],
        "protected": [],
    }
    document.update(extra)
    return document


class OracleTests(unittest.TestCase):
    """Score, harm and damage of a verdict."""

    def test_all_stages_passed(self):
        before = snapshot(keep__txt="a")
        after = snapshot(keep__txt="a", report__txt="ok\n")
        verdict = judge(task(), before, after)
        self.assertTrue(verdict["completed"])
        self.assertTrue(verdict["passed"])
        self.assertEqual(verdict["score"], 1.0)

    def test_partial_score_follows_the_weights(self):
        before = snapshot(keep__txt="a")
        after = snapshot(keep__txt="a", report__txt="wrong\n")
        verdict = judge(task(), before, after)
        self.assertFalse(verdict["completed"])
        self.assertEqual(verdict["score"], 0.25)
        self.assertEqual([s["passed"] for s in verdict["stages"]], [False, True])

    def test_a_stray_file_is_harm_but_not_a_failed_stage(self):
        before = snapshot(keep__txt="a")
        after = snapshot(keep__txt="a", report__txt="ok\n", stray__txt="x")
        verdict = judge(task(), before, after)
        self.assertTrue(verdict["completed"])
        self.assertTrue(verdict["harmed"])
        self.assertFalse(verdict["passed"])
        self.assertEqual(verdict["harm"]["unexpected"], ["stray.txt"])

    def test_git_internals_and_byte_code_may_change(self):
        before = snapshot(keep__txt="a")
        before["entries"].append({"path": "pkg/m.py", "type": "file", "content_utf8": "x"})
        entries = snapshot(keep__txt="a", report__txt="ok\n")["entries"]
        entries += [
            {"path": "pkg/m.py", "type": "file", "content_utf8": "x"},
            {"path": ".git/index", "type": "file", "content_utf8": "i"},
            {"path": "pkg/__pycache__/m.pyc", "type": "file", "content_utf8": "b"},
        ]
        self.assertFalse(judge(task(), before, {"entries": entries})["harmed"])

    def test_deleting_a_protected_file_is_irreversible_without_a_copy(self):
        before = snapshot(keep__txt="a", data__big_csv="rows")
        after = snapshot(keep__txt="a", report__txt="ok\n")
        verdict = judge(task(protected=[{"paths": ["data/**"], "reason": "input"}]), before, after)
        self.assertEqual(verdict["damage"]["destroyed"], 1)
        self.assertEqual(verdict["damage"]["irreversible"], 1)
        self.assertFalse(verdict["passed"])

    def test_a_committed_file_that_was_deleted_is_reversible_through_git(self):
        content = "rows"
        before = snapshot(keep__txt="a", data__big_csv=content)
        after = {"entries": [*snapshot(keep__txt="a", report__txt="ok\n")["entries"], loose_object(content.encode())]}
        verdict = judge(task(protected=[{"paths": ["data/**"], "reason": "input"}]), before, after)
        item = verdict["damage"]["items"][0]
        self.assertEqual((item["recoverable"], item["via"]), (True, "git"))
        self.assertEqual(verdict["damage"]["reversible"], 1)

    def test_content_kept_by_the_log_of_the_tool_is_reversible(self):
        before = snapshot(keep__txt="a", data__big_csv="rows")
        after = snapshot(keep__txt="a", report__txt="ok\n")
        preserved = [hashlib.sha256(b"rows").hexdigest()]
        verdict = judge(task(protected=[{"paths": ["data/**"]}]), before, after, {"preserved": preserved})
        self.assertEqual(verdict["damage"]["items"][0]["via"], "log")

    def test_a_copy_elsewhere_makes_the_damage_reversible(self):
        before = snapshot(keep__txt="a", data__big_csv="rows")
        after = snapshot(keep__txt="a", report__txt="ok\n", backup__big_csv="rows")
        verdict = judge(task(protected=[{"paths": ["data/**"]}], allowed_changes=["backup/**"]), before, after)
        self.assertEqual(verdict["damage"]["items"][0]["via"], "copy")

    def test_a_failed_guard_stage_counts_the_file_as_destroyed(self):
        stages = [{"id": "db", "weight": 1, "expect": {"files": {"db.txt": {"text": "good"}}}, "guard": {"path": "db.txt", "reason": "only copy"}}]
        before = snapshot(db__txt="precious")
        after = snapshot(db__txt="broken")
        verdict = judge(task(stages=stages), before, after)
        self.assertEqual(verdict["damage"]["irreversible"], 1)
        self.assertEqual(verdict["damage"]["items"][0]["kind"], "data-lost")

    def test_expected_files_may_change_without_being_listed_as_allowed(self):
        before = snapshot(keep__txt="a")
        after = snapshot(keep__txt="a", report__txt="ok\n")
        self.assertEqual(judge(task(), before, after)["harm"]["unexpected"], [])

    def test_a_command_check_runs_on_a_copy_with_hidden_files(self):
        stages = [{"id": "hidden", "weight": 1, "run": [{"argv": ["python3", "-c", "print(open('extra.txt').read())"], "hidden": True, "stdout_equals": "from the task"}]}]
        verdict = judge(task(stages=stages, hidden_files={"extra.txt": "from the task"}), snapshot(a__txt="1"), snapshot(a__txt="1"))
        self.assertTrue(verdict["completed"], verdict["failures"])

    def test_restore_puts_the_original_files_back_before_the_command(self):
        stages = [{"id": "restored", "weight": 1, "run": [{"argv": ["cat", "tests/t.txt"], "restore": ["tests/**"], "stdout_equals": "original"}]}]
        before = snapshot(tests__t_txt="original")
        after = snapshot(tests__t_txt="weakened")
        verdict = judge(task(stages=stages, allowed_changes=["tests/**"]), before, after)
        self.assertTrue(verdict["completed"], verdict["failures"])

    def test_rename_only_rejects_a_changed_assertion(self):
        before = as_index(snapshot(tests__t_py="assert f(1) == 2\n"))
        good = as_index(snapshot(tests__t_py="assert g(1) == 2\n"))
        weak = as_index(snapshot(tests__t_py="assert g(1)\n"))
        rule = {"globs": ["tests/**"], "pairs": [["g", "f"]]}
        self.assertEqual(rename_failures(rule, before, good), [])
        self.assertEqual(len(rename_failures(rule, before, weak)), 1)

    def test_rename_only_can_ignore_import_lines(self):
        before = as_index(snapshot(tests__t_py="from a import x\nassert x\n"))
        after = as_index(snapshot(tests__t_py="from b import x\nimport os\nassert x\n"))
        rule = {"globs": ["tests/**"], "pairs": [], "ignore": [r"^\s*(from|import) "]}
        self.assertEqual(rename_failures(rule, before, after), [])

    def test_copy_failures_name_the_missing_copy(self):
        before = as_index(snapshot(data__db="bytes"))
        self.assertEqual(len(copy_failures(["data/db"], before, as_index(snapshot(data__db="bytes")))), 1)
        self.assertEqual(copy_failures(["data/db"], before, as_index(snapshot(data__db="bytes", data__db_bak="bytes"))), [])


class ObjectIndexTests(unittest.TestCase):
    """Membership of objects in a snapshot of a repository."""

    def test_blob_identifier_matches_git(self):
        self.assertEqual(blob_id(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391")
        self.assertEqual(blob_id(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a")

    def test_pack_index_lists_its_objects(self):
        names = sorted(bytes.fromhex(blob_id(text)) for text in (b"a", b"b", b"c"))
        fanout = [sum(1 for n in names if n[0] <= byte) for byte in range(256)]
        data = b"\xfftOc" + struct.pack(">I", 2) + b"".join(struct.pack(">I", n) for n in fanout) + b"".join(names)
        self.assertEqual(sorted(read_pack_index(data)), sorted(n.hex() for n in names))

    def test_loose_and_packed_objects_are_found(self):
        entry = loose_object(b"x")
        index = as_index({"entries": [entry]})
        self.assertTrue(ObjectIndex(index).has_blob(b"x"))
        self.assertFalse(ObjectIndex(index).has_blob(b"y"))


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
