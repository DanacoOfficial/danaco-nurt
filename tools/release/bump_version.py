#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/bump_version.py
# Responsibility:   Raises the version of Nurt in the workspace, the lock files, the bindings, the installer, the file headers, the documentation and the changelog.
# Dependencies:     git
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Raise the version of Nurt in every place that carries it.

The script takes the files that git tracks and changes the old version to the new
one by the rule of the kind of the file:

  - the Version field of a file header (`Version:          0.1.13, 2026-12-09`) in
    every file except the changelog, also when it names a release before the old
    version; the date of the header stays;
  - Cargo.toml: the package version and the version of a dependency that names a
    path of the repository, never the version of another dependency;
  - Cargo.lock: the version of a package of Nurt (a package without a source),
    never the version of a package of another author;
  - package-lock.json: the version of the package and of its root entry;
  - website/package.json: the version of the package, which website.yml writes to
    the file RELEASE of the site and which the release host compares with the
    version of the release;
  - the other text files (the manifests of the bindings, the installer, the
    documentation, the examples, the scripts): the old version as a whole word, except in the
      files of HISTORICAL_FILES, which keep the version in their text;
    the files of test data (directories tests, corpus, golden and fixtures), the
    directories third_party and node_modules, the lock files of other ecosystems
    and the translations of the website are left out of this rule;
  - the mark of the current version (`<!-- current-version -->X.Y.Z<!-- /current-version -->`)
    in every file except the files of test data, also in the files of
    HISTORICAL_FILES: a sentence there that names the current release carries the
    mark, and the rest of its text keeps the versions of earlier releases;
  - CHANGELOG.md: the section [Unreleased] becomes the section of the new version
    with the date, a new empty section [Unreleased] precedes it, and the link of
    the comparison with the old version is added.

The script prints the files that it changed and ends with the count. The measured
values of the website (the number of tests, the result of the differential tests,
the scenarios of the clean Linux check) come from the measuring runs and are not
changed here.

Usage:

  bump_version.py OLD NEW [--root DIR] [--date YYYY-MM-DD] [--check]
  bump_version.py --components [--expect VERSION] [--root DIR]

  --root   the repository (default: the repository of this script)
  --date   the date of the section of the changelog (default: today)
  --check  change nothing; exit 1 when the old version is still found in a place
           that the rules change

  --components  check the versions of the components instead of changing them: every
           component that follows the version of Nurt (the workspace, the
           bindings, the installer package) has the same version, which is VERSION
           with --expect, every mark of the current version names that version,
           and every component with a numbering of its own (the
           extension of VS Code, the grammar of tree-sitter, the manifest of the
           setup wizard) has the version that the table "Versions of the
           components" of CONTRIBUTING.md names; the problems are printed

The exit code is 0 on success, 1 for --check with a place left or --components
with a problem, and 2 on a usage error.
"""

import datetime
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
VERSION_PATTERN = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
SKIPPED_PARTS = ("third_party/", "node_modules/")
TEST_DATA_DIRECTORIES = ("tests/", "/corpus/", "/golden/", "/fixtures/", "/data/")
OTHER_LOCK_FILES = ("go.sum", "yarn.lock", "pnpm-lock.yaml", "poetry.lock", "uv.lock", "packages.lock.json")
MAXIMUM_BYTES = 2 * 1024 * 1024
# Files that state what a release was or did (sizes, cases, behaviour of 0.1.13): the version in the
# header follows the release, the version in the text stays as written.
HISTORICAL_FILES = (
    "docs/integrators/README.md",
    "docs/integrators/library-acceptance.md",
    "docs/architecture/library-modules.md",
    "docs/conventions/shell-replacement-measures.md",
    "tools/release/README.md",
    "tools/release/size-budget.json",
    "tools/release/duplicate-packages.md",
)


class UsageError(Exception):
    """An invalid command line."""


def tracked_files(root):
    """Return the paths of the text files that git tracks, relative to the root."""
    done = subprocess.run(["git", "ls-files", "-z"], cwd=root, capture_output=True, check=True)
    names = [name for name in done.stdout.decode("utf-8", "surrogateescape").split("\0") if name]
    return [name for name in names if (root / name).is_file() and not (root / name).is_symlink()]


def read_text(path):
    """Return the text of a file, or None for a file that is binary, too large or not UTF-8."""
    if path.stat().st_size > MAXIMUM_BYTES:
        return None
    data = path.read_bytes()
    if b"\0" in data:
        return None
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return None


def whole_word(old):
    """Return the pattern of the old version as a whole word: not part of a longer number or name."""
    return re.compile(r"(?<![0-9A-Za-z_.])" + re.escape(old) + r"(?![0-9A-Za-z_]|\.[0-9])")


HEADER_VERSION = re.compile(r"^(.{0,8}Version:\s+)([0-9]+\.[0-9]+\.[0-9]+)(,\s+[0-9]{4}-[0-9]{2}-[0-9]{2})", re.MULTILINE)


def version_key(version):
    """Return the version `X.Y.Z` as a tuple of numbers that compares in the order of the versions."""
    return tuple(int(part) for part in version.split("."))


def bump_headers(text, old, new, older=True):
    """Change the version of every header line `Version:   X, DATE` whose version is older than NEW.

    A header is raised also when it names a release before OLD: a file added with the header of an
    older file, or left out of an earlier raise, would otherwise keep that version for good. A
    header that names NEW or a later version stays. With `older` false only OLD is raised, for the
    frozen copies of a corpus, which keep the header of the release they were copied from.
    """
    target = version_key(new)

    def raise_older(match):
        """Return the header line with NEW when its version is OLD or, with `older`, any older version."""
        found = match.group(2)
        if found == old or (older and version_key(found) < target):
            return match.group(1) + new + match.group(3)
        return match.group(0)

    return HEADER_VERSION.sub(raise_older, text)


def bump_cargo_manifest(text, old, new):
    """Change the package version and the version of the dependencies on paths of the repository."""
    lines = []
    for line in text.split("\n"):
        if line == f'version = "{old}"' or (f'version = "{old}"' in line and "path = " in line):
            line = line.replace(f'version = "{old}"', f'version = "{new}"')
        lines.append(line)
    return "\n".join(lines)


def bump_cargo_lock(text, old, new):
    """Change the version of the packages that have no source, that is the packages of the repository."""
    pattern = re.compile(r'(\[\[package\]\]\nname = "[^"]+"\nversion = ")' + re.escape(old) + r'("\n)(?!source = )')
    return pattern.sub(lambda match: match.group(1) + new + match.group(2), text)


def bump_package_lock(text, old, new):
    """Change the version of the package, the first version of package-lock.json, and of its root entry, the first version after "packages": {"": {."""
    first = re.compile(r'("version":\s*")' + re.escape(old) + '(")')
    root_entry = re.compile(r'("packages":\s*\{\s*"":\s*\{[^{}]*?"version":\s*")' + re.escape(old) + '(")', re.DOTALL)
    opening = first.search(text)
    if opening is not None and text[:opening.start()].count('"version"') == 0:
        text = text[:opening.start()] + opening.group(1) + new + opening.group(2) + text[opening.end():]
    return root_entry.sub(lambda match: match.group(1) + new + match.group(2), text, count=1)


def bump_words(text, old, new):
    """Change the old version as a whole word."""
    return whole_word(old).sub(new, text)


CURRENT_VERSION_MARK = re.compile(r"(<!-- current-version -->)([0-9]+\.[0-9]+\.[0-9]+)(<!-- /current-version -->)")


def bump_marks(text, new):
    """Change the version of every mark of the current version that names a release before NEW."""
    target = version_key(new)

    def raise_mark(match):
        """Return the mark with NEW when its version is older than NEW."""
        if version_key(match.group(2)) < target:
            return match.group(1) + new + match.group(3)
        return match.group(0)

    return CURRENT_VERSION_MARK.sub(raise_mark, text)


def is_test_data(name):
    """Tell whether a path is a file of test data, which holds recorded values that tests regenerate."""
    padded = "/" + name
    return any(part in padded or name.startswith(part.lstrip("/")) for part in TEST_DATA_DIRECTORIES)


def new_text(name, text, old, new):
    """Return the text of a file with the version raised by the rule of its kind."""
    if name == "CHANGELOG.md":
        return text
    base = name.rsplit("/", 1)[-1]
    result = bump_headers(text, old, new, older="/corpus/" not in "/" + name)
    if any(part in "/" + name for part in SKIPPED_PARTS) or base in OTHER_LOCK_FILES:
        return result
    if base == "Cargo.toml":
        return bump_cargo_manifest(result, old, new)
    if base == "Cargo.lock":
        return bump_cargo_lock(result, old, new)
    if base == "package-lock.json" or name == "website/package.json":
        return bump_package_lock(result, old, new)
    if is_test_data(name):
        return result
    result = bump_marks(result, new)
    if name.startswith("website/") or name in HISTORICAL_FILES:
        return result
    return bump_words(result, old, new)


def bump_changelog(text, old, new, date):
    """Turn the section Unreleased into the section of the new version and add the link of the comparison."""
    if f"## [{new}]" in text:
        return text
    heading = "## [Unreleased]"
    if heading not in text:
        raise UsageError("CHANGELOG.md has no section [Unreleased]")
    text = text.replace(heading, f"{heading}\n\n## [{new}] - {date}", 1)
    link = f"[{new}]: https://github.com/DanacoOfficial/danaco-nurt/compare/v{old}...v{new}"
    previous = f"[{old}]:"
    if previous in text:
        text = text.replace(previous, f"{link}\n{previous}", 1)
    unreleased = re.compile(r"^(\[Unreleased\]: .*/compare/)v" + re.escape(old) + r"(\.\.\.HEAD)$", re.MULTILINE)
    return unreleased.sub(lambda match: match.group(1) + "v" + new + match.group(2), text)


def changes(root, old, new, date):
    """Return the files to write as a list of (name, new text)."""
    result = []
    for name in tracked_files(root):
        path = root / name
        text = read_text(path)
        if text is None:
            continue
        if name == "CHANGELOG.md":
            changed = bump_headers(bump_changelog(text, old, new, date), old, new)
        else:
            changed = new_text(name, text, old, new)
        if changed != text:
            result.append((name, changed))
    return result


# The components that follow the version of Nurt: the file and the pattern of the version.
FOLLOWING_COMPONENTS = (
    ("Cargo.toml", r'(?m)^version = "([^"]+)"$'),
    ("packaging/windows-installer/Cargo.toml", r'(?m)^version = "([^"]+)"$'),
    ("bindings/dotnet/Directory.Build.props", r"<Version Condition=\"[^\"]*\">([^<]+)</Version>"),
    ("bindings/go/nurt.go", r'const Version = "([^"]+)"'),
    ("bindings/java/pom.xml", r"(?m)^  <version>([^<]+)</version>$"),
    ("bindings/java/nurt/src/main/java/pl/danacogroup/nurt/internal/ProcessBackend.java", r'CLIENT_VERSION = "([^"]+)"'),
    ("bindings/node/package.json", r'"version":\s*"([^"]+)"'),
    ("bindings/python/src/nurt/_version.py", r'__version__ = "([^"]+)"'),
    ("website/package.json", r'"version":\s*"([^"]+)"'),
)

# The components with a numbering of their own: the file and the pattern of the version.
OWN_COMPONENTS = (
    ("integrations/vscode/package.json", r'"version":\s*"([^"]+)"'),
    ("editors/tree-sitter-nurt/package.json", r'"version":\s*"([^"]+)"'),
    ("editors/tree-sitter-nurt/tree-sitter.json", r'"version":\s*"([^"]+)"'),
    ("packaging/windows-installer/setup.manifest", r'name="pl\.danaco-group\.nurt\.setup" version="([^"]+)"'),
)

COMPONENT_TABLE = re.compile(r"^\| `([^`]+)` \| `([^`]+)` \|", re.MULTILINE)


def found_version(root, name, pattern):
    """Return the version that a file holds by the pattern, or None for a file or a version that is missing."""
    path = root / name
    if not path.is_file():
        return None
    match = re.search(pattern, path.read_text(encoding="utf-8"))
    return match.group(1) if match else None


def component_problems(root, expected=None):
    """Return the problems of the versions of the components as a list of texts."""
    problems = []
    versions = {name: found_version(root, name, pattern) for name, pattern in FOLLOWING_COMPONENTS}
    for path in sorted((root / "bindings/node/npm").glob("*/package.json")):
        name = str(path.relative_to(root))
        versions[name] = found_version(root, name, r'"version":\s*"([^"]+)"')
    target = expected or versions.get("Cargo.toml")
    for name, version in versions.items():
        if version is None:
            problems.append(f"{name}: no version found")
        elif version != target:
            problems.append(f"{name}: version {version}, expected {target}")
    problems.extend(mark_problems(root, target))
    table = dict(COMPONENT_TABLE.findall(read_text(root / "CONTRIBUTING.md") or ""))
    for name, pattern in OWN_COMPONENTS:
        version = found_version(root, name, pattern)
        if version is None:
            problems.append(f"{name}: no version found")
        elif table.get(name) != version:
            problems.append(f"{name}: version {version}, but the table of CONTRIBUTING.md names {table.get(name)}")
    return problems


def mark_problems(root, expected):
    """Return a problem for every mark of the current version that does not name EXPECTED, outside the test data.

    A directory that git does not track has no marks to check.
    """
    problems = []
    if expected is None:
        return problems
    try:
        names = tracked_files(root)
    except subprocess.CalledProcessError:
        return problems
    for name in names:
        if is_test_data(name) or any(part in "/" + name for part in SKIPPED_PARTS):
            continue
        text = read_text(root / name)
        if text is None:
            continue
        for match in CURRENT_VERSION_MARK.finditer(text):
            if match.group(2) != expected:
                line = text.count("\n", 0, match.start()) + 1
                problems.append(f"{name}:{line}: the mark of the current version names {match.group(2)}, expected {expected}")
    return problems


def parse_arguments(argv):
    """Return (old, new, root, date, check, components) of the command line; with --components old holds the expected version or None."""
    if argv and argv[0] == "--components":
        expect, root, index = None, ROOT, 1
        while index < len(argv):
            if argv[index] in ("--expect", "--root") and index + 1 < len(argv):
                if argv[index] == "--expect":
                    expect = argv[index + 1]
                else:
                    root = Path(argv[index + 1])
                index += 2
            else:
                raise UsageError(f"unknown or incomplete option: {argv[index]}")
        return expect, None, root, None, False, True
    if len(argv) < 2 or not VERSION_PATTERN.match(argv[0]) or not VERSION_PATTERN.match(argv[1]):
        raise UsageError("expected the old and the new version as MAJOR.MINOR.PATCH")
    root, date, check = ROOT, datetime.date.today().isoformat(), False
    index = 2
    while index < len(argv):
        name = argv[index]
        if name == "--check":
            check = True
            index += 1
        elif name in ("--root", "--date") and index + 1 < len(argv):
            if name == "--root":
                root = Path(argv[index + 1])
            else:
                date = argv[index + 1]
            index += 2
        else:
            raise UsageError(f"unknown or incomplete option: {name}")
    return argv[0], argv[1], root, date, check, False


def main(argv):
    """Raise the version, print the files that changed and return the exit code of the script."""
    try:
        old, new, root, date, check, components = parse_arguments(argv[1:])
        if components:
            problems = component_problems(root, old)
            print("\n".join(problems) if problems else "the versions of the components agree")
            return 1 if problems else 0
        planned = changes(root, old, new, date)
    except UsageError as error:
        print(f"bump_version.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The exit code")[0].rstrip(), file=sys.stderr)
        return 2
    for name, text in planned:
        print(name)
        if not check:
            (root / name).write_text(text, encoding="utf-8")
    print(f"{len(planned)} file(s) {'to change' if check else 'changed'}")
    return 1 if check and planned else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
