#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/help_data
# Responsibility:   Writes the help texts of the builtins of bash into a data file of the interpreter.
# Dependencies:     /usr/bin/bash
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Writes the help texts of the builtins of bash.

The builtin ``help`` and the option ``--help`` of the builtins print the texts
of bash. The texts are stored in the source tree as one file: a line
``%%%% TOPIC`` starts the text that ``help TOPIC`` prints, the topic ``*`` holds
the list that ``help`` prints without arguments. Run the program again after a
change of the reference bash::

    python3 -I tools/shcompat/help_data.py
"""

import os
import re
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TARGET = os.path.join(
    ROOT, "crates", "nurt-shcompat", "src", "runtime", "builtins", "help.txt"
)
BASH = "/usr/bin/bash"
ENVIRONMENT = {"LC_ALL": "C", "PATH": "/usr/bin:/bin", "COLUMNS": "80"}


def run_bash(*arguments):
    """Runs the reference bash and returns its standard output."""
    result = subprocess.run(
        [BASH, "-c", *arguments],
        env=ENVIRONMENT,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return result.stdout.decode("utf-8")


def main():
    """Writes the file with the texts of all topics."""
    names = run_bash("compgen -A helptopic").split("\n")
    names = [name for name in names if name]
    parts = ["%%%% *\n" + run_bash("help")]
    for name in names:
        # A topic name that holds `[`, `]`, `*` or `?` is quoted for the pattern.
        quoted = re.sub(r"([*?\[\]\\])", r"\\\1", name)
        text = run_bash('help "$1"', "help", quoted)
        if not text:
            raise SystemExit("no text for the topic %r" % name)
        parts.append("%%%% " + name + "\n" + text)
    with open(TARGET, "w", encoding="utf-8") as handle:
        handle.write("".join(parts))
    print("wrote %d topics to %s" % (len(names), TARGET))


if __name__ == "__main__":
    main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
