# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/sessions/test_session_bench.py
# Responsibility:   Tests of the benchmark of long sessions: the project of the fixture, the form of the scenarios and the measures of a run on a scenario of the test.
# Dependencies:     git
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of bench/sessions: the fixture, the scenarios and the measures. No shipped scenario runs here."""

import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import fixture  # noqa: E402 - the modules sit next to this file
import session_bench as bench  # noqa: E402


class FixtureTest(unittest.TestCase):
    def test_the_project_has_four_packages_a_history_and_one_failing_test(self):
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory) / "work"
            fixture.build(work)
            self.assertEqual(len(list((work / "src").glob("*/mod_*.py"))), 24)
            branches = subprocess.run(["git", "branch"], cwd=work, capture_output=True, text=True, check=True).stdout
            self.assertIn("feature", branches)
            self.assertEqual(len(list((work / "build").iterdir())), 40)
            done = subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", "tests"], cwd=work, capture_output=True, text=True, check=False)
            self.assertEqual(done.returncode, 1)
            self.assertIn("test_07", done.stderr)

    def test_a_directory_that_is_not_empty_is_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            (Path(directory) / "x").write_text("x", encoding="utf-8")
            with self.assertRaises(ValueError):
                fixture.build(directory)


class ScenarioTest(unittest.TestCase):
    def test_every_shipped_scenario_is_well_formed_and_has_valid_bash(self):
        paths = bench.scenario_paths()
        self.assertGreaterEqual(len(paths), 2)
        for path in paths:
            with self.subTest(scenario=path.name):
                data = bench.load_scenario(path)
                self.assertEqual(bench.form_problems(data), [])
                self.assertEqual(bench.bash_problems(data), [])

    def test_a_scenario_with_a_wrong_form_is_reported(self):
        data = {"schema": "x", "steps": [{"id": "a", "phase": "p", "intent": "i", "bash": ["ls {dir}"], "nurt": []}, {"id": "a", "phase": "p", "intent": "i", "bash": ["ls"], "nurt": ["list"]}]}
        text = " ".join(bench.form_problems(data))
        self.assertIn("the schema is not", text)
        self.assertIn("the identifier is used twice", text)
        self.assertIn("the field nurt is missing", text)
        self.assertIn("a bash command holds a placeholder other than {work}", text)

    def test_the_shipped_scenarios_have_a_long_chain_of_steps_in_phases(self):
        data = bench.load_scenario(HERE / "scenarios" / "change-and-release.json")
        self.assertGreaterEqual(len(data["steps"]), 20)
        phases = {step["phase"] for step in data["steps"]}
        self.assertTrue({"recognition", "tests", "change", "commit", "comparison", "cleanup"} <= phases)


class MeasureTest(unittest.TestCase):
    def fake_nurt(self, directory):
        script = Path(directory) / "fake-nurt"
        script.write_text("#!/bin/bash\necho \"nurt $*\"\n[ \"$1\" != fail ]\n", encoding="utf-8")
        script.chmod(script.stat().st_mode | stat.S_IXUSR)
        return str(script)

    def scenario(self):
        return {
            "name": "test", "steps": [
                {"id": "t1", "phase": "one", "intent": "i", "bash": ["echo abc"], "nurt": ["list"]},
                {"id": "t2", "phase": "one", "intent": "i", "bash": ["echo abc", "false"], "nurt": ["list", "fail"]},
                {"id": "t3", "phase": "two", "intent": "i", "bash": ["touch {work}/new-file && echo ok"], "nurt": ["list"], "expect_failure": False},
                {"id": "t4", "phase": "two", "intent": "i", "bash": ["false"], "nurt": ["fail"], "expect_failure": True},
            ],
        }

    def test_the_bash_run_counts_calls_characters_errors_and_repeats(self):
        result = bench.run_scenario(self.scenario(), "bash", None)
        totals = result["totals"]
        self.assertEqual(totals["calls"], 5)
        self.assertEqual(totals["chars"], len("abc\n") * 2 + len("ok\n"))
        self.assertEqual(totals["errors"], 1)
        self.assertEqual(totals["repeats"], 2)
        self.assertEqual([step["id"] for step in result["steps"]], ["t1", "t2", "t3", "t4"])

    def test_a_command_over_the_time_limit_counts_as_an_error(self):
        original = bench.TIMEOUT_SECONDS
        bench.TIMEOUT_SECONDS = 0.2
        try:
            data = {"name": "slow", "steps": [{"id": "s1", "phase": "one", "intent": "i", "bash": ["sleep 5"], "nurt": ["list"]}]}
            result = bench.run_scenario(data, "bash", None)
        finally:
            bench.TIMEOUT_SECONDS = original
        self.assertEqual(result["totals"]["errors"], 1)
        self.assertEqual(result["totals"]["calls"], 1)

    def test_the_nurt_run_uses_the_executable_and_the_disk_growth_is_counted(self):
        with tempfile.TemporaryDirectory() as directory:
            result = bench.run_scenario(self.scenario(), "nurt", self.fake_nurt(directory))
        self.assertEqual(result["totals"]["calls"], 5)
        self.assertEqual(result["totals"]["errors"], 1)
        bash = bench.run_scenario(self.scenario(), "bash", None)
        self.assertEqual(bash["totals"]["disk"], 0)

    def test_the_comparison_shows_the_ratio_to_the_first_run(self):
        first = {"scenario": "s", "condition": "bash", "steps": [{"phase": "p", "calls": 10, "chars": 1000}], "totals": {"calls": 10, "chars": 1000, "seconds": 2.0, "errors": 1, "repeats": 0, "disk": 5}}
        second = {"scenario": "s", "condition": "nurt", "steps": [{"phase": "p", "calls": 6, "chars": 500}], "totals": {"calls": 6, "chars": 500, "seconds": 1.0, "errors": 0, "repeats": 0, "disk": 5}}
        text = bench.compare([first, second])
        self.assertIn("| s | nurt | 6 | 0.60 | 500 | 0.50 |", text)
        self.assertIn("### s, nurt: phases", text)

    def test_the_goal_needs_40_percent_fewer_calls_and_fewer_characters(self):
        def run(condition, calls, chars):
            return {"scenario": "s", "condition": condition, "steps": [], "totals": {"calls": calls, "chars": chars, "seconds": 0.0, "errors": 0, "repeats": 0, "disk": 0}}

        met, text = bench.goal_verdict(run("bash", 50, 1000), run("nurt", 30, 900), 40)
        self.assertTrue(met)
        self.assertIn("calls 50 -> 30 (40% fewer, goal 40%): met", text)
        missed, text = bench.goal_verdict(run("bash", 50, 1000), run("nurt", 31, 900), 40)
        self.assertFalse(missed)
        self.assertIn("MISSED", text)
        longer, text = bench.goal_verdict(run("bash", 50, 1000), run("nurt", 20, 1000), 40)
        self.assertFalse(longer)
        self.assertIn("NOT FEWER", text)

    def test_the_command_line_lists_and_refuses_a_missing_command(self):
        done = subprocess.run([sys.executable, "-I", str(HERE / "session_bench.py"), "list"], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("change-and-release: 22 steps", done.stdout)
        done = subprocess.run([sys.executable, "-I", str(HERE / "session_bench.py")], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 2)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
