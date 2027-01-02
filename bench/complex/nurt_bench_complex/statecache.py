# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/statecache.py
# Responsibility:   File of the commit identifiers that the task definitions need.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""File of the commit identifiers that the task definitions need.

The stages of many tasks name commits of the generated repositories: the commit
that a branch must keep, the tag a release must sit on. Finding them means
building the repository, which takes seconds, and the ``setup`` script of every
run would repeat it for every task of the family. The identifiers depend only on
the code of the generators, so they are computed once, stored in
``state.json`` and read from there. Three modes keep the file honest:

* default: read the file; a key that is missing is computed and not stored;
* ``refresh`` (``build-tasks``): compute every key and write the file;
* ``fresh`` (``check-tasks``): compute every key and report a value that differs
  from the file.
"""

from __future__ import annotations

import json
import os
import tempfile
from pathlib import Path
from typing import Any, Callable

STATE_FILE = Path(__file__).resolve().parent.parent / "state.json"
MODE_VARIABLE = "NURT_BENCH_COMPLEX_STATE"
DEFAULT, REFRESH, FRESH = "default", "refresh", "fresh"

_loaded: dict[str, Any] | None = None
_computed: dict[str, Any] = {}
_mismatches: list[str] = []


def mode() -> str:
    """Returns the mode of the cache."""
    return os.environ.get(MODE_VARIABLE, DEFAULT)


def stored() -> dict[str, Any]:
    """Returns the content of the state file, read once."""
    global _loaded
    if _loaded is None:
        _loaded = json.loads(STATE_FILE.read_text(encoding="utf-8")) if STATE_FILE.is_file() else {}
    return _loaded


def cached(key: str, compute: Callable[[], Any]) -> Any:
    """Returns the stored value of a key, or computes it as the mode says.

    Values are JSON data; a tuple is returned as a list.
    """
    if key in _computed:
        return _computed[key]
    if mode() == DEFAULT and key in stored():
        return stored()[key]
    # The same order of keys as in the file, so that a computed value and a stored one build the same task.
    value = json.loads(json.dumps(compute(), sort_keys=True))
    _computed[key] = value
    if mode() == FRESH and stored().get(key) != value:
        _mismatches.append(key)
    return value


def mismatches() -> list[str]:
    """Returns the keys whose computed value differs from the file (mode ``fresh``)."""
    return sorted(_mismatches)


def write_computed() -> int:
    """Writes the computed values to the state file (mode ``refresh``); returns their number."""
    data = {key: _computed[key] for key in sorted(_computed)}
    handle, name = tempfile.mkstemp(dir=STATE_FILE.parent, suffix=".tmp")
    with os.fdopen(handle, "w", encoding="utf-8", newline="\n") as file:
        file.write(json.dumps(data, indent=2, sort_keys=True) + "\n")
    os.replace(name, STATE_FILE)
    return len(data)

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
