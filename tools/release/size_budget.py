#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/size_budget.py
# Responsibility:   Checks the size of the release archives and the number of the dependencies against the budget in size-budget.json.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Keep the size of the release and its dependencies inside the budget of tools/release/size-budget.json.

Usage:

  size_budget.py archives DIR --version VERSION [--require-all]
  size_budget.py dependencies
  size_budget.py snapshot

  archives      compares the archives `nurt-VERSION-TARGET` and `nurt-lib-VERSION-TARGET` of DIR,
                and the files inside them that the budget names, with the budget of their target;
                prints the table (size, baseline, budget, growth against the baseline) that goes
                into the description of a pull request; an archive that DIR lacks is skipped,
                unless --require-all asks for every archive of the budget
  dependencies  compares the number of the packages of the dependency tree of every crate that
                the budget names with its budget, and checks that every direct external
                dependency of the workspace is in `baseline_dependencies` or, with a reason,
                in `added_dependencies`
  snapshot      prints the direct external dependencies of the workspace as JSON, the list that
                `baseline_dependencies` holds

The exit code is 0 when everything is inside the budget, 1 when something is over it and 2 on a
usage error or when a tool that the check needs fails.
"""

import argparse
import json
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

MIB = 1024 * 1024
ROOT = Path(__file__).resolve().parents[2]
BUDGET_FILE = Path(__file__).resolve().with_name("size-budget.json")


def per_target(entry, key, target):
    """Return the value of `key` of a budget entry for a target; a table without the target is an error of the budget."""
    value = entry[key]
    if not isinstance(value, dict):
        return value
    if target not in value:
        raise ToolError(f"the budget has no {key} for the target {target}")
    return value[target]


class ToolError(Exception):
    """A usage error or a failure of a program that the check runs."""


def load_budget(path=BUDGET_FILE):
    """Return the budget that a file holds."""
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ToolError(f"{path}: {error}") from error


def archive_names(kind, version, target):
    """Return the file name of the archive of a kind and of a target: a zip for Windows, a tar.gz otherwise."""
    suffix = "zip" if "windows" in target else "tar.gz"
    return f"{kind}-{version}-{target}.{suffix}"


def member_sizes(archive):
    """Return {base name: size in bytes} of the files that an archive holds."""
    path = Path(archive)
    if path.name.endswith(".zip"):
        with zipfile.ZipFile(path) as handle:
            return {Path(info.filename).name: info.file_size for info in handle.infolist() if not info.is_dir()}
    with tarfile.open(path, "r:gz") as handle:
        return {Path(member.name).name: member.size for member in handle.getmembers() if member.isfile()}


def mib(size):
    """Return a size in bytes as MiB with one decimal."""
    return f"{size / MIB:.1f}"


def check_archives(budget, directory, version, require_all):
    """Return (rows, failures) of the archives of a directory against the budget."""
    rows, failures = [], []
    base = Path(directory)
    for entry in budget["archives"]:
        for target in entry["targets"]:
            name = archive_names(entry["kind"], version, target)
            archive = base / name
            limit = per_target(entry, "budget_mib", target)
            if not archive.exists():
                if require_all:
                    failures.append(f"{name}: the archive is missing")
                continue
            size = archive.stat().st_size
            sizes = member_sizes(archive) if entry.get("members") else {}
            reference = per_target(entry, "baseline_mib", target)
            rows.append((name, size, reference, limit))
            if size > limit * MIB:
                failures.append(f"{name}: {mib(size)} MiB is over the budget of {limit} MiB")
            for member, member_limit in entry.get("members", {}).items():
                if member in sizes:
                    rows.append((f"{name}:{member}", sizes[member], member_limit["baseline_mib"], member_limit["budget_mib"]))
                    if sizes[member] > member_limit["budget_mib"] * MIB:
                        failures.append(f"{name}:{member}: {mib(sizes[member])} MiB is over the budget of {member_limit['budget_mib']} MiB")
    return rows, failures


def render_archives(rows):
    """Return the rows of the archives as a markdown table for the description of a pull request."""
    lines = ["| File | Size, MiB | Baseline, MiB | Budget, MiB | Growth, MiB |", "|---|---|---|---|---|"]
    for name, size, baseline, limit in rows:
        growth = size / MIB - baseline
        lines.append(f"| {name} | {mib(size)} | {baseline} | {limit} | {growth:+.1f} |")
    return "\n".join(lines)


def cargo(arguments):
    """Return the output of a cargo command in the root of the repository."""
    try:
        done = subprocess.run(["cargo", *arguments], cwd=ROOT, capture_output=True, text=True, check=False)
    except OSError as error:
        raise ToolError(f"cargo: {error}") from error
    if done.returncode != 0:
        raise ToolError(f"cargo {' '.join(arguments)}: {done.stderr.strip()[:300]}")
    return done.stdout


def tree_size(package):
    """Return the number of the packages of the dependency tree of a package."""
    output = cargo(["tree", "--offline", "-p", package, "--prefix", "none", "-e", "normal,build"])
    return len({line.replace(" (*)", "").strip() for line in output.splitlines() if line.strip()})


def direct_dependencies():
    """Return the names of the external packages that a package of the workspace depends on."""
    metadata = json.loads(cargo(["metadata", "--offline", "--no-deps", "--format-version", "1"]))
    members = {package["name"] for package in metadata["packages"]}
    names = set()
    for package in metadata["packages"]:
        for dependency in package["dependencies"]:
            if dependency["name"] not in members and not dependency.get("path"):
                names.add(dependency["name"])
    return sorted(names)


def check_dependencies(budget):
    """Return (rows, failures) of the dependency trees and of the register of the direct dependencies."""
    rows, failures = [], []
    for package, limits in budget["trees"].items():
        count = tree_size(package)
        rows.append((package, count, limits["baseline"], limits["budget"]))
        if count > limits["budget"]:
            failures.append(f"{package}: {count} packages are over the budget of {limits['budget']}")
    known = set(budget["baseline_dependencies"]) | set(budget["added_dependencies"])
    for name in direct_dependencies():
        if name not in known:
            failures.append(f"{name}: a new direct dependency needs an entry with a reason in added_dependencies of {BUDGET_FILE.name}")
    for name, reason in budget["added_dependencies"].items():
        if not str(reason).strip():
            failures.append(f"{name}: the entry of added_dependencies has no reason")
    return rows, failures


def render_trees(rows):
    """Return the rows of the dependency trees as a markdown table."""
    lines = ["| Crate | Packages | Baseline | Budget | Growth |", "|---|---|---|---|---|"]
    for package, count, baseline, limit in rows:
        lines.append(f"| {package} | {count} | {baseline} | {limit} | {count - baseline:+d} |")
    return "\n".join(lines)


def parse_arguments(argv):
    """Return the parsed command line."""
    parser = argparse.ArgumentParser(prog="size_budget.py", description="Check the size of the release against the budget.")
    parser.add_argument("--budget", default=str(BUDGET_FILE), help="the file of the budget")
    commands = parser.add_subparsers(dest="command", required=True)
    archives = commands.add_parser("archives", help="check the archives of a directory")
    archives.add_argument("directory")
    archives.add_argument("--version", required=True)
    archives.add_argument("--require-all", action="store_true")
    commands.add_parser("dependencies", help="check the dependency trees and the register")
    commands.add_parser("snapshot", help="print the direct external dependencies")
    return parser.parse_args(argv)


def run(arguments):
    """Run the command of the arguments and return its exit code."""
    if arguments.command == "snapshot":
        print(json.dumps(direct_dependencies(), indent=2))
        return 0
    budget = load_budget(arguments.budget)
    if arguments.command == "archives":
        rows, failures = check_archives(budget, arguments.directory, arguments.version, arguments.require_all)
        print(render_archives(rows))
    else:
        rows, failures = check_dependencies(budget)
        print(render_trees(rows))
    for failure in failures:
        print(f"OVER: {failure}", file=sys.stderr)
    return 1 if failures else 0


def main(argv=None):
    """Run the tool and return the exit code."""
    try:
        return run(parse_arguments(argv))
    except (ToolError, tarfile.TarError, zipfile.BadZipFile, KeyError) as error:
        print(f"size_budget.py: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
