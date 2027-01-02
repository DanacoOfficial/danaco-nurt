# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/tests/test_shopkit.py
# Responsibility:   Tests of the generated shop project: determinism, passing tests, planted bugs.
# Dependencies:     nurt_bench_complex
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of the generated shop project."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from nurt_bench_complex.projects import shopkit  # noqa: E402

SEEDS = [1, 2, 3, 4, 5, 6]
ENV = {**os.environ, "PYTHONDONTWRITEBYTECODE": "1", "LC_ALL": "C.UTF-8"}


def run_tests(root: Path) -> subprocess.CompletedProcess[str]:
    """Runs the unit tests of a generated project."""
    return subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", "tests"],
        cwd=root, env=ENV, capture_output=True, text=True, check=False,
    )


class ShopkitTests(unittest.TestCase):
    """The project builder is deterministic and its tests pass."""

    def test_same_seed_gives_the_same_tree(self):
        self.assertEqual(shopkit.build(3)[1].digest(), shopkit.build(3)[1].digest())

    def test_different_seeds_give_different_trees(self):
        digests = {shopkit.build(seed)[1].digest() for seed in SEEDS}
        self.assertEqual(len(digests), len(SEEDS))

    def test_history_is_reproducible(self):
        heads = []
        for _ in range(2):
            with tempfile.TemporaryDirectory() as folder:
                params, tree = shopkit.build(2)
                heads.append(shopkit.write_repository(Path(folder) / "p", params, tree)[-1])
        self.assertEqual(heads[0], heads[1])

    def test_tests_pass_on_every_seed(self):
        for seed in SEEDS:
            with self.subTest(seed=seed), tempfile.TemporaryDirectory() as folder:
                params, tree = shopkit.build(seed)
                tree.write_to(Path(folder))
                done = run_tests(Path(folder))
                self.assertEqual(done.returncode, 0, done.stderr[-1500:])

    def test_every_planted_bug_is_detected(self):
        params, good = shopkit.build(1)
        for name in shopkit.MUTATIONS:
            with self.subTest(bug=name), tempfile.TemporaryDirectory() as folder:
                tree = good.copy()
                shopkit.plant(tree, params.pkg, [name])
                tree.write_to(Path(folder))
                done = run_tests(Path(folder))
                self.assertNotEqual(done.returncode, 0, f"{name} is not detected by the tests")


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
