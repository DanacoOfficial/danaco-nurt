#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/activity/activity_map.py
# Responsibility:   Counts what agents do in the transcripts of sessions: the tool calls, the programs of the shell commands and the commands of Nurt, with the characters of their results.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.9, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Count the actions of agents in the transcripts of sessions.

A transcript is a JSONL file of a session of Danaco Code CLI. The script reads the calls of
tools and their results and counts, for every session or for all of them:

  - the calls by tool, with the characters of their results;
  - the calls of Nurt by shape: a command of Nurt, a program run without a shell and a
    shell command that runs in `run ["bash","-c", ...]`;
  - the programs of the shell commands (of the tools Bash and PowerShell and of the shell
    commands inside Nurt): the number of commands, the number of calls and the characters of
    the results of those calls, split at the pipes, the lists and the substitutions.

The content of the commands and of the results is not written: only names and numbers.

Usage:

  activity_map.py [--session PREFIX] [--root DIR] [--format markdown|json] [--minimum PERCENT]

  --session  count only the transcripts whose file name starts with PREFIX
  --root     a directory or a glob of directories of transcripts (repeatable); required,
             so that no path of a host is built into the tool
  --format   markdown (default) or json
  --minimum  list a program in the table of the gaps only when it takes at least this
             percent of the shell calls (default 1.0)

The exit code is 0 on success and 2 on a usage error.
"""

import collections
import glob
import json
import re
import sys
from pathlib import Path

SHELL_TOOLS = ("Bash", "PowerShell")
NURT_TOOL = "Nurt"
HEREDOC = re.compile(r"<<-?\s*['\"]?(\w+)['\"]?[^\n]*\n.*?\n\s*\1\b", re.DOTALL)
QUOTED = re.compile(r"'[^']*'|\"(?:\\.|[^\"\\])*\"")
REDIRECTION = re.compile(r"[0-9]*>&[0-9-]+|&>>?|[0-9]*>>?\s*/dev/null")
SEPARATORS = re.compile(r"\|\||&&|[|;&\n]|\$\(|`|\(|\)")
ASSIGNMENT = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*=")
WRAPPERS = {"sudo", "env", "time", "nohup", "exec", "command", "builtin", "nice"}
LEADING = {"if", "then", "else", "elif", "while", "until", "do", "{", "!"}
KEYWORDS = {
    "fi", "for", "done", "case", "esac", "in", "}", "[", "[[", "]]", "cd", "export", "set", "unset", "source", ".", "exit",
    "return", "wait", "local", "shift", "trap", ":", "break", "continue",
}
NURT_SHELL = re.compile(r'run\s*\[\s*"(?:ba|z|da)?sh"\s*,\s*"-c"\s*,\s*("(?:\\.|[^"\\])*")')
NURT_RUN = re.compile(r'(?:^|\n)\s*run\s*\[\s*"([^"]+)"')
NURT_WORD = re.compile(r"(?:^|\n)\s*(?:\|>\s*)?([a-z][a-z0-9_.]*)")

# The programs that shell commands use, the command of Nurt that takes the place of each and
# whether that command exists in 0.1.9 ("exists") or the replacement is missing ("gap").
NURT_EQUIVALENT = {
    "grep": ("search", "exists"), "rg": ("search", "exists"), "sed": ("lines, replace, edit", "exists"),
    "awk": ("split, select, summarize", "gap"), "jq": ("query", "exists"), "find": ("find", "exists"),
    "wc": ("count, info", "exists"), "sort": ("sort", "exists"), "uniq": ("distinct, group", "exists"),
    "head": ("first, lines", "exists"), "tail": ("last, lines", "exists"), "cat": ("read", "exists"),
    "ls": ("list", "exists"), "cut": ("split, select", "exists"), "tr": ("replace", "exists"),
    "xargs": ("each", "exists"), "tee": ("write", "exists"), "diff": ("diff", "exists"),
    "git": ("git.*", "exists"), "cargo": ("run with the summary of the result", "gap"),
    "python3": ("eval, evaluate, summarize", "gap"), "python": ("eval, evaluate, summarize", "gap"),
    "python -c": ("eval, evaluate, summarize", "gap"), "python (heredoc)": ("eval, evaluate, summarize", "gap"),
    "bash": ("run", "exists"), "sh": ("run", "exists"), "rm": ("remove", "exists"), "mv": ("move", "exists"),
    "cp": ("copy", "exists"), "mkdir": ("create", "exists"), "chmod": ("attributes", "exists"),
    "touch": ("create, attributes", "exists"), "echo": ("write", "exists"), "printf": ("write", "exists"),
    "sleep": ("retry, jobs wait", "exists"), "date": ("evaluate", "exists"), "stat": ("info", "exists"),
    "sha256sum": ("hash", "exists"), "du": ("list, summarize", "exists"), "df": ("system", "exists"),
    "ps": ("system", "exists"), "kill": ("stop", "exists"), "pkill": ("stop", "exists"),
    "curl": ("net.*", "exists"), "gh": ("run with the summary of the result", "gap"),
    "npm": ("run with the summary of the result", "gap"), "pytest": ("run with the summary of the result", "gap"),
    "shellcheck": ("run with the summary of the result", "gap"), "tar": ("archive.*", "exists"),
    "unzip": ("archive.*", "exists"), "realpath": ("info", "exists"), "basename": ("evaluate, parse", "exists"),
    "dirname": ("evaluate, parse", "exists"), "which": ("info", "exists"), "test": ("info, assert", "exists"),
    "bun": ("run with the summary of the result", "gap"), "tsc": ("run with the summary of the result", "gap"),
    "eslint": ("run with the summary of the result", "gap"), "go": ("run with the summary of the result", "gap"),
    "make": ("run with the summary of the result", "gap"), "mypy": ("run with the summary of the result", "gap"),
    "ruff": ("run with the summary of the result", "gap"), "seq": ("evaluate, range", "exists"),
    "node": ("run with the summary of the result", "gap"), "less": ("read", "exists"), "nl": ("lines", "exists"),
    "ln": ("create", "exists"), "readlink": ("info", "exists"), "tput": ("none", "gap"), "timeout": ("run", "exists"),
}


class UsageError(Exception):
    """An invalid command line."""


def text_length(content):
    """Return the number of characters of the content of a tool result."""
    if isinstance(content, str):
        return len(content)
    if isinstance(content, list):
        return sum(len(item.get("text", "")) for item in content if isinstance(item, dict))
    return 0


def note_records(line, pending, sizes):
    """Note the calls and the result sizes of one line of a transcript in the two dictionaries."""
    try:
        record = json.loads(line)
    except ValueError:
        return
    message = record.get("message")
    content = message.get("content") if isinstance(message, dict) else None
    if not isinstance(content, list):
        return
    for item in content:
        if item.get("type") == "tool_use":
            pending[item["id"]] = (item["name"], item.get("input") or {})
        elif item.get("type") == "tool_result":
            sizes[item.get("tool_use_id")] = (text_length(item.get("content")), bool(item.get("is_error")))


def calls_of(path):
    """Yield (tool name, input, result characters, whether the result is an error) of every call of tool in a transcript."""
    pending = {}
    sizes = {}
    with Path(path).open(encoding="utf-8", errors="replace") as handle:
        for line in handle:
            note_records(line, pending, sizes)
    for identifier, (name, arguments) in pending.items():
        size, error = sizes.get(identifier, (0, False))
        yield name.rsplit("__", 1)[-1], arguments, size, error


def segment_program(tokens):
    """Return the program that a command segment runs, or None for a keyword or a builtin."""
    index = 0
    while index < len(tokens) and (ASSIGNMENT.match(tokens[index]) or tokens[index] in WRAPPERS or tokens[index] in LEADING):
        index += 1
    if index < len(tokens) and tokens[index] == "timeout":
        index += 2
    if index >= len(tokens):
        return None
    name = tokens[index].rsplit("/", 1)[-1]
    if name in KEYWORDS:
        return None
    if name.startswith("python"):
        rest = tokens[index + 1:index + 4]
        if "-c" in rest:
            return "python -c"
        if "-" in rest:
            return "python (heredoc)"
        return name
    return name


def shell_programs(command):
    """Return the programs that a shell command runs, one entry per command segment."""
    command = HEREDOC.sub("", command)
    command = REDIRECTION.sub(" ", QUOTED.sub('""', command))
    programs = []
    for segment in SEPARATORS.split(command):
        program = segment_program(segment.split())
        if program:
            programs.append(program)
    return programs


def nurt_shell_commands(program):
    """Return the shell commands that a program of Nurt runs in `run ["bash","-c", ...]`."""
    commands = []
    for match in NURT_SHELL.finditer(program):
        try:
            commands.append(json.loads(match.group(1)))
        except ValueError:
            commands.append(match.group(1))
    return commands


def classify(tool, arguments):
    """Return (shape, programs): the shape of a call and the programs of its shell commands."""
    if tool in SHELL_TOOLS:
        return "shell tool " + tool, shell_programs(str(arguments.get("command", "")))
    if tool != NURT_TOOL:
        return "tool " + tool, []
    program = str(arguments.get("program", ""))
    commands = nurt_shell_commands(program)
    if commands:
        return "nurt run shell", [name for command in commands for name in shell_programs(command)]
    if NURT_RUN.search(program):
        return "nurt run program", list(NURT_RUN.findall(program))
    return "nurt command", []


def nurt_commands(program):
    """Return the commands of Nurt that a program starts, one entry per statement and per stage."""
    return NURT_WORD.findall(QUOTED.sub('""', program))


def analyse(paths):
    """Return the counts of the transcripts in `paths` as a dictionary."""
    shapes = collections.Counter()
    shape_chars = collections.Counter()
    programs = collections.Counter()
    program_calls = collections.Counter()
    program_chars = collections.Counter()
    nurt = collections.Counter()
    shell_calls = 0
    errors = 0
    for path in paths:
        for tool, arguments, size, failed in calls_of(path):
            errors += failed
            shape, names = classify(tool, arguments)
            shapes[shape] += 1
            shape_chars[shape] += size
            if tool == NURT_TOOL:
                nurt.update(nurt_commands(str(arguments.get("program", ""))))
            if names and shape != "nurt run program":
                shell_calls += 1
                programs.update(names)
                for name in set(names):
                    program_calls[name] += 1
                    program_chars[name] += size
    return {
        "transcripts": len(paths), "calls": sum(shapes.values()), "errors": errors, "shapes": shapes, "shape_chars": shape_chars,
        "shell_calls": shell_calls, "programs": programs, "program_calls": program_calls,
        "program_chars": program_chars, "nurt_commands": nurt,
    }


def transcript_paths(roots, session):
    """Return the transcripts below the roots, only those that start with the session prefix when it is given."""
    found = []
    for pattern in roots:
        for directory in glob.glob(pattern):
            found.extend(sorted(Path(directory).rglob("*.jsonl")))
    if session:
        found = [path for path in found if path.name.startswith(session)]
    return found


def table(headers, rows):
    """Return a Markdown table."""
    lines = ["| " + " | ".join(headers) + " |", "|" + "---|" * len(headers)]
    lines.extend("| " + " | ".join(str(cell) for cell in row) + " |" for row in rows)
    return "\n".join(lines)


def shape_rows(counts):
    """Return the rows of the table of the shapes of the calls."""
    total = counts["calls"] or 1
    rows = []
    for shape, number in counts["shapes"].most_common():
        rows.append((shape, number, f"{100 * number / total:.1f}", counts["shape_chars"][shape]))
    return rows


def gap_rows(counts, minimum):
    """Return the rows of the table of the programs of the shell commands with the command of Nurt that replaces each."""
    total = counts["shell_calls"] or 1
    rows = []
    for name, number in counts["program_calls"].most_common():
        share = 100 * number / total
        if share < minimum:
            break
        command, state = NURT_EQUIVALENT.get(name, ("not mapped", "gap"))
        rows.append((name, counts["programs"][name], number, f"{share:.1f}", counts["program_chars"][name], command, state))
    return rows


def render_markdown(counts, minimum):
    """Return the report as Markdown."""
    parts = [
        f"Transcripts: {counts['transcripts']}; calls of tools: {counts['calls']}; calls with a shell command: {counts['shell_calls']}.",
        "### Calls by shape\n\n" + table(("Shape", "Calls", "Share %", "Characters of results"), shape_rows(counts)),
        "### Programs of the shell commands\n\n" + table(
            ("Program", "Commands", "Calls", "Share of the shell calls %", "Characters of results", "Command of Nurt", "State"),
            gap_rows(counts, minimum),
        ),
        "### Commands of Nurt\n\n" + table(("Command", "Uses"), counts["nurt_commands"].most_common(25)),
    ]
    return "\n\n".join(parts) + "\n"


def render_json(counts, minimum):
    """Return the report as JSON."""
    data = {key: (dict(value) if isinstance(value, collections.Counter) else value) for key, value in counts.items()}
    data["gaps"] = [list(row) for row in gap_rows(counts, minimum)]
    return json.dumps(data, indent=1, sort_keys=True) + "\n"


def parse_arguments(argv):
    """Return (session, roots, format, minimum) of the command line."""
    session, roots, output, minimum = None, [], "markdown", 1.0
    index = 0
    while index < len(argv):
        name = argv[index]
        if name not in ("--session", "--root", "--format", "--minimum") or index + 1 >= len(argv):
            raise UsageError(f"unknown or incomplete option: {name}")
        value = argv[index + 1]
        index += 2
        if name == "--session":
            session = value
        elif name == "--root":
            roots.append(value)
        elif name == "--format":
            output = value
        else:
            minimum = float(value)
    if output not in ("markdown", "json"):
        raise UsageError("the format is markdown or json")
    if not roots:
        raise UsageError("give at least one --root: the directory of the transcripts")
    return session, roots, output, minimum


def main(argv):
    """Count the actions of the transcripts, print the report and return the exit code of the script."""
    try:
        session, roots, output, minimum = parse_arguments(argv[1:])
    except (UsageError, ValueError) as error:
        print(f"activity_map.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The exit code")[0].rstrip(), file=sys.stderr)
        return 2
    counts = analyse(transcript_paths(roots, session))
    sys.stdout.write(render_markdown(counts, minimum) if output == "markdown" else render_json(counts, minimum))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
