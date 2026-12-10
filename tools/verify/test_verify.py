# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/verify/test_verify.py
# Responsibility:   Tests of tools/verify/verify.py: the scope of the call and the limit of the area race outside the scope release.
# Dependencies:     python3 (standard library), tools/verify/verify.py
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Tests of tools/verify/verify.py: `python3 -B -m unittest test_verify` in the directory tools/verify."""
import os
import sys
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.realpath(__file__))
sys.path.insert(0, HERE)

import verify  # noqa: E402 - the module sits next to this file

KEYS = [verify.RACE_PREFIX + key for key in verify.RACE_KEYS]


class RaceLimitTest(unittest.TestCase):
    """Tests of the limit of the area race to the scope release."""

    def limited(self, argv, environment=None):
        """Return the values of the two variables of the area race after `limit_race(argv)` in a clean environment."""
        with mock.patch.dict(os.environ, environment or {}, clear=True):
            verify.limit_race(argv)
            return [os.environ.get(key) for key in KEYS]

    def test_the_scope_full_and_the_levels_below_it_turn_the_checks_of_race_off(self):
        for argv in ([], ["--scope", "full"], ["--level=pre-push"], ["--scope", "changed"]):
            self.assertEqual(self.limited(argv), ["false", "false"], argv)

    def test_the_scope_release_keeps_the_checks(self):
        self.assertEqual(self.limited(["--scope", "release"]), [None, None])
        self.assertEqual(self.limited(["--level=release", "--mode", "block"]), [None, None])

    def test_a_call_that_names_the_area_race_keeps_the_checks(self):
        self.assertEqual(self.limited(["--scope", "full", "--areas", "tests,race"]), [None, None])
        self.assertEqual(self.limited(["--only=race"]), [None, None])
        self.assertEqual(self.limited(["--areas", "tests"]), ["false", "false"])

    def test_a_value_that_the_caller_set_is_kept(self):
        environment = {KEYS[0]: "true"}
        self.assertEqual(self.limited(["--scope", "full"], environment), ["true", "false"])


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
