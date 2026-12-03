# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/corpus/prepare/build_public.py
# Responsibility:   Extraction of commands and scripts from the public sources of the corpus.
# Dependencies:     redact
# Author:           Danaco Official
# Version:          0.1.6, 2026-12-03
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Builds the public part of the agent command corpus.

Usage:
    python3 -I build_public.py TLDR_DIR TERMINAL_BENCH_DIR COMMANDS_DIR SCRIPTS_DIR

TLDR_DIR is a checkout of tldr-pages/tldr (CC BY 4.0); TERMINAL_BENCH_DIR is a
checkout of laude-institute/terminal-bench (Apache-2.0). The program writes

- COMMANDS_DIR/tldr.jsonl: the example commands of the English pages of the
  platforms `common`, `linux`, `osx` and `windows`;
- COMMANDS_DIR/terminal-bench.jsonl: the commands of the `solution.yaml` files
  of the original tasks;
- SCRIPTS_DIR/terminal-bench/<task>.sh: the `solution.sh` files of the
  original tasks.

Records are sorted by shell and command; identical commands are merged with
their frequency.
"""
import json
import os
import re
import shutil
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from redact import redact  # noqa: E402

PLATFORMS = {"common": "any", "linux": "linux", "osx": "macos", "windows": "windows"}
EXAMPLE = re.compile(r"^`(.+)`$")
PLACEHOLDER = re.compile(r"\{\{(.*?)\}\}")
CMDLET = re.compile(r"^[A-Z][A-Za-z]+-[A-Za-z]+")


def plain(placeholder):
    """Replaces the content of a page placeholder with its first alternative."""
    text = placeholder.group(1)
    option = re.fullmatch(r"\[([^|\]]+)(?:\|[^\]]*)?\]", text)
    if option:
        return option.group(1)
    return text.split("|")[0] if re.fullmatch(r"[\w./-]+(\|[\w./-]+)+", text) else text


def write_records(path, counts):
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        for (shell, os_name, command), count in sorted(counts.items()):
            record = {"command": command, "shell": shell, "os": os_name, "source": os.path.splitext(os.path.basename(path))[0], "count": count}
            handle.write(json.dumps(record, ensure_ascii=False) + "\n")


def tldr(root, out_dir):
    counts = Counter()
    for platform, os_name in PLATFORMS.items():
        directory = os.path.join(root, "pages", platform)
        if not os.path.isdir(directory):
            continue
        for name in sorted(os.listdir(directory)):
            if not name.endswith(".md"):
                continue
            with open(os.path.join(directory, name), encoding="utf-8") as handle:
                for line in handle:
                    match = EXAMPLE.match(line.strip())
                    if not match:
                        continue
                    command = PLACEHOLDER.sub(plain, match.group(1)).strip()
                    command = redact(command)
                    if command is None:
                        continue
                    if platform == "windows":
                        shell = "pwsh" if CMDLET.match(command) else "cmd"
                    else:
                        shell = "bash"
                    counts[(shell, os_name, command)] += 1
    write_records(os.path.join(out_dir, "tldr.jsonl"), counts)
    return len(counts)


def terminal_bench(root, out_dir, scripts_dir):
    counts = Counter()
    tasks = os.path.join(root, "original-tasks")
    scripts = 0
    os.makedirs(os.path.join(scripts_dir, "terminal-bench"), exist_ok=True)
    for task in sorted(os.listdir(tasks)):
        directory = os.path.join(tasks, task)
        script = os.path.join(directory, "solution.sh")
        if os.path.isfile(script):
            shutil.copyfile(script, os.path.join(scripts_dir, "terminal-bench", task + ".sh"))
            scripts += 1
        yaml_path = os.path.join(directory, "solution.yaml")
        if not os.path.isfile(yaml_path):
            continue
        with open(yaml_path, encoding="utf-8") as handle:
            text = handle.read()
        for match in re.finditer(r"^\s*-?\s*command:\s*(?:\|[-+]?\n((?:[ \t]+.*\n?)+)|(.+))$", text, re.MULTILINE):
            block, inline = match.group(1), match.group(2)
            if block is not None:
                lines = block.splitlines()
                indent = min(len(l) - len(l.lstrip()) for l in lines if l.strip())
                command = "\n".join(l[indent:] for l in lines)
            else:
                command = inline.strip().strip("'\"")
            command = redact(command)
            if command is not None:
                counts[("bash", "linux", command)] += 1
    write_records(os.path.join(out_dir, "terminal-bench.jsonl"), counts)
    return len(counts), scripts


def main():
    tldr_dir, bench_dir, commands_dir, scripts_dir = sys.argv[1:5]
    os.makedirs(commands_dir, exist_ok=True)
    os.makedirs(scripts_dir, exist_ok=True)
    print("tldr:", tldr(tldr_dir, commands_dir), "commands")
    commands, scripts = terminal_bench(bench_dir, commands_dir, scripts_dir)
    print("terminal-bench:", commands, "commands,", scripts, "scripts")


if __name__ == "__main__":
    main()


# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
