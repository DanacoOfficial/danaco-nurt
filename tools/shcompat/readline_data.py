#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/readline_data
# Responsibility:   Writes the default key bindings and variables of the line editor of bash into data files.
# Dependencies:     /usr/bin/bash
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Writes the default key bindings and variables of the line editor of bash.

The interpreter prints the same tables for ``bind -p``, ``bind -P``, ``bind -v``
and ``bind -V`` as bash does, so the tables of a real bash 5 are stored in the
source tree: one file per key map with the lines ``"keys": function`` that
``bind -m MAP -p`` prints, and the file of the variables that ``bind -v``
prints. Run the program again after a change of the reference bash::

    python3 -I tools/shcompat/readline_data.py
"""

import os
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TARGET = os.path.join(ROOT, "crates", "nurt-shcompat", "src", "runtime", "readline", "data")
BASH = "/usr/bin/bash"
MAPS = ["emacs", "emacs-meta", "emacs-ctlx", "vi-insert", "vi-command"]


def run_bash(script):
    """Runs a script with the reference bash and returns its standard output."""
    environment = {"LC_ALL": "C", "INPUTRC": "/dev/null", "PATH": "/usr/bin:/bin"}
    result = subprocess.run(
        [BASH, "-c", script],
        env=environment,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return result.stdout.decode("utf-8", "surrogateescape")


def write(name, text):
    """Writes one data file."""
    os.makedirs(TARGET, exist_ok=True)
    with open(os.path.join(TARGET, name), "w", encoding="utf-8") as handle:
        handle.write(text)


def main():
    """Writes the key maps and the variables."""
    for name in MAPS:
        text = run_bash("bind -m %s -p" % name)
        lines = [line for line in text.split("\n") if line.startswith('"')]
        write(name + ".txt", "\n".join(lines) + "\n")
    variables = run_bash("bind -v")
    write("variables.txt", variables)
    print("wrote %d key maps and the variables to %s" % (len(MAPS), TARGET))


if __name__ == "__main__":
    main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
