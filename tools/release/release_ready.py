#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/release_ready.py
# Responsibility:   Checks that the work of a release is complete before its full check: the version of every component, the section of the changelog, the version and the revision of the website and the entry of the release on the release pages of the website.
# Dependencies:     tools/release/bump_version.py
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-14
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Check that the work of a release is complete before its full check.

The full check of a release (.github/workflows/release-check.yml) runs once, after
the fixes are merged into the release branch and the branch carries the updates of
the release: the version of every component, the section of the changelog, the
website and the documentation. The release command (tools/release/release.sh) runs
this script before it opens the pull request into main and starts the check, and the
job Pending status of the workflow runs it before any other job, so a release branch
whose work is not complete never starts the full check.

The checks:

  - the version of the workspace in Cargo.toml is the version of the release, and
    every component that follows it has the same version
    (bump_version.py --components --expect VERSION);
  - CHANGELOG.md has the section `## [VERSION] - YYYY-MM-DD` with at least one entry;
  - website/config/site.ts names the version, the date of the section of the
    changelog and the revision vVERSION;
  - the release pages of the website (website/src/content/pages/<language>/project/
    releases.mdx) name the version in their first entry, marked as current.

Usage:

  release_ready.py VERSION [--root DIR]

The exit code is 0 when the work is complete, 1 when a check fails (every problem is
printed) and 2 on a usage error.
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
VERSION_PATTERN = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
RELEASE_PAGES = (
    "website/src/content/pages/en/project/releases.mdx",
    "website/src/content/pages/pl/project/releases.mdx",
)


def read(root, name, problems):
    """Return the text of a file of the repository, or None with a problem when it is missing."""
    path = root / name
    if not path.is_file():
        problems.append(f"{name} is missing")
        return None
    return path.read_text(encoding="utf-8")


def check_workspace(root, version, problems):
    """Check the version of the workspace and of the components that follow it."""
    text = read(root, "Cargo.toml", problems)
    if text is None:
        return
    found = re.search(r'(?m)^\[workspace\.package\][^\[]*?^version = "([^"]+)"$', text)
    if not found or found.group(1) != version:
        named = found.group(1) if found else "no version"
        problems.append(f"Cargo.toml has the version {named}, not {version}; run the version step of tools/release/release.sh")
        return
    script = root / "tools" / "release" / "bump_version.py"
    done = subprocess.run(
        [sys.executable, "-I", str(script), "--components", "--expect", version, "--root", str(root)],
        capture_output=True,
        text=True,
        check=False,
    )
    if done.returncode != 0:
        detail = (done.stdout + done.stderr).strip() or f"exit code {done.returncode}"
        problems.append(f"the versions of the components do not agree: {detail}")


def changelog_date(root, version, problems):
    """Return the date of the section of the version in the changelog, or None with a problem."""
    text = read(root, "CHANGELOG.md", problems)
    if text is None:
        return None
    heading = re.search(r"(?m)^## \[" + re.escape(version) + r"\] - ([0-9]{4}-[0-9]{2}-[0-9]{2})$", text)
    if not heading:
        problems.append(f"CHANGELOG.md has no section ## [{version}] - YYYY-MM-DD")
        return None
    rest = text[heading.end():]
    following = re.search(r"(?m)^## \[", rest)
    section = rest[: following.start()] if following else rest
    if not re.search(r"(?m)^- \S", section):
        problems.append(f"the section [{version}] of CHANGELOG.md has no entry")
    return heading.group(1)


def check_site(root, version, date, problems):
    """Check the version, the date and the revision that website/config/site.ts names."""
    name = "website/config/site.ts"
    text = read(root, name, problems)
    if text is None:
        return
    found = re.search(r"version: '([^']+)'", text)
    if not found or found.group(1) != version:
        problems.append(f"{name} names the version {found.group(1) if found else 'none'}, not {version}")
    found = re.search(r"releaseDate: '([^']+)'", text)
    if date and (not found or found.group(1) != date):
        problems.append(f"{name} names the release date {found.group(1) if found else 'none'}, not {date} of CHANGELOG.md")
    found = re.search(r"const sourceRef = '([^']+)'", text)
    if not found or found.group(1) != f"v{version}":
        problems.append(f"{name} names the revision {found.group(1) if found else 'none'}, not v{version}")


def check_release_pages(root, version, problems):
    """Check that the first entry of every release page is the version, marked as current."""
    for name in RELEASE_PAGES:
        text = read(root, name, problems)
        if text is None:
            continue
        entry = re.search(r"\{\s*label: '[^']*',\s*title: '([^']*)',(.*?)\n    \}", text, re.DOTALL)
        if not entry or not re.search(r"(?<![0-9.])" + re.escape(version) + r"(?![0-9])", entry.group(1)):
            problems.append(f"the first entry of {name} is not the version {version}")
        elif "current: true" not in entry.group(2):
            problems.append(f"the entry of the version {version} in {name} is not marked as current")


def problems_of(root, version):
    """Return the problems that keep the release branch from its full check."""
    problems = []
    check_workspace(root, version, problems)
    date = changelog_date(root, version, problems)
    check_site(root, version, date, problems)
    check_release_pages(root, version, problems)
    return problems


def main(argv=None):
    """Run the checks for the version of the command line and print the problems."""
    parser = argparse.ArgumentParser(description="Check that the work of a release is complete before its full check.")
    parser.add_argument("version")
    parser.add_argument("--root", type=Path, default=ROOT)
    arguments = parser.parse_args(argv)
    if not VERSION_PATTERN.match(arguments.version):
        print(f"release_ready: the version {arguments.version} is not X.Y.Z", file=sys.stderr)
        return 2
    problems = problems_of(arguments.root.resolve(), arguments.version)
    for problem in problems:
        print(f"release_ready: {problem}", file=sys.stderr)
    if problems:
        print(f"release_ready: the work of the release {arguments.version} is not complete; the full check does not start", file=sys.stderr)
        return 1
    print(f"release_ready: the work of the release {arguments.version} is complete")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
