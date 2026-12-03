# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/corpus/prepare/fetch_external.py
# Responsibility:   Download of public command data sets whose license does not allow their inclusion in the repository.
# Dependencies:     redact
# Author:           Danaco Official
# Version:          0.1.6, 2026-12-03
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Downloads command data sets that are measured but never committed.

Usage:
    python3 -I fetch_external.py OUTPUT_DIR

OUTPUT_DIR must be outside the repository. The program clones the sources at
the pinned revisions into `OUTPUT_DIR/sources` and writes command files in the
format of `tests/corpus/agent-commands` to `OUTPUT_DIR/agent-commands`. The
measure reads that directory like the corpus of the repository:

    shell-replacement --corpus OUTPUT_DIR --nurt PATH

| Source | Repository | Revision | License |
|---|---|---|---|
| nl2bash | https://github.com/TellinaTool/nl2bash | d6b9f5bdff45 | GPL-3.0 |
| intercode-nl2bash | https://github.com/princeton-nlp/intercode | c3e46d827cfc | MIT |
"""
import glob
import json
import os
import subprocess
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from redact import redact  # noqa: E402

SOURCES = [
    ("nl2bash", "https://github.com/TellinaTool/nl2bash", "d6b9f5bdff45"),
    ("intercode-nl2bash", "https://github.com/princeton-nlp/intercode", "c3e46d827cfc"),
]


def clone(name, url, revision, target):
    if not os.path.isdir(target):
        subprocess.run(["git", "clone", "--quiet", url, target], check=True)
    subprocess.run(["git", "-C", target, "checkout", "--quiet", revision], check=True)


def nl2bash(target):
    with open(os.path.join(target, "data", "bash", "all.cm"), encoding="utf-8", errors="replace") as handle:
        return [line.rstrip("\n") for line in handle]


def intercode(target):
    commands = []
    for path in sorted(glob.glob(os.path.join(target, "data", "nl2bash", "nl2bash_fs_*.json"))):
        with open(path, encoding="utf-8") as handle:
            commands += [entry["gold"] for entry in json.load(handle) if isinstance(entry.get("gold"), str)]
    return commands


def main():
    output = sys.argv[1]
    os.makedirs(os.path.join(output, "agent-commands"), exist_ok=True)
    readers = {"nl2bash": nl2bash, "intercode-nl2bash": intercode}
    for name, url, revision in SOURCES:
        target = os.path.join(output, "sources", name)
        clone(name, url, revision, target)
        counts = Counter()
        for command in readers[name](target):
            cleaned = redact(command)
            if cleaned is not None:
                counts[cleaned] += 1
        path = os.path.join(output, "agent-commands", name + ".jsonl")
        with open(path, "w", encoding="utf-8", newline="\n") as handle:
            for command, count in sorted(counts.items()):
                record = {"command": command, "shell": "bash", "os": "linux", "source": name, "count": count}
                handle.write(json.dumps(record, ensure_ascii=False) + "\n")
        print(name, len(counts), "commands")


if __name__ == "__main__":
    main()


# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
