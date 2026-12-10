#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/measures_gate.py
# Responsibility:   Compares the measures of the shell replacement and of the long sessions of a release with those of the previous release and fails when one of them is worse.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Fail the release when a measure of the agent work is worse than in the previous release.

The measures come from two programs:

  - `shell-replacement` (docs/conventions/shell-replacement-measures.md): the share of the
    commands that run without a shell (M1), the calls and the characters of the reference tasks
    in Nurt (M2), the share of the scripts that `nurt migrate` translates in whole (M3);
  - `bench/sessions/session_bench.py`: the calls, the characters, the errors and the repeats of
    a scenario of a long session in a condition.

A report of either program has a measure of the kind "higher is better" or "lower is better".
The gate compares every measure of a report with the same measure of the report of the previous
release; no measure may be worse, and a measure that the previous report has and the current one
lacks is a failure. The seconds and the disk growth of a session are not compared, because the
load of the machine changes them.

Usage:

  measures_gate.py PREVIOUS CURRENT [PREVIOUS CURRENT ...]
  measures_gate.py --directory DIR --previous VERSION --current VERSION

  the first form compares the pairs of the files that the arguments name
  the second form pairs every file `NAME-CURRENT.json` of DIR with `NAME-PREVIOUS.json`;
  a file of the current version without a file of the previous version is a new measure and
  passes, and a file of the previous version without a current one is a failure

The exit code is 0 when no measure is worse, 1 when one is worse and 2 on a usage error.
"""

import json
import sys
from pathlib import Path

HIGHER = "higher"
LOWER = "lower"


class UsageError(Exception):
    """An invalid command line."""


def share(part, whole):
    """Return the share in per mille of a part of a whole, 0 for an empty whole."""
    return round(1000 * part / whole) if whole else 0


def replacement_measures(report):
    """Return the measures of a report of shell-replacement as {name: (value, better direction)}."""
    total = report["m1"]["total"]["weighted"]
    passing = total.get("native", 0) + total.get("run", 0)
    all_commands = sum(total.values())
    measures = {"M1 share of the commands without a shell, per mille": (share(passing, all_commands), HIGHER)}
    m2 = report["m2"]
    measures["M2 calls of Nurt"] = (m2["total"]["nurt_calls"], LOWER)
    measures["M2 characters of Nurt"] = (m2["total"]["nurt_chars"], LOWER)
    measures["M2 characters of Nurt against bash, per mille"] = (m2["chars_permille"], LOWER)
    measures["M2 tasks with more calls than bash"] = (m2["tasks_with_more_calls"], LOWER)
    for name, counts in sorted(report["m3"]["groups"].items()):
        measures[f"M3 {name}: share of the scripts translated in whole, per mille"] = (share(counts["whole"], counts["scripts"]), HIGHER)
    return measures


def session_measures(report):
    """Return the measures of a run of the benchmark of long sessions as {name: (value, better direction)}."""
    prefix = f"session {report['scenario']}, {report['condition']}"
    totals = report["totals"]
    return {f"{prefix}: {key}": (totals[key], LOWER) for key in ("calls", "chars", "errors", "repeats")}


def measures_of(path):
    """Return the measures of the report in a file."""
    report = json.loads(Path(path).read_text(encoding="utf-8"))
    if "m1" in report and "m2" in report:
        return replacement_measures(report)
    if "totals" in report and "steps" in report:
        return session_measures(report)
    raise UsageError(f"{path}: not a report of shell-replacement or of session_bench.py")


def worse(previous, current, direction):
    """Tell whether a value is worse than the previous one."""
    return current < previous if direction == HIGHER else current > previous


def compare_pair(previous_path, current_path):
    """Return the rows (name, previous, current, state) of the comparison of two reports."""
    previous, current = measures_of(previous_path), measures_of(current_path)
    rows = []
    for name, (before, direction) in previous.items():
        if name not in current:
            rows.append((name, before, "missing", "WORSE"))
            continue
        after = current[name][0]
        state = "WORSE" if worse(before, after, direction) else ("better" if after != before else "same")
        rows.append((name, before, after, state))
    return rows


def directory_pairs(directory, previous, current):
    """Return the pairs (previous file, current file) of a directory and the files of the previous version that lack a current one."""
    pairs, lacking = [], []
    base = Path(directory)
    for path in sorted(base.glob(f"*-{previous}.json")):
        name = path.name[: -len(f"-{previous}.json")]
        successor = base / f"{name}-{current}.json"
        if successor.exists():
            pairs.append((path, successor))
        else:
            lacking.append(path)
    return pairs, lacking


def render(rows):
    """Return the rows as a text table."""
    return "\n".join(f"{state:7} {name}: {before} -> {after}" for name, before, after, state in rows)


def parse_arguments(argv):
    """Return (pairs, lacking) of the command line."""
    if argv and argv[0] == "--directory":
        options = dict(zip(argv[::2], argv[1::2]))
        if set(options) != {"--directory", "--previous", "--current"} or len(argv) != 6:
            raise UsageError("the directory form needs --directory, --previous and --current")
        return directory_pairs(options["--directory"], options["--previous"], options["--current"])
    if len(argv) < 2 or len(argv) % 2:
        raise UsageError("expected pairs of files: PREVIOUS CURRENT")
    return list(zip(argv[::2], argv[1::2])), []


def main(argv):
    """Compare the reports, print the rows and return the exit code of the script."""
    try:
        pairs, lacking = parse_arguments(argv[1:])
        rows = [row for previous, current in pairs for row in compare_pair(previous, current)]
    except (UsageError, OSError, ValueError, KeyError) as error:
        print(f"measures_gate.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The exit code")[0].rstrip(), file=sys.stderr)
        return 2
    for path in lacking:
        rows.append((f"{Path(path).name} has no report of the current version", "present", "missing", "WORSE"))
    print(render(rows) if rows else "no measures to compare")
    return 1 if any(row[3] == "WORSE" for row in rows) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
