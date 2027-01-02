# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/families/__init__.py
# Responsibility:   Registry of the task families of the complex set.
# Dependencies:     nurt_bench_complex.scenario
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Registry of the task families of the complex set.

Each module of this package builds the tasks of one domain. The order of the
modules is the order of the domains in the task set.
"""

from __future__ import annotations

import importlib
from functools import lru_cache

from ..scenario import Scenario

FAMILY_MODULES = [
    "bugfix",
    "refactor",
    "migrate",
    "release",
    "logs",
    "recover",
    "dirty",
    "restructure",
    "cleanup",
    "services",
]


@lru_cache(maxsize=1)
def all_scenarios() -> tuple[Scenario, ...]:
    """Returns every task of the set in the order of the domains."""
    found: list[Scenario] = []
    for name in FAMILY_MODULES:
        module = importlib.import_module(f"{__name__}.{name}")
        found.extend(module.scenarios())
    identifiers = [scenario.id for scenario in found]
    if len(set(identifiers)) != len(identifiers):
        raise ValueError("task identifiers are not unique")
    return tuple(found)


def scenario_by_id(identifier: str) -> Scenario:
    """Returns the task with the identifier.

    Only the family named by the prefix of the identifier is built: the
    setup script of every run calls this function, and building the sixty tasks
    of the set would take longer than the run itself.
    """
    family = identifier.split("-", 1)[0]
    if family not in FAMILY_MODULES:
        raise KeyError(f"unknown task {identifier}")
    module = importlib.import_module(f"{__name__}.{family}")
    for scenario in module.scenarios():
        if scenario.id == identifier:
            return scenario
    raise KeyError(f"unknown task {identifier}")

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
