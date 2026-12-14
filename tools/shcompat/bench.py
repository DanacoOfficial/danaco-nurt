#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/bench
# Responsibility:   Measures the start and the run of typical scripts of the interpreter against bash.
# Dependencies:     /usr/bin/bash, hyperfine, examples/shell
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Measures the interpreter against bash on typical scripts.

The program runs each script with ``hyperfine`` under bash and under the
interpreter (the example program ``shell``, built with the release profile for
a meaningful result) and prints the mean times and their ratio. The threshold
is a ratio of 2.0 and, for the start of the shell, an extra 5 ms; the exit
status is 1 when a script is slower than that.

Usage::

    python3 -I tools/shcompat/bench.py --shell PATH_OF_EXAMPLE_SHELL [--runs N]
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

BASH = "/usr/bin/bash"
HYPERFINE = shutil.which("hyperfine") or "/danaco-nexus/danaco-programs/bin/hyperfine"
RATIO_LIMIT = 2.0
START_EXTRA_LIMIT = 0.005

SCRIPTS = {
    "start": ":",
    "arithmetic_loop": "for ((i=0;i<20000;i++)); do :; done",
    "while_counter": "i=0; while [ $i -lt 5000 ]; do i=$((i+1)); done",
    "function_calls": "f() { return 0; }; for i in $(seq 1 5000); do f $i; done",
    "string_operations": 's=abcdefghij; for i in $(seq 1 3000); do t=${s^^}; u=${t:2:3}; v=${s//e/E}; done',
    "array_operations": "a=(); for i in $(seq 1 3000); do a+=($i); done; echo ${#a[@]} >/dev/null",
    "assoc_operations": "declare -A m; for i in $(seq 1 2000); do m[k$i]=$i; done; echo ${#m[@]} >/dev/null",
    "external_commands": "for i in $(seq 1 60); do /bin/true; done",
    "pipeline_read": "seq 1 5000 | while read -r x; do :; done",
    "command_substitution": "for i in $(seq 1 100); do x=$(echo $i); done",
    "case_and_test": 'for i in $(seq 1 5000); do case $i in 1*) :;; 2*) :;; *) [[ $i == 9* ]];; esac; done',
    "printf_loop": "for i in $(seq 1 2000); do printf '%s %d\\n' abc $i; done >/dev/null",
}


def parse_script_file(directory):
    """Writes a large script for the parse time and returns its path."""
    path = os.path.join(directory, "large.sh")
    lines = []
    for index in range(4000):
        lines.append("if [ %d -gt 0 ]; then x=$((%d + 1)); fi" % (index, index))
        lines.append("f%d() { local a=$1; echo \"$a\" >/dev/null; }" % index)
    lines.append("exit 0")
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines) + "\n")
    return path


def measure(command, runs):
    """Runs hyperfine for one command and returns the mean time in seconds."""
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as handle:
        report = handle.name
    try:
        subprocess.run(
            [HYPERFINE, "--warmup", "2", "--runs", str(runs), "--shell=none",
             "--export-json", report, "--ignore-failure"] + [command],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )
        with open(report, encoding="utf-8") as handle:
            return json.load(handle)["results"][0]["mean"]
    finally:
        os.unlink(report)


def main():
    """Measures every script and prints the table."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--shell", required=True, help="path of the example program `shell`")
    parser.add_argument("--runs", type=int, default=10)
    arguments = parser.parse_args()
    candidate = os.path.abspath(arguments.shell)
    directory = tempfile.mkdtemp(prefix="nurt-bench-")
    failures = 0
    try:
        scripts = dict(SCRIPTS)
        large = parse_script_file(directory)
        print("%-22s %10s %10s %7s" % ("script", "bash [ms]", "nurt [ms]", "ratio"))
        for name, body in list(scripts.items()) + [("parse_large_file", None)]:
            if body is None:
                reference_command = "%s %s" % (BASH, large)
                candidate_command = "%s bash %s" % (candidate, large)
            else:
                path = os.path.join(directory, name + ".sh")
                with open(path, "w", encoding="utf-8") as handle:
                    handle.write(body + "\n")
                reference_command = "%s %s" % (BASH, path)
                candidate_command = "%s bash %s" % (candidate, path)
            reference = measure(reference_command, arguments.runs)
            ours = measure(candidate_command, arguments.runs)
            ratio = ours / reference if reference else float("inf")
            limit = reference * RATIO_LIMIT + (START_EXTRA_LIMIT if name == "start" else 0)
            verdict = "ok" if ours <= limit else "SLOW"
            if verdict != "ok":
                failures += 1
            print("%-22s %10.2f %10.2f %7.2f %s" % (name, reference * 1000, ours * 1000, ratio, verdict))
    finally:
        shutil.rmtree(directory, ignore_errors=True)
    print("slower than the threshold: %d" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
