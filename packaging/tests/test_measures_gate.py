# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_measures_gate.py
# Responsibility:   Tests of tools/release/measures_gate.py: the measures of both kinds of reports, the pairing of the files and the exit codes.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/measures_gate.py."""

import json
import subprocess
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "release" / "measures_gate.py"


def replacement(native=90, run=0, requires_shell=10, nurt_calls=40, nurt_chars=900, permille=600, more=0, whole=10, scripts=10):
    return {
        "format": "shell-replacement/1", "nurt_version": "nurt 0",
        "m1": {"total": {"unique": {}, "weighted": {"native": native, "run": run, "needs_base": 0, "requires_shell": requires_shell, "rejected": 0}}},
        "m2": {"total": {"nurt_calls": nurt_calls, "nurt_chars": nurt_chars}, "chars_permille": permille, "tasks_with_more_calls": more},
        "m3": {"groups": {"repository": {"scripts": scripts, "whole": whole}}},
    }


def session(calls=20, chars=5000, errors=0, repeats=1, condition="nurt"):
    return {"scenario": "s", "condition": condition, "steps": [], "totals": {"calls": calls, "chars": chars, "seconds": 9.0, "errors": errors, "repeats": repeats, "disk": 7}}


class GateTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)

    def write(self, name, report):
        path = self.dir / name
        path.write_text(json.dumps(report), encoding="utf-8")
        return str(path)

    def gate(self, *arguments):
        return subprocess.run(["python3", "-I", str(SCRIPT), *arguments], capture_output=True, text=True, check=False)

    def test_equal_and_better_reports_pass(self):
        before = self.write("shell-0.1.9.json", replacement())
        same = self.write("shell-0.1.10.json", replacement())
        self.assertEqual(self.gate(before, same).returncode, 0)
        better = self.write("better.json", replacement(native=95, requires_shell=5, nurt_calls=30, whole=10))
        done = self.gate(before, better)
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("better", done.stdout)

    def test_every_measure_that_is_worse_fails_and_is_named(self):
        before = self.write("a.json", replacement())
        for change, name in (
            ({"native": 80, "requires_shell": 20}, "M1"), ({"nurt_calls": 41}, "M2 calls"), ({"nurt_chars": 901}, "M2 characters of Nurt:"),
            ({"permille": 601}, "against bash"), ({"more": 1}, "more calls"), ({"whole": 9}, "M3 repository"),
        ):
            with self.subTest(name=name):
                done = self.gate(before, self.write("b.json", replacement(**change)))
                self.assertEqual(done.returncode, 1)
                self.assertIn("WORSE", done.stdout)
                self.assertIn(name, done.stdout)

    def test_the_measures_of_a_session_compare_calls_characters_errors_and_repeats_but_not_the_time(self):
        before = self.write("a.json", session())
        slower = session()
        slower["totals"]["seconds"] = 99.0
        slower["totals"]["disk"] = 9999
        self.assertEqual(self.gate(before, self.write("b.json", slower)).returncode, 0)
        for key, value in (("calls", 21), ("chars", 5001), ("errors", 1), ("repeats", 2)):
            with self.subTest(key=key):
                worse = session()
                worse["totals"][key] = value
                self.assertEqual(self.gate(before, self.write("c.json", worse)).returncode, 1)

    def test_a_directory_pairs_the_files_by_name_and_a_missing_current_file_fails(self):
        self.write("shell-replacement-0.1.9.json", replacement())
        self.write("shell-replacement-0.1.10.json", replacement())
        self.write("session-s-nurt-0.1.9.json", session())
        done = self.gate("--directory", str(self.dir), "--previous", "0.1.9", "--current", "0.1.10")
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("session-s-nurt-0.1.9.json has no report of the current version", done.stdout)
        self.write("session-s-nurt-0.1.10.json", session())
        self.assertEqual(self.gate("--directory", str(self.dir), "--previous", "0.1.9", "--current", "0.1.10").returncode, 0)

    def test_a_new_measure_without_a_previous_report_passes(self):
        self.write("session-new-0.1.10.json", session())
        done = self.gate("--directory", str(self.dir), "--previous", "0.1.9", "--current", "0.1.10")
        self.assertEqual(done.returncode, 0)
        self.assertIn("no measures to compare", done.stdout)

    def test_a_wrong_call_is_a_usage_error(self):
        self.assertEqual(self.gate("only-one-file").returncode, 2)
        self.assertEqual(self.gate(self.write("x.json", {"other": 1}), self.write("y.json", {"other": 1})).returncode, 2)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
