# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/__init__.py
# Responsibility:   Package of the complex task set of nurt-bench.
# Dependencies:     nurt_bench_oracle
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Complex task set of ``nurt-bench``.

The package builds the projects of the tasks from fixed seeds, describes the
tasks, evaluates the final state of a run with an oracle that gives a partial
score and a measure of damage, and verifies the reference solutions.
"""

from __future__ import annotations

import sys
from pathlib import Path

MINIMUM_PYTHON = (3, 12)
if sys.version_info < MINIMUM_PYTHON:
    raise RuntimeError("the complex task set needs Python 3.12 or later")

ORACLES_DIR = Path(__file__).resolve().parent.parent.parent / "oracles"
if str(ORACLES_DIR) not in sys.path:
    sys.path.insert(0, str(ORACLES_DIR))

COMPLEX_FORMAT = "nurt-bench-complex-task/1"
VERDICT_FORMAT = "nurt-bench-verdict/1"
SUITE = "complex"

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
