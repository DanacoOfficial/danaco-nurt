# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/corpus/prepare/extract_transcripts.py
# Responsibility:   Extraction of Bash and PowerShell tool commands from Danaco Code CLI transcripts.
# Dependencies:     redact
# Author:           Danaco Official
# Version:          0.1.6, 2026-12-03
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Extracts the commands of the Bash and PowerShell tools from transcripts.

Usage:
    python3 -I extract_transcripts.py TRANSCRIPT_ROOT OUTPUT.jsonl

TRANSCRIPT_ROOT contains `<account>/projects/**/*.jsonl` files of Danaco Code
CLI. A `tool_use` entry of a tool whose name contains `bash` or `powershell`
and whose input has the text field `command` is one corpus record. Commands
are cleaned with `redact.redact`, identical commands are merged with their
frequency, and the records are written sorted by shell and command as JSON
Lines with the members `command`, `shell`, `os`, `source`, `count`.
"""
import glob
import json
import os
import re
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from redact import redact  # noqa: E402

SOURCE = "transcripts"
TOOL_NAME = re.compile(r"bash|powershell|pwsh", re.IGNORECASE)


def shell_of(tool_name, tool_input):
    declared = tool_input.get("shell")
    if isinstance(declared, str) and re.search(r"powershell|pwsh", declared, re.IGNORECASE):
        return "pwsh"
    if re.search(r"powershell|pwsh", tool_name, re.IGNORECASE):
        return "pwsh"
    return "bash"


def main():
    root, output = sys.argv[1], sys.argv[2]
    counts = Counter()
    dropped = 0
    files = sorted(glob.glob(os.path.join(root, "*", "projects", "**", "*.jsonl"), recursive=True))
    for path in files:
        with open(path, "r", encoding="utf-8", errors="replace") as handle:
            for line in handle:
                if '"tool_use"' not in line:
                    continue
                try:
                    entry = json.loads(line)
                except ValueError:
                    continue
                if entry.get("type") != "assistant":
                    continue
                content = (entry.get("message") or {}).get("content")
                if not isinstance(content, list):
                    continue
                for item in content:
                    if not isinstance(item, dict) or item.get("type") != "tool_use":
                        continue
                    name = item.get("name") or ""
                    tool_input = item.get("input")
                    if not TOOL_NAME.search(name) or not isinstance(tool_input, dict):
                        continue
                    command = tool_input.get("command")
                    if not isinstance(command, str) or not command.strip():
                        continue
                    cleaned = redact(command)
                    if cleaned is None:
                        dropped += 1
                        continue
                    counts[(shell_of(name, tool_input), cleaned)] += 1
    with open(output, "w", encoding="utf-8", newline="\n") as handle:
        for (shell, command), count in sorted(counts.items()):
            record = {"command": command, "shell": shell, "os": "linux", "source": SOURCE, "count": count}
            handle.write(json.dumps(record, ensure_ascii=False) + "\n")
    print(f"{len(files)} files, {len(counts)} unique commands, {sum(counts.values())} calls, {dropped} dropped")


if __name__ == "__main__":
    main()


# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
