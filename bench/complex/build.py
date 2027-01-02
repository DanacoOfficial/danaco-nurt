# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/build.py
# Responsibility:   Entry point that builds the initial state of one complex task.
# Dependencies:     nurt_bench_complex
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Builds the initial state of one complex task in a directory.

Usage: ``python3 build.py <task id> <directory>``. The ``setup`` script of
every task runs this file with the task root as the directory, so the project,
its git history and its processes come from fixed seeds and are the same in
every run. Run it with the directory of this file in ``sys.path``.
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from nurt_bench_complex.families import scenario_by_id  # noqa: E402


def main(argv: list[str]) -> int:
    """Builds the state of the task named by the first argument."""
    if len(argv) != 3:
        sys.stderr.write("usage: build.py <task id> <directory>\n")
        return 2
    scenario = scenario_by_id(argv[1])
    scenario.prepare(Path(argv[2]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
