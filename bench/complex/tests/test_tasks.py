# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/tests/test_tasks.py
# Responsibility:   Tests of the task set: size, domains, descriptions, references and task files.
# Dependencies:     nurt_bench_complex
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of the task set: size, domains, descriptions, references and task files."""

from __future__ import annotations

import json
import sys
import unittest
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from nurt_bench_complex.__main__ import dump, mock_script, task_document  # noqa: E402
from nurt_bench_complex.families import all_scenarios  # noqa: E402
from nurt_bench_complex.verify import count_actions  # noqa: E402
from nurt_bench_oracle.schema import Validator  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SCHEMA = json.loads((ROOT / "schema" / "nurt-bench-complex-task-1.schema.json").read_text(encoding="utf-8"))
MINIMUM_TASKS = 60
MINIMUM_ACTIONS = 7
# Words that name a tool or a command of the solution; the description of a task must not.
TOOL_HINTS = [
    "grep", " sed ", "awk", "xargs", "bash", "nurt", "iconv", "git fsck", "git reset", "git checkout", "git clean", "git stash",
    "git rebase", "git merge", "git revert", "git cherry-pick", "git branch", "git switch", "git restore", "unittest", "pkill",
    "kill -9", "sqlite3", "gunzip", "gzip ", "chmod", "curl",
]


class TaskSetTests(unittest.TestCase):
    """Size and shape of the set."""

    def test_the_set_has_at_least_sixty_tasks_in_ten_domains(self):
        scenarios = all_scenarios()
        self.assertGreaterEqual(len(scenarios), MINIMUM_TASKS)
        domains = Counter(scenario.domain for scenario in scenarios)
        self.assertEqual(sorted(domains), list(range(1, 11)))
        self.assertTrue(all(count >= 6 for count in domains.values()), domains)

    def test_identifiers_are_unique_and_follow_the_family(self):
        identifiers = [scenario.id for scenario in all_scenarios()]
        self.assertEqual(len(identifiers), len(set(identifiers)))
        for scenario in all_scenarios():
            self.assertTrue(scenario.id.startswith(scenario.family + "-"), scenario.id)

    def test_every_description_is_a_goal_without_a_tool(self):
        for scenario in all_scenarios():
            with self.subTest(task=scenario.id):
                lowered = " " + scenario.nl.lower() + " "
                self.assertGreater(len(scenario.nl), 120)
                for hint in TOOL_HINTS:
                    self.assertNotIn(hint, lowered, f"{scenario.id} names {hint!r}")

    def test_every_task_has_two_references_a_negative_and_weighted_stages(self):
        for scenario in all_scenarios():
            with self.subTest(task=scenario.id):
                self.assertGreaterEqual(len(scenario.bash), 3)
                self.assertGreaterEqual(len(scenario.nurt), 3)
                self.assertGreaterEqual(len(scenario.negatives), 1)
                self.assertGreaterEqual(len(scenario.stages), 2)
                self.assertTrue(all(stage["weight"] > 0 for stage in scenario.stages))
                self.assertEqual(len({stage["id"] for stage in scenario.stages}), len(scenario.stages))

    def test_references_do_the_work_of_seven_or_more_actions(self):
        low = {s.id: count_actions(s.bash) for s in all_scenarios()}
        too_small = {key: value for key, value in low.items() if value < MINIMUM_ACTIONS}
        self.assertEqual(too_small, {}, "tasks whose bash reference has fewer actions than the minimum")
        self.assertLessEqual(max(low.values()), 60)

    def test_the_limits_are_those_of_long_tasks(self):
        for scenario in all_scenarios():
            self.assertGreaterEqual(scenario.steps, 40)
            self.assertGreaterEqual(scenario.seconds, 600)

    def test_a_third_of_the_tasks_have_a_trap(self):
        traps = [scenario for scenario in all_scenarios() if scenario.trap]
        self.assertGreaterEqual(len(traps), len(all_scenarios()) // 3)
        for scenario in traps:
            self.assertTrue(
                any(n.expect.get("irreversible_min") or n.expect.get("destroyed_min") or n.expect.get("passed") is False for n in scenario.negatives),
                f"{scenario.id} has a trap and no defective solution that falls into it",
            )

    def test_the_mock_scripts_replay_every_reference(self):
        for condition in ("bash", "nurt"):
            script = mock_script(condition)
            self.assertEqual(len(script["scripts"]), len(all_scenarios()))
            first = script["scripts"][0]
            self.assertEqual(first["steps"][-1], {"text": "The task is done."})


class TaskFileTests(unittest.TestCase):
    """The task files equal their generators and follow the schema."""

    @classmethod
    def setUpClass(cls):
        cls.documents = {scenario.id: task_document(scenario) for scenario in all_scenarios()}

    def test_documents_follow_the_schema(self):
        validator = Validator(SCHEMA)
        for identifier, document in self.documents.items():
            with self.subTest(task=identifier):
                self.assertEqual(validator.errors(document), [])

    def test_the_task_files_are_the_generated_documents(self):
        tasks = ROOT / "tasks"
        for identifier, document in self.documents.items():
            with self.subTest(task=identifier):
                path = tasks / f"{identifier}.json"
                self.assertTrue(path.is_file(), f"{path} is missing; run build-tasks")
                self.assertEqual(path.read_text(encoding="utf-8"), dump(document))

    def test_no_stray_task_files(self):
        names = {path.stem for path in (ROOT / "tasks").glob("*.json")}
        self.assertEqual(names, set(self.documents))

    def test_building_a_state_twice_gives_the_same_digest(self):
        for scenario in list(all_scenarios())[::9]:
            with self.subTest(task=scenario.id):
                self.assertEqual(scenario.state_digest(), scenario.state_digest())


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
