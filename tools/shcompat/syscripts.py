#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/syscripts.py
# Responsibility:   Checks that the interpreter reads every shell script of the system as the reference shells do.
# Dependencies:     python3 (standard library only), /usr/bin/bash, /usr/bin/dash
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Compares the syntax check of the interpreter with that of bash and dash.

The tool collects the shell scripts of the system (package scripts, files of
``/etc``, scripts under ``/usr``), decides the dialect of each from its first
line, and runs ``-n`` (read without running) with the reference shell and with
the interpreter. Nothing is executed and nothing is written: a script is only
read. A script that the reference shell reads and the interpreter rejects is a
defect; a script that the interpreter reads and the reference rejects is
counted as lenient.

Usage::

    syscripts.py --shell PATH_TO_EXAMPLE_SHELL [--list-differences] [--limit N]

Exit status: 0 when no script is rejected by the interpreter alone, 1 otherwise.
"""

import argparse
import concurrent.futures
import glob
import os
import subprocess
import sys

BASH = "/usr/bin/bash"
DASH = "/usr/bin/dash"
TIMEOUT = 20

PATTERNS = [
    "/var/lib/dpkg/info/*.preinst",
    "/var/lib/dpkg/info/*.postinst",
    "/var/lib/dpkg/info/*.prerm",
    "/var/lib/dpkg/info/*.postrm",
    "/var/lib/dpkg/info/*.config",
    "/etc/profile",
    "/etc/bash.bashrc",
    "/etc/profile.d/*",
    "/etc/init.d/*",
    "/etc/cron.*/*",
    "/etc/network/**/*",
    "/etc/kernel/**/*",
    "/etc/apt/apt.conf.d/*",
    "/etc/default/*",
    "/etc/skel/.*",
    "/etc/bash_completion.d/*",
    "/usr/share/debconf/*",
    "/usr/share/bash-completion/**/*",
    "/usr/lib/**/*.sh",
    "/usr/lib/*/*",
    "/usr/share/**/*.sh",
    "/usr/bin/*",
    "/usr/sbin/*",
    "/sbin/*",
    "/lib/**/*.sh",
]


def first_line(path):
    """Returns the first line of a regular text file, or None."""
    try:
        if not os.path.isfile(path) or os.path.islink(path) and not os.path.exists(path):
            return None
        with open(path, "rb") as handle:
            head = handle.read(256)
    except OSError:
        return None
    if b"\0" in head:
        return None
    return head.split(b"\n", 1)[0].decode("utf-8", "replace")


def dialect_of(path, line):
    """Returns "bash", "sh" or None for a file that is no shell script."""
    if line.startswith("#!"):
        words = line[2:].split()
        if not words:
            return None
        program = os.path.basename(words[0])
        if program == "env" and len(words) > 1:
            program = os.path.basename(words[1:][0] if not words[1].startswith("-") else words[-1])
        if program == "bash":
            return "bash"
        if program in ("sh", "dash", "ash"):
            return "sh"
        return None
    # Without a shebang: files that the system sources, written in sh.
    base = path
    if base.startswith("/etc/") or "/dpkg/info/" in base or "/usr/share/debconf/" in base:
        if "/bash_completion" in base or "bash-completion" in base or base.endswith("bashrc"):
            return "bash"
        return "sh"
    return None


def collect():
    """Lists the candidate files of the system, without duplicates."""
    seen = set()
    for pattern in PATTERNS:
        for path in glob.glob(pattern, recursive=True, include_hidden=True):
            real = os.path.realpath(path)
            if real in seen or not os.path.isfile(real):
                continue
            seen.add(real)
            yield real


def check(shell, path):
    """Runs the reference and the interpreter; returns the record of a file."""
    line = first_line(path)
    if line is None:
        return None
    dialect = dialect_of(path, line)
    if dialect is None:
        return None
    reference = [BASH, "-n", path] if dialect == "bash" else [DASH, "-n", path]
    if dialect == "sh" and not os.path.exists(DASH):
        reference = [BASH, "--posix", "-n", path]
    ours = [shell, dialect, "-n", path]
    env = {"PATH": "/usr/bin:/bin", "LC_ALL": "C", "HOME": "/nonexistent"}
    result = {}
    for key, command in (("ref", reference), ("ours", ours)):
        try:
            process = subprocess.run(
                command,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                env=env,
                timeout=TIMEOUT,
                check=False,
            )
            result[key] = (process.returncode, process.stderr.decode("utf-8", "replace")[:300])
        except subprocess.TimeoutExpired:
            result[key] = (124, "timeout")
    return {"path": path, "dialect": dialect, **result}


def main():
    """Checks every shell script of the system with the reference shell and the interpreter and prints the summary."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--shell", required=True)
    parser.add_argument("--list-differences", action="store_true")
    parser.add_argument("--limit", type=int, default=0)
    arguments = parser.parse_args()
    paths = sorted(collect())
    if arguments.limit:
        paths = paths[: arguments.limit]
    records = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        for record in pool.map(lambda p: check(arguments.shell, p), paths):
            if record is not None:
                records.append(record)
    both_ok = [r for r in records if r["ref"][0] == 0 and r["ours"][0] == 0]
    both_bad = [r for r in records if r["ref"][0] != 0 and r["ours"][0] != 0]
    rejected = [r for r in records if r["ref"][0] == 0 and r["ours"][0] != 0]
    lenient = [r for r in records if r["ref"][0] != 0 and r["ours"][0] == 0]
    print(f"files checked:                 {len(records)}")
    print(f"  read by both:                {len(both_ok)}")
    print(f"  rejected by both:            {len(both_bad)}")
    print(f"  rejected by the interpreter: {len(rejected)}")
    print(f"  read only by the interpreter:{len(lenient)}")
    for kind, rows in (("REJECTED", rejected), ("LENIENT", lenient)):
        if rows and arguments.list_differences:
            for r in rows:
                print(f"{kind} [{r['dialect']}] {r['path']}")
                print(f"    ref : {r['ref'][0]} {r['ref'][1].strip()[:200]}")
                print(f"    ours: {r['ours'][0]} {r['ours'][1].strip()[:200]}")
    return 1 if rejected else 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
