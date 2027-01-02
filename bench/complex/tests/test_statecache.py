# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/tests/test_statecache.py
# Responsibility:   Tests of the file of commit identifiers and of the count of actions of a solution.
# Dependencies:     nurt_bench_complex
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of the file of commit identifiers and of the count of actions of a solution."""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from nurt_bench_complex import statecache  # noqa: E402
from nurt_bench_complex.verify import count_actions  # noqa: E402


class StateCacheTests(unittest.TestCase):
    """The three modes of the cache."""

    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.file = Path(self.folder.name) / "state.json"
        self.patches = [
            mock.patch.object(statecache, "STATE_FILE", self.file),
            mock.patch.object(statecache, "_loaded", None),
            mock.patch.object(statecache, "_computed", {}),
            mock.patch.object(statecache, "_mismatches", []),
        ]
        for patch in self.patches:
            patch.start()

    def tearDown(self):
        for patch in self.patches:
            patch.stop()
        self.folder.cleanup()

    def run_in(self, mode: str, key: str, value):
        """Runs ``cached`` in a mode and returns the value and the number of computations."""
        calls = []

        def compute():
            calls.append(1)
            return value

        with mock.patch.dict(os.environ, {statecache.MODE_VARIABLE: mode}):
            return statecache.cached(key, compute), len(calls)

    def test_default_reads_the_file_and_does_not_compute(self):
        self.file.write_text(json.dumps({"k": ["a", "b"]}), encoding="utf-8")
        self.assertEqual(self.run_in(statecache.DEFAULT, "k", ["x"]), (["a", "b"], 0))

    def test_default_computes_a_missing_key_without_storing_it(self):
        self.assertEqual(self.run_in(statecache.DEFAULT, "k", ("a", "b")), (["a", "b"], 1))
        self.assertFalse(self.file.exists())

    def test_refresh_computes_and_writes(self):
        self.file.write_text(json.dumps({"k": "old"}), encoding="utf-8")
        self.assertEqual(self.run_in(statecache.REFRESH, "k", "new"), ("new", 1))
        self.assertEqual(statecache.write_computed(), 1)
        self.assertEqual(json.loads(self.file.read_text(encoding="utf-8")), {"k": "new"})

    def test_fresh_reports_a_value_that_differs_from_the_file(self):
        self.file.write_text(json.dumps({"same": 1, "other": 1}), encoding="utf-8")
        self.run_in(statecache.FRESH, "same", 1)
        self.run_in(statecache.FRESH, "other", 2)
        self.run_in(statecache.FRESH, "absent", 3)
        self.assertEqual(statecache.mismatches(), ["absent", "other"])

    def test_a_computed_value_has_the_order_of_keys_of_the_file(self):
        value, _ = self.run_in(statecache.REFRESH, "k", {"b": 1, "a": 2})
        self.assertEqual(list(value), ["a", "b"])

    def test_a_value_is_computed_once_per_process(self):
        self.assertEqual(self.run_in(statecache.REFRESH, "k", 1)[1], 1)
        self.assertEqual(self.run_in(statecache.REFRESH, "k", 2), (1, 0))


class CountActionsTests(unittest.TestCase):
    """The count of the actions of a solution."""

    def test_statements_of_one_call_are_counted_separately(self):
        self.assertEqual(count_actions(["git status; git log && ls\nwc -l a"]), 4)

    def test_a_here_document_is_one_action_with_its_command(self):
        call = "cat > a.txt <<'EOF'\nline one; line two\nline three\nEOF\ncat a.txt"
        self.assertEqual(count_actions([call]), 2)

    def test_calls_add_up(self):
        self.assertEqual(count_actions(["ls", "pwd; ls"]), 3)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
