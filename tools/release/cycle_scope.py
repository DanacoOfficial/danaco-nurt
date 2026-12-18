#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/cycle_scope.py
# Responsibility:   Finds the crates that a change touches and the crates that depend on them, and the check steps that the change needs.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Find the scope of a change: the touched crates and the crates that depend on them.

The workspace graph comes from `cargo metadata`. A changed file belongs to the
crate whose directory is its longest path prefix. A change to a file that every
crate depends on (the workspace manifests, the lock file, the toolchain, the
cargo configuration) widens the scope to the whole workspace, as does a change
to a crate that the bindings and the conformance suite load (nurt-ffi,
nurt-conformance). A file that no crate owns adds only the steps of the rule of
its path.

Usage:

  cycle_scope.py crates [--libraries] [--base REF] [--root DIR] [--files FILE...]
  cycle_scope.py steps  [--base REF] [--root DIR] [--files FILE...]

  crates  print the names of the crates of the scope, one per line, or the
          single word "all" when the scope is the whole workspace, or nothing
          when no crate is touched
  steps   print the names of the steps of tests/run-all.sh that the
          change needs, one per line
  --libraries  print only the crates with a library target (the crates that
          have documentation tests)
  --base  the commit that the change is measured against; the files are those
          of `git diff --name-only BASE` plus the untracked files
          (default origin/main)
  --root  the repository (default: the repository of this script)
  --files use the listed files instead of the git diff

The exit code is 0 on success and 2 on a usage error.
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Files whose change touches every crate.
WORKSPACE_FILES = (
    "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rustfmt.toml", "clippy.toml", "deny.toml",
    ".cargo/config.toml",
)

# Steps that run on every change, whatever the files are.
ALWAYS_STEPS = ("head",)

# Rules that map a path prefix to the steps that the files below it need.
# The rules are tried in order and all matching rules add their steps.
PREFIX_STEPS = (
    ("bindings/python/", ("bindings-python-types", "bindings-python-test", "bindings-python-mypy", "bindings-python-ruff")),
    ("bindings/node/", ("bindings-node",)),
    ("bindings/go/", ("bindings-go",)),
    ("bindings/dotnet/", ("bindings-dotnet",)),
    ("bindings/java/", ("bindings-java",)),
    ("conformance/", ("conformance", "bindings-python-test", "bindings-node", "bindings-go", "bindings-dotnet", "bindings-java")),
    ("crates/nurt-conformance/", ("conformance",)),
    ("packaging/", ("release-tests",)),
    ("tools/release/", ("release-tests", "shell-scripts", "generated-files")),
    ("tools/ci/", ("shell-scripts", "generated-files")),
    (".github/workflows/", ("actionlint", "generated-files")),
    ("spec/", ("docgen-repository", "patterns")),
    ("catalog/", ("docgen-repository", "patterns")),
    ("tables/", ("docgen-repository", "patterns")),
    ("docs/", ("doc", "docgen-repository")),
    ("examples/", ("docgen-repository",)),
    ("tests/run-all.sh", ("release-tests", "shell-scripts")),
)

# Steps that every change of a Rust file needs.
RUST_STEPS = ("fmt", "clippy", "build", "test", "doctest")

# Steps that a dependency change needs.
DEPENDENCY_STEPS = ("deny", "advisories", "unused-dependencies", "duplicate-dependencies", "size-budget")

# Steps that read the documentation and the generated files.
DOCUMENTATION_STEPS = ("doc", "docgen-repository")

# The hygiene steps read the changed files only, so they run on every change.
HYGIENE_STEPS = ("hygiene-content", "hygiene-style", "hygiene-headers")

# Target kinds that have documentation tests.
LIBRARY_KINDS = ("lib", "rlib", "proc-macro")

# Crates and the steps that a change of one of them needs: the crates that the
# differential tests cover, the crates that the bindings and the conformance
# suite load, and the crates whose output the patterns record.
CRATE_STEPS = (
    (("nurt-files",), ("differential",)),
    (("nurt-ffi", "nurt-conformance"), ("bindings-python-test", "bindings-node", "bindings-go", "bindings-dotnet", "bindings-java")),
    (("nurt-contracts", "nurt-bind", "nurt-correct", "nurt-syntax", "nurt-tooldef"), ("patterns",)),
)


class UsageError(Exception):
    """An invalid command line."""


def run(command, cwd):
    """Run a command and return its standard output; raise on failure."""
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(f"{' '.join(command)} failed: {result.stderr.strip()}")
    return result.stdout


def changed_files(root, base):
    """Return the files that differ from `base` in the work tree, with the untracked files."""
    tracked = run(["git", "diff", "--name-only", "--no-renames", base], root).splitlines()
    untracked = run(["git", "ls-files", "--others", "--exclude-standard"], root).splitlines()
    return sorted({name for name in tracked + untracked if name})


def workspace_graph(root):
    """Return (directories, dependents, libraries): crate name by relative directory, the crates that depend on each crate, and the crates with a library target."""
    metadata = json.loads(run(["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"], root))
    members = {package["id"]: package for package in metadata["packages"]}
    names = {package["name"] for package in members.values()}
    directories = {}
    libraries = set()
    dependents = {name: set() for name in names}
    for package in members.values():
        if any(kind in LIBRARY_KINDS for target in package["targets"] for kind in target["kind"]):
            libraries.add(package["name"])
        manifest = Path(package["manifest_path"]).resolve()
        directories[str(manifest.parent.relative_to(root.resolve()))] = package["name"]
        for dependency in package["dependencies"]:
            if dependency["name"] in names:
                dependents[dependency["name"]].add(package["name"])
    return directories, dependents, libraries


def owning_crate(path, directories):
    """Return the crate whose directory is the longest prefix of `path`, or None."""
    best = None
    for directory in directories:
        if path == directory or path.startswith(directory + "/"):
            if best is None or len(directory) > len(best):
                best = directory
    return directories[best] if best is not None else None


def with_dependents(touched, dependents):
    """Return the touched crates and every crate that depends on them, directly or not."""
    result = set(touched)
    queue = list(touched)
    while queue:
        name = queue.pop()
        for dependent in dependents.get(name, ()):
            if dependent not in result:
                result.add(dependent)
                queue.append(dependent)
    return result


def classify(files, directories, dependents):
    """Return (crates, everything): the crate scope and whether the whole workspace is touched."""
    touched = set()
    everything = False
    for path in files:
        if path in WORKSPACE_FILES:
            everything = True
            continue
        crate = owning_crate(path, directories)
        if crate is not None:
            touched.add(crate)
    return with_dependents(touched, dependents), everything


def crate_steps(crates, everything):
    """Return the steps that the touched crates need; every crate set of CRATE_STEPS counts when the whole workspace is touched."""
    steps = set()
    for names, needed in CRATE_STEPS:
        if everything or crates.intersection(names):
            steps.update(needed)
    return steps


def path_steps(files):
    """Return the steps that the paths of the files need."""
    steps = set()
    for prefix, names in PREFIX_STEPS:
        if any(path.startswith(prefix) for path in files):
            steps.update(names)
    if any(path.endswith(("Cargo.toml", "Cargo.lock")) for path in files):
        steps.update(DEPENDENCY_STEPS)
    return steps


def needed_steps(files, crates, everything):
    """Return the names of the steps that the files and the crate scope need."""
    steps = set(ALWAYS_STEPS) | set(HYGIENE_STEPS)
    if everything or crates or any(path.startswith("crates/") and path.endswith((".rs", ".toml")) for path in files):
        steps.update(RUST_STEPS)
        steps.update(DOCUMENTATION_STEPS)
    if everything:
        steps.update(DEPENDENCY_STEPS)
    steps |= crate_steps(crates, everything) | path_steps(files)
    return sorted(steps)


def parse_arguments(argv):
    """Return (command, base, root, files, libraries) of the command line."""
    if not argv or argv[0] not in ("crates", "steps"):
        raise UsageError("expected the command crates or steps")
    command, base, root, files, libraries = argv[0], "origin/main", ROOT, None, False
    index = 1
    while index < len(argv):
        name = argv[index]
        if name == "--libraries":
            libraries = True
            index += 1
            continue
        if name == "--files":
            files = list(argv[index + 1:])
            break
        if name not in ("--base", "--root") or index + 1 >= len(argv):
            raise UsageError(f"unknown or incomplete option: {name}")
        if name == "--base":
            base = argv[index + 1]
        else:
            root = Path(argv[index + 1])
        index += 2
    return command, base, root, files, libraries


def main(argv):
    """Print the crates or the steps of the scope of a change and return the exit code of the script."""
    try:
        command, base, root, files, libraries = parse_arguments(argv[1:])
    except UsageError as error:
        print(f"cycle_scope.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The exit code")[0].rstrip(), file=sys.stderr)
        return 2
    if files is None:
        try:
            files = changed_files(root, base)
        except RuntimeError as error:
            print(f"cycle_scope.py: the base {base} cannot be read: {error}", file=sys.stderr)
            return 2
    directories, dependents, library_crates = workspace_graph(root)
    crates, everything = classify(files, directories, dependents)
    if command == "crates":
        if everything:
            print("all")
        else:
            print("\n".join(sorted(crates & library_crates if libraries else crates)))
        return 0
    print("\n".join(needed_steps(files, crates, everything)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
