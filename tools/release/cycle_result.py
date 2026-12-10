#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/cycle_result.py
# Responsibility:   Stores the result of every check step under the hash of the git tree that was checked, and answers whether a step already passed for a tree.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Record the result of check steps per git tree.

A check passes for a tree, not for a commit: the merge into release-0.1.10, the
merge into main and the release of the same tree need no second check. The tree
hash is that of the content of the working tree (tracked and untracked files
that git does not ignore), computed with a temporary index, so a commit message
or a merge commit with the same content has the same hash.

A result is the step name, its status (PASS, FAIL or SKIP), its seconds and its
scope: the word "all" or a sorted comma-separated list of crates. A cached PASS
answers a request when its scope covers the scope that is asked for: "all"
covers every scope, and a list covers a list that is a subset of it.

The results are files <tree>.json in the directory of the variable
NURT_CHECK_RESULTS_DIR (default $XDG_CACHE_HOME/danaco-nurt/check-results, else
~/.cache/danaco-nurt/check-results); the newest 200 files stay.

Usage:

  cycle_result.py tree [--root DIR]
  cycle_result.py get  --tree HASH --step NAME [--scope SCOPE]
  cycle_result.py put  --tree HASH --step NAME --status STATUS --seconds N [--scope SCOPE]
  cycle_result.py list --tree HASH

  tree  print the tree hash of the working tree of DIR (default: this repository)
  get   exit 0 and print the seconds of the cached PASS that covers the scope,
        exit 1 when there is none
  put   record a result (a FAIL replaces a PASS of the same step and scope)
  list  print the results of the tree, one per line: status, step, seconds, scope

The exit code is 0 on success, 1 for get without a cached PASS and 2 on a usage
error.
"""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
KEEP = 200
STATUSES = ("PASS", "FAIL", "SKIP")


class UsageError(Exception):
    """An invalid command line."""


def results_directory():
    """Return the directory of the stored results."""
    explicit = os.environ.get("NURT_CHECK_RESULTS_DIR")
    if explicit:
        return Path(explicit)
    cache = os.environ.get("XDG_CACHE_HOME") or str(Path.home() / ".cache")
    return Path(cache) / "danaco-nurt" / "check-results"


def tree_hash(root):
    """Return the hash of the git tree of the content of the working tree of a repository."""
    with tempfile.TemporaryDirectory(prefix="nurt-tree-") as scratch:
        environment = dict(os.environ, GIT_INDEX_FILE=str(Path(scratch) / "index"))
        subprocess.run(["git", "read-tree", "HEAD"], cwd=root, env=environment, check=True, capture_output=True)
        subprocess.run(["git", "add", "--all", "."], cwd=root, env=environment, check=True, capture_output=True)
        result = subprocess.run(["git", "write-tree"], cwd=root, env=environment, check=True, capture_output=True, text=True)
    return result.stdout.strip()


def normalize_scope(scope):
    """Return the canonical text of a scope: "all" or the sorted crates joined by commas."""
    names = sorted({name for name in scope.replace(" ", ",").split(",") if name})
    return "all" if not names or "all" in names else ",".join(names)


def covers(cached, asked):
    """Tell whether a cached scope covers the asked scope."""
    if cached == "all":
        return True
    if asked == "all":
        return False
    return set(asked.split(",")).issubset(cached.split(","))


def read_entries(tree):
    """Return the stored results of a tree, an empty list when there are none."""
    path = results_directory() / f"{tree}.json"
    try:
        return json.loads(path.read_text(encoding="utf-8"))["results"]
    except (OSError, ValueError, KeyError):
        return []


def write_entries(tree, entries):
    """Write the results of a tree atomically and drop the oldest files beyond the limit."""
    directory = results_directory()
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{tree}.json"
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps({"tree": tree, "results": entries}, indent=1) + "\n", encoding="utf-8")
    temporary.replace(path)
    files = sorted(directory.glob("*.json"), key=lambda item: item.stat().st_mtime, reverse=True)
    for stale in files[KEEP:]:
        stale.unlink(missing_ok=True)


def cached_pass(tree, step, scope):
    """Return the entry of a cached PASS of a step that covers the scope, or None."""
    for entry in read_entries(tree):
        if entry["step"] == step and entry["status"] == "PASS" and covers(entry["scope"], scope):
            return entry
    return None


def record(tree, step, status, seconds, scope):
    """Store a result; the new result replaces an older one of the same step and scope."""
    entries = [entry for entry in read_entries(tree) if not (entry["step"] == step and entry["scope"] == scope)]
    entries.append({"step": step, "status": status, "seconds": seconds, "scope": scope})
    write_entries(tree, entries)


def parse_arguments(argv):
    """Return (command, options) of the command line."""
    if not argv or argv[0] not in ("tree", "get", "put", "list"):
        raise UsageError("expected the command tree, get, put or list")
    allowed = {"--root", "--tree", "--step", "--scope", "--status", "--seconds"}
    options = {}
    index = 1
    while index < len(argv):
        name = argv[index]
        if name not in allowed or index + 1 >= len(argv):
            raise UsageError(f"unknown or incomplete option: {name}")
        options[name[2:]] = argv[index + 1]
        index += 2
    needed = {"tree": (), "get": ("tree", "step"), "put": ("tree", "step", "status", "seconds"), "list": ("tree",)}[argv[0]]
    for name in needed:
        if name not in options:
            raise UsageError(f"{argv[0]} needs --{name}")
    if "status" in options and options["status"] not in STATUSES:
        raise UsageError(f"the status is one of {', '.join(STATUSES)}")
    return argv[0], options


def main(argv):
    """Run the command of the command line and return the exit code of the script."""
    try:
        command, options = parse_arguments(argv[1:])
    except UsageError as error:
        print(f"cycle_result.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The exit code")[0].rstrip(), file=sys.stderr)
        return 2
    scope = normalize_scope(options.get("scope", "all"))
    if command == "tree":
        print(tree_hash(Path(options.get("root", ROOT))))
    elif command == "get":
        entry = cached_pass(options["tree"], options["step"], scope)
        if entry is None:
            return 1
        print(entry["seconds"])
    elif command == "put":
        record(options["tree"], options["step"], options["status"], int(float(options["seconds"])), scope)
    else:
        for entry in read_entries(options["tree"]):
            print(f"{entry['status']}\t{entry['step']}\t{entry['seconds']}s\t{entry['scope']}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
