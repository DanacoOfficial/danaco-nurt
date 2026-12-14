#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/completions.py
# Responsibility:   Loads the completion scripts of bash-completion with bash and with the interpreter and compares what they define.
# Dependencies:     python3 (standard library only), /usr/bin/bash, bash-completion
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Compares the definitions that the completion scripts make.

Each file of ``/usr/share/bash-completion/completions`` is sourced after the
main script ``bash_completion`` in a new process, with a scratch home
directory. The tool then prints the sorted list of the completion
specifications (``complete -p``), the list of function names and the text of
every function (``declare -f``). The output of bash and of the interpreter
must be equal. The scripts only define functions and specifications.

Usage::

    completions.py --shell PATH_TO_EXAMPLE_SHELL [--limit N] [--list-differences]
"""

import argparse
import concurrent.futures
import glob
import os
import subprocess
import sys
import tempfile

BASH = "/usr/bin/bash"
MAIN = "/usr/share/bash-completion/bash_completion"
DIRECTORY = "/usr/share/bash-completion/completions"
TIMEOUT = 60

PROGRAM = (
    'source "$1"; source "$2" 2>/dev/null; '
    "complete -p | sort; declare -F | sort; declare -f"
)


def run(command, home):
    """Runs a command line and returns (status, stdout)."""
    env = {"PATH": "/usr/bin:/bin", "LC_ALL": "C", "HOME": home, "TERM": "dumb"}
    try:
        process = subprocess.run(
            command,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            env=env,
            cwd=home,
            timeout=TIMEOUT,
            check=False,
        )
        return process.returncode, process.stdout.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return 124, "timeout"


def check(shell, path):
    """Compares the two shells for one completion file."""
    with tempfile.TemporaryDirectory(prefix="nurt-compl-") as home:
        ref = run([BASH, "-c", PROGRAM, "bash", MAIN, path], home)
        ours = run([shell, "bash", "-c", PROGRAM, "bash", MAIN, path], home)
    return path, ref, ours


def first_difference(left, right):
    """Returns the first line where two texts differ."""
    for a, b in zip(left.splitlines(), right.splitlines(), strict=False):
        if a != b:
            return a[:160], b[:160]
    return (f"{len(left.splitlines())} lines", f"{len(right.splitlines())} lines")


def main():
    """Compares the completion scripts loaded by the reference shell and by the interpreter and prints the summary."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--shell", required=True)
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--list-differences", action="store_true")
    arguments = parser.parse_args()
    paths = sorted(glob.glob(os.path.join(DIRECTORY, "*")))
    if arguments.limit:
        paths = paths[: arguments.limit]
    same = 0
    different = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        for path, ref, ours in pool.map(lambda p: check(arguments.shell, p), paths):
            if ref == ours:
                same += 1
            else:
                different.append((path, ref, ours))
    print(f"completion files: {len(paths)}")
    print(f"  same definitions: {same}")
    print(f"  different:        {len(different)}")
    if arguments.list_differences:
        for path, ref, ours in different[:60]:
            print(f"DIFF {path}: status {ref[0]} / {ours[0]}")
            a, b = first_difference(ref[1], ours[1])
            print(f"    ref : {a}")
            print(f"    ours: {b}")
    return 1 if different else 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
