#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/crate_sizes.py
# Responsibility:   Measures the share of every crate, own and external, in the size of the library and of the executable with cargo bloat.
# Dependencies:     cargo-bloat
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Measure the share of the crates in the size of the library `nurt-ffi` and of the executable `nurt`.

Usage:

  crate_sizes.py [--top N] [--out FILE]

The script runs `cargo bloat --crates` for the library (`--profile library -p nurt-ffi --lib`) and
for the executable (`--release -p nurt-cli --bin nurt`) and prints one markdown table per target: the
crate, its size in the `.text` section in KiB and its share of the section in percent, the
largest `--top` crates (default 30) and the sum of the others. The tables go into the
description of the pull request that changes the dependencies and, with the date, into
tools/release/README.md. `--out` writes the tables to a file as well.

The build is a build of the two crates with the profiles of their release, so run it only in the cycle that measures the
size, with the shared build directory of the project (the script does not set CARGO_TARGET_DIR).
The program `cargo-bloat` must be installed; without it the script exits with 2 and says so.

The exit code is 0 on success and 2 when `cargo-bloat` is missing, a build fails or the output
cannot be read.
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGETS = (
    ("nurt-ffi (library)", ["--profile", "library", "-p", "nurt-ffi", "--lib"]),
    ("nurt-cli (executable nurt)", ["--release", "-p", "nurt-cli", "--bin", "nurt"]),
)


class MeasureError(Exception):
    """The program that measures is missing or failed, or its output cannot be read."""


def run_bloat(arguments):
    """Return the parsed JSON that `cargo bloat` prints for the arguments."""
    command = ["cargo", "bloat", "--crates", "-n", "0", "--message-format", "json", *arguments]
    try:
        done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=False)
    except OSError as error:
        raise MeasureError(f"cargo: {error}") from error
    if done.returncode != 0:
        first = (done.stderr.strip().splitlines() or ["no message"])[0]
        raise MeasureError(f"{' '.join(command)}: {first}")
    try:
        return json.loads(done.stdout)
    except ValueError as error:
        raise MeasureError(f"the output of cargo bloat is not JSON: {error}") from error


def render(title, report, top):
    """Return the markdown table of one target: the largest crates and the sum of the others."""
    crates = sorted(report["crates"], key=lambda crate: crate["size"], reverse=True)
    total = report.get("text-section-size") or sum(crate["size"] for crate in crates)
    lines = [f"### {title}", "", f"The `.text` section is {total / 1024:.0f} KiB.", "", "| Crate | KiB | Share, % |", "|---|---|---|"]
    for crate in crates[:top]:
        lines.append(f"| {crate['name']} | {crate['size'] / 1024:.0f} | {100 * crate['size'] / total:.1f} |")
    rest = sum(crate["size"] for crate in crates[top:])
    if rest:
        lines.append(f"| {len(crates) - top} others | {rest / 1024:.0f} | {100 * rest / total:.1f} |")
    return "\n".join(lines)


def parse_arguments(argv):
    """Return the parsed command line."""
    parser = argparse.ArgumentParser(prog="crate_sizes.py", description="Measure the share of the crates in the size.")
    parser.add_argument("--top", type=int, default=30, help="the number of the largest crates in a table")
    parser.add_argument("--out", help="a file that receives the tables as well")
    return parser.parse_args(argv)


def main(argv=None):
    """Run the measurement and return the exit code."""
    arguments = parse_arguments(argv)
    try:
        subprocess.run(["cargo", "bloat", "--version"], cwd=ROOT, capture_output=True, text=True, check=True)
    except (OSError, subprocess.CalledProcessError):
        print("crate_sizes.py: the program cargo-bloat is not installed", file=sys.stderr)
        return 2
    try:
        tables = [render(title, run_bloat(target), arguments.top) for title, target in TARGETS]
    except (MeasureError, KeyError) as error:
        print(f"crate_sizes.py: {error}", file=sys.stderr)
        return 2
    text = "\n\n".join(tables) + "\n"
    print(text, end="")
    if arguments.out:
        Path(arguments.out).write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
