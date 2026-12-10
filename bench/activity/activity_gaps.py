#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/activity/activity_gaps.py
# Responsibility:   Lists the gaps of Nurt that the actions of agents in the transcripts show: the activities that agents do with a shell or an external program, with the command of Nurt that takes each over.
# Dependencies:     bench/activity/activity_map.py
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""List the gaps of Nurt that the transcripts of sessions show.

The script reads the same transcripts as `activity_map.py` and counts the activities that
agents do with `bash -c`, the tools Bash and PowerShell and the programs started by `run`:
the programs (also those that `run [...]` starts without a shell), the shapes of the
pipelines, and the activities that the decision of the topic 18 names. For every activity
it writes the calls, the characters of the results and the command of Nurt that takes it
over. The content of a command or of a result is never written: only names of known
programs (every other name is written as `other`), categories and numbers.

Usage:

  activity_gaps.py --root DIR [--root DIR ...] [--minimum PERCENT] [--document --date YYYY-MM-DD]

  --root      a directory or a glob of directories of transcripts (repeatable, required)
  --minimum   list a program in the table only when it takes at least this percent of the
              calls with an external program (default 1.0)
  --document  write the whole document of the gaps (header, causes, tables, footer) that
              is kept in bench/activity/results/gaps-of-nurt.md; needs --date

The exit code is 0 on success and 2 on a usage error.
"""

import collections
import importlib.util
import re
import sys
from pathlib import Path

PIPELINE_SPLIT = re.compile(r"&&|\|\||;|\n|&|\$\(|`|\(|\)")
BUILD = {"cargo", "go", "npm", "pnpm", "yarn", "pytest", "tsc", "make", "bun", "eslint", "ruff", "mypy", "gradle", "mvn", "dotnet", "node", "npx"}
FILTERS = {"grep", "tail", "head", "sed", "awk", "tee", "wc", "sort", "uniq", "cut"}
EXTRA_NAMES = {
    "pnpm", "yarn", "gradle", "mvn", "dotnet", "npx", "perl", "pip", "jq", "rustfmt", "rustc", "rustup", "docker",
    "systemctl", "journalctl", "nurt", "pwsh", "powershell", "wget", "ssh", "scp", "rsync", "zip", "gzip", "base64",
    "openssl", "sqlite3", "psql", "ffmpeg", "deno", "ruby", "php", "java", "gcc", "clang", "cc", "cmake", "ninja",
    "apt", "apt-get", "dpkg", "id", "whoami", "uname", "hostname", "env", "printenv", "true", "false", "pip3",
    "nl", "column", "paste", "comm", "join", "split", "od", "hexdump", "file", "md5sum", "sha1sum", "lsof", "ss",
    "netstat", "top", "free", "mount", "git-lfs", "patch", "install", "ln", "cmp", "rg", "fd", "bat", "tree",
}

# The activities that the decision of the topic 18 names. Each has a name, the pattern that
# finds it in the text of a shell command, the command of Nurt that takes it over and the
# state in 0.1.10: `exists` (the command exists, the agent does not choose it or needs a
# pipe of programs) or `gap` (the replacement is missing or gives no summary).
ACTIVITIES = (
    ("in-place edit with sed or perl", r"\bsed\s+(?:-[A-Za-z]*i|--in-place)|\bperl\s+-[A-Za-z]*i", "replace, edit", "exists"),
    ("rename over a list of files with sed or perl", r"(?:xargs|find\s|grep\s+-[A-Za-z]*l|for\s+\w+\s+in)[\s\S]*(?:\bsed\s+(?:-[A-Za-z]*i|--in-place)|\bperl\s+-[A-Za-z]*i)", "code.rename (several symbols at once, skipping literals and comments)", "gap"),
    ("print a range of lines with sed -n", r"\bsed\s+-n\s", "lines, read lines:", "exists"),
    ("comparison of two texts or of a file before and after", r"\bdiff\s+<\(|\bdiff\s+-|\bcmp\s|\bcomm\s", "diff", "exists"),
    ("comparison of the literals of a text before and after a change", r"git\s+(?:diff|show)[^|;\n]*\|\s*(?:grep|wc|sort)|git\s+show\s+\S+:\S+[^|;\n]*\|", "diff with the literals of the text (18.4)", "gap"),
    ("count or sum with awk", r"\bawk\s", "summarize, group, select", "gap"),
    ("poll or wait with sleep", r"\bsleep\s", "retry, jobs wait", "exists"),
    ("write a file with echo, printf or a redirection", r"\b(?:echo|printf)\b[^|;\n]*>>?\s*[^\s&|]", "write, insert", "exists"),
    ("JSON with jq", r"\bjq\s", "query, documents", "exists"),
)

PIPE_ACTIVITY = ("output of a build or a test cut by a pipe", "", "run with show: summary and filter: (no pipe of programs, no bash -c)", "exists")
CATEGORIES = ("shape", "program", "run program", "activity", "pipeline", "purpose", "git")
GIT_KNOWN = {
    "status", "diff", "log", "add", "commit", "checkout", "switch", "branch", "merge", "rebase", "push", "pull", "fetch",
    "stash", "reset", "show", "blame", "restore", "tag", "worktree", "cherry-pick", "remote", "clone", "init", "config",
    "rev-parse", "ls-files", "grep", "apply", "mv", "rm", "describe", "reflog", "clean",
}

# The categories of what a script of python does, by the words that it holds.
PYTHON_PURPOSES = (
    ("JSON", r"\bjson\.(?:load|loads|dump|dumps)\b|\bimport json\b", "query"),
    ("replace in text", r"\.replace\(|\bre\.(?:sub|findall)\b", "replace"),
    ("walk of files", r"\bos\.walk\b|\bglob\b|\brglob\b|\blistdir\b", "find"),
    ("sums and statistics", r"\bsum\(|\bCounter\b|\bstatistics\b|\bsorted\(|\bmax\(|\bmin\(", "summarize, group, sort"),
    ("read or write a file", r"\bopen\(|\.read_text\(|\.write_text\(", "read, write"),
    ("run a program", r"\bsubprocess\b|\bos\.system\b", "run"),
    ("time", r"\bdatetime\b|\btime\.(?:time|sleep)\b", "evaluate"),
)

# The item of the release 0.1.10 that closes each gap of the table of the activities.
ACTIVITY_CLOSED = {
    "rename over a list of files with sed or perl": "18.2 `code.rename` of several symbols, skipping literals and comments",
    "comparison of the literals of a text before and after a change": "18.4 comparison of texts and of literals",
    "count or sum with awk": "18.4 computations, tables and comparisons",
}

# What closes each gap of the table of the programs.
CLOSED_BY = {
    "run with the summary of the result": "not a program of the list of 18.3: the format of its output is not read by `run`",
    "eval, evaluate, summarize": "18.4 computations, tables and comparisons",
    "split, select, summarize": "18.4 computations, tables and comparisons",
    "not mapped": "18.2 a command or a parameter of Nurt",
}


def load_map():
    """Return the module activity_map that sits next to this file."""
    path = Path(__file__).resolve().with_name("activity_map.py")
    spec = importlib.util.spec_from_file_location("activity_map", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


MAP = load_map()
KNOWN = set(MAP.NURT_EQUIVALENT) | EXTRA_NAMES | BUILD


def label(name):
    """Return the name of a known program, or `other` for any other name, so that no private name is written."""
    return name if name in KNOWN else "other"


def clean(command):
    """Return the command without the text of the heredocs, the strings and the redirections."""
    return MAP.REDIRECTION.sub(" ", MAP.QUOTED.sub('""', MAP.HEREDOC.sub("", command)))


def pipelines(command):
    """Return the pipelines of a shell command, each as the list of the names of its programs."""
    found = []
    for part in PIPELINE_SPLIT.split(clean(command)):
        names = [MAP.segment_program(segment.split()) for segment in part.split("|")]
        names = [name for name in names if name]
        if names:
            found.append(names)
    return found


def activities_of(command, pipes):
    """Return the names of the activities that a shell command holds."""
    found = {name for name, pattern, _, _ in ACTIVITIES if re.search(pattern, command)}
    for names in pipes:
        if len(names) > 1 and names[0] in BUILD and any(name in FILTERS for name in names[1:]):
            found.add("output of a build or a test cut by a pipe")
    return found


def purposes_of(command):
    """Return the categories of what a script of python in a shell command does."""
    if not re.search(r"\bpython[0-9.]*\b", command):
        return set()
    return {name for name, pattern, _ in PYTHON_PURPOSES if re.search(pattern, command)}


def git_subcommands(command):
    """Return the subcommands of git that a shell command runs."""
    return set(re.findall(r"\bgit\s+(?:-C\s+\S+\s+)?([a-z][a-z-]*)", clean(command)))


def shell_commands(tool, arguments):
    """Return the texts of the shell commands that a call holds."""
    if tool in MAP.SHELL_TOOLS:
        return [str(arguments.get("command", ""))]
    if tool == MAP.NURT_TOOL:
        return MAP.nurt_shell_commands(str(arguments.get("program", "")))
    return []


def new_totals():
    """Return the empty counters of a measurement: calls and result characters by category and name."""
    return {
        "transcripts": 0, "calls": 0, "external": 0,
        "count": {category: collections.Counter() for category in CATEGORIES},
        "chars": {category: collections.Counter() for category in CATEGORIES},
    }


def note(totals, category, names, size):
    """Count one call for each of the names in a category, with the characters of its result."""
    for name in set(names):
        totals["count"][category][name] += 1
        totals["chars"][category][name] += size


def count_call(totals, tool, arguments, size):
    """Add one call of a tool to the counters."""
    shape, names = MAP.classify(tool, arguments)
    totals["calls"] += 1
    note(totals, "shape", [shape], size)
    if shape == "nurt run program":
        totals["external"] += 1
        note(totals, "run program", [label(name) for name in names], size)
        return
    commands = shell_commands(tool, arguments)
    if not commands or not names:
        return
    totals["external"] += 1
    note(totals, "program", [label(name) for name in names], size)
    for command in commands:
        pipes = pipelines(command)
        note(totals, "activity", activities_of(clean(command), pipes), size)
        note(totals, "pipeline", [" | ".join(label(name) for name in found) for found in pipes if len(found) > 1], size)
        note(totals, "purpose", purposes_of(command), size)
        note(totals, "git", [sub for sub in git_subcommands(command) if sub in GIT_KNOWN], size)


def measure(paths):
    """Return the counters of the transcripts in `paths`."""
    totals = new_totals()
    for path in paths:
        for tool, arguments, size, _ in MAP.calls_of(path):
            count_call(totals, tool, arguments, size)
    totals["transcripts"] = len(paths)
    return totals


def table(headers, rows):
    """Return a Markdown table in which the pipe of a cell is escaped."""
    return MAP.table(headers, [[str(cell).replace("|", "\\|") for cell in row] for row in rows])


def program_rows(totals, minimum):
    """Return the rows of the table of the programs: the calls through a shell and through `run`, the command of Nurt that takes each over and what closes the gap."""
    shell, direct, chars = totals["count"]["program"], totals["count"]["run program"], totals["chars"]
    external = totals["external"] or 1
    names = collections.Counter()
    for name in set(shell) | set(direct):
        names[name] = shell[name] + direct[name]
    rows = []
    for name, number in names.most_common():
        share = 100 * number / external
        if share < minimum:
            break
        command, state = MAP.NURT_EQUIVALENT.get(name, ("not mapped", "gap"))
        size = chars["program"][name] + chars["run program"][name]
        rows.append((name, shell[name], direct[name], f"{share:.1f}", size, command, state, CLOSED_BY.get(command, "") if state == "gap" else ""))
    return rows


def activity_rows(totals):
    """Return the rows of the table of the activities with their command of Nurt, most calls first."""
    counts, chars = totals["count"]["activity"], totals["chars"]["activity"]
    rows = []
    for name, _, command, state in ACTIVITIES + (PIPE_ACTIVITY,):
        rows.append((name, counts[name], chars[name], command, state))
    return sorted(rows, key=lambda row: -row[1])


def gap_rows(totals, minimum):
    """Return the list of the gaps, most calls first: the programs and the activities whose replacement is missing, with the command of Nurt and the item that closes the gap."""
    rows = []
    for name, shell, direct, _, size, command, state, closed in program_rows(totals, minimum):
        if state == "gap":
            rows.append((f"program {name}", shell + direct, size, command, closed))
    for name, calls, size, command, state in activity_rows(totals):
        if state == "gap" and calls:
            rows.append((name, calls, size, command, ACTIVITY_CLOSED.get(name, "")))
    return sorted(rows, key=lambda row: -row[1])


def counter_rows(totals, category, minimum_calls, limit):
    """Return (name, calls, characters) of a category, most calls first, at most `limit` rows of at least `minimum_calls` calls."""
    counts, chars = totals["count"][category], totals["chars"][category]
    return [(name, number, chars[name]) for name, number in counts.most_common(limit) if number >= minimum_calls]


def render(totals, minimum):
    """Return the document of the gaps as Markdown."""
    shapes = [(name, number, f"{100 * number / (totals['calls'] or 1):.1f}", size) for (name, number, size) in counter_rows(totals, "shape", 1, 12)]
    parts = [
        f"Transcripts: {totals['transcripts']}; calls of tools: {totals['calls']}; calls with an external program (a shell command or `run [...]`): {totals['external']}.",
        "### Calls by shape\n\n" + table(("Shape", "Calls", "Share %", "Characters of results"), shapes),
        "### List of the gaps\n\n" + table(("Gap", "Calls", "Characters of results", "Command of Nurt", "Closed by"), gap_rows(totals, minimum)),
        "### Programs\n\n" + table(("Program", "Calls through a shell", "Calls through `run`", "Share of the calls %", "Characters of results", "Command of Nurt", "State", "Closed by"), program_rows(totals, minimum)),
        "### Activities that need a pipe of programs or a script\n\n" + table(("Activity", "Calls", "Characters of results", "Command of Nurt", "State"), activity_rows(totals)),
        "### What scripts of python do\n\n" + table(("Purpose", "Calls", "Characters of results"), counter_rows(totals, "purpose", 1, 20)),
        "### Pipelines of programs (the 20 most frequent)\n\n" + table(("Pipeline", "Calls", "Characters of results"), counter_rows(totals, "pipeline", 1, 20)),
        "### Subcommands of git\n\n" + table(("Subcommand", "Calls", "Characters of results", "Command of Nurt"), [(name, number, size, f"git.{name}") for name, number, size in counter_rows(totals, "git", 1, 20)]),
    ]
    return "\n\n".join(parts) + "\n"


DOCUMENT_HEAD = """<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/activity/results/gaps-of-nurt.md -->
<!-- Responsibility:   List of the gaps of Nurt that the actions of agents show, each with the command of Nurt that takes it over. -->
<!-- Dependencies:     bench/activity/activity_gaps.py -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, {date} -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Gaps of Nurt in the actions of agents

Measured on {date} with `bench/activity/activity_gaps.py` on every transcript of Danaco Code CLI of the build host (item 18.1 of the release 0.1.10). The transcripts are read only; the document holds names of known programs (any other name is `other`), categories and numbers, and no command, path, address or result.

A gap is an action that an agent does with `bash -c`, the tool Bash or PowerShell, or a program that `run [...]` starts, and that Nurt does with a command of its own or does not do yet. The state `exists` means that the command is there and the agent does not choose it or needs a pipe of several programs; `gap` means that the replacement is missing. The column `Closed by` names the item of the release 0.1.10 that takes the action over. The states are those after the item 18.3: `run` summarises the output of `cargo`, `go`, `npm`, `pytest`, `tsc`, `eslint`, `ruff`, `mypy`, `make` and `git`.

"""

OBSERVATIONS = """## Causes that Danaco Official named

| Cause | Measured | Command of Nurt |
|---|---|---|
| Renaming of several symbols at once, skipping literals and comments, is done with `sed -i` or `perl -pi` over a list of files | {rename} calls | `code.rename` with a list of symbols (18.2) |
| The output of a build or a test is piped to `grep`, `tail` or `head`, so the agent starts `bash -c` | {build_cut} calls; {shell_runs} calls of `run ["bash","-c",...]` in all | `run` with `show: summary`, `filter:` and `tail:` and no pipe of programs (18.3) |
| The literals of a text are compared before and after a change with `git diff` or `git show` piped to `grep` | {literals} calls | comparison of the literals in one command (18.4) |

"""

TAIL = """
## Regeneration

```sh
python3 -I bench/activity/activity_gaps.py --document --date YYYY-MM-DD --root '/danaco-nexus/danaco-cache/accounts/*/code-cli/*/projects' > bench/activity/results/gaps-of-nurt.md
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
"""


def document(totals, minimum, date):
    """Return the whole document: the header, the causes named by Danaco Official, the tables and the footer."""
    counts, shapes = totals["count"]["activity"], totals["count"]["shape"]
    causes = OBSERVATIONS.format(
        rename=counts["rename over a list of files with sed or perl"],
        build_cut=counts[PIPE_ACTIVITY[0]],
        shell_runs=shapes["nurt run shell"],
        literals=counts["comparison of the literals of a text before and after a change"],
    )
    return DOCUMENT_HEAD.format(date=date) + causes + "## Measurements\n\n" + render(totals, minimum) + TAIL


def parse_arguments(argv):
    """Return (roots, minimum, date) of the command line; `date` is None unless the document is requested with --document --date."""
    roots, minimum, date, wanted, index = [], 1.0, None, False, 0
    while index < len(argv):
        name = argv[index]
        if name == "--document":
            wanted, index = True, index + 1
            continue
        if name not in ("--root", "--minimum", "--date") or index + 1 >= len(argv):
            raise MAP.UsageError(f"unknown or incomplete option: {name}")
        if name == "--root":
            roots.append(argv[index + 1])
        elif name == "--date":
            date = argv[index + 1]
        else:
            minimum = float(argv[index + 1])
        index += 2
    if not roots:
        raise MAP.UsageError("give at least one --root: the directory of the transcripts")
    if wanted and not date:
        raise MAP.UsageError("--document needs --date YYYY-MM-DD")
    return roots, minimum, date if wanted else None


def main(argv):
    """Measure the transcripts, print the report or the document and return the exit code of the script."""
    try:
        roots, minimum, date = parse_arguments(argv[1:])
    except (MAP.UsageError, ValueError) as error:
        print(f"activity_gaps.py: {error}", file=sys.stderr)
        return 2
    totals = measure(MAP.transcript_paths(roots, None))
    sys.stdout.write(document(totals, minimum, date) if date else render(totals, minimum))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
