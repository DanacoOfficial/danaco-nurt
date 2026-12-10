#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/sessions/session_bench.py
# Responsibility:   Runs the scenarios of long working sessions with bash and with Nurt and measures the calls, the characters of the results, the time, the errors, the repeats and the disk use.
# Dependencies:     bench/sessions/fixture.py, git, python3
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Measure long working sessions with bash and with Nurt.

A scenario is a long chain of the work of an agent on one project: recognition of the
repository, tests, changes of many files, a commit, comparisons and the cleanup. Every step has
the commands of bash and the programs of Nurt that do the same thing; the project is built
fresh for every run by `fixture.py`. The measure of a run is what the work costs, not whether a
model chooses well:

  calls    the commands or the programs that run (every one is a call of the agent)
  chars    the characters of the output of the calls (what the agent has to read)
  seconds  the wall time of the calls
  errors   the calls that end with a code other than 0 where a step does not expect it
           (a step marks `expect_failure` when it must fail, and `depends_on_changes` when its
           preview cannot run before the changes of the earlier steps)
  repeats  the calls whose command is the same as an earlier one of the run
  disk     the growth of the project and of the home directory of the run in bytes

The scenarios are in `scenarios/*.json` (format `nurt-bench-session/1`). The run of a scenario
needs a built `nurt`; the benchmark is not part of the check of the repository.

Usage:

  session_bench.py list
  session_bench.py validate [--nurt PATH]
  session_bench.py run --scenario NAME --condition bash|nurt --out FILE [--nurt PATH]
  session_bench.py compare FILE FILE...
  session_bench.py goal BASH_FILE NURT_FILE [--reduction PERCENT]

  list      the scenarios with their steps
  validate  check the form of every scenario, the bash commands with `bash -n` and, with
            --nurt, every program of Nurt on a fresh project with `--preview` (nothing runs)
  run       run one scenario in one condition and write the measures as JSON
  compare   print a Markdown table of the totals and of the phases of the runs
  goal      check the goal of the release on a run with bash and a run with Nurt of the same
            scenario: at least PERCENT fewer calls (default 40, that is 5 calls become 3) and
            fewer characters of results than bash; the exit code is 1 when the goal is missed

The exit code is 0 on success, 1 when a check fails and 2 on a usage error.
"""

import json
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import fixture  # noqa: E402 - the module sits next to this script

SCHEMA = "nurt-bench-session/1"
CONDITIONS = ("bash", "nurt")
STEP_FIELDS = ("id", "phase", "intent", "bash", "nurt")
TIMEOUT_SECONDS = 600
TIMEOUT_EXIT_CODE = 124
PLACEHOLDER = re.compile(r"\{([A-Za-z_]+)\}")


class UsageError(Exception):
    """An invalid command line."""


def scenario_paths():
    """Return the paths of the scenario files."""
    return sorted((HERE / "scenarios").glob("*.json"))


def load_scenario(path):
    """Return the scenario of a file."""
    return json.loads(Path(path).read_text(encoding="utf-8"))


def form_problems(data):
    """Return the problems of the form of a scenario as a list of texts."""
    problems = []
    if data.get("schema") != SCHEMA:
        problems.append(f"the schema is not {SCHEMA}")
    seen = set()
    for step in data.get("steps", []):
        name = step.get("id", "?")
        if name in seen:
            problems.append(f"{name}: the identifier is used twice")
        seen.add(name)
        for field in STEP_FIELDS:
            if not step.get(field):
                problems.append(f"{name}: the field {field} is missing or empty")
        for condition in CONDITIONS:
            for command in step.get(condition) or []:
                if not isinstance(command, str) or [name for name in PLACEHOLDER.findall(command) if name != "work"]:
                    problems.append(f"{name}: a {condition} command holds a placeholder other than {{work}}")
    if not data.get("steps"):
        problems.append("the scenario has no steps")
    return problems


def bash_problems(data):
    """Return the syntax errors that `bash -n` finds in the bash commands of a scenario."""
    problems = []
    for step in data.get("steps", []):
        for command in step.get("bash", []):
            done = subprocess.run(["bash", "-n", "-c", command], capture_output=True, text=True, check=False)
            if done.returncode != 0:
                problems.append(f"{step['id']}: {done.stderr.strip()}")
    return problems


def nurt_problems(data, nurt):
    """Return the programs of Nurt that fail on a fresh project with --preview."""
    problems = []
    with tempfile.TemporaryDirectory(prefix="nurt-sessions-") as directory:
        work = Path(directory) / "work"
        fixture.build(work)
        for step in data.get("steps", []):
            for program in step.get("nurt", []):
                text = program.replace("{work}", str(work))
                done = subprocess.run([nurt, "--preview", text], cwd=work, capture_output=True, text=True, check=False, env=run_environment(Path(directory) / "home"))
                if done.returncode != 0 and not step.get("expect_failure") and not step.get("depends_on_changes"):
                    problems.append(f"{step['id']}: exit code {done.returncode}: {done.stdout.strip()[:200]}")
    return problems


def run_environment(home):
    """Return the environment of a run: a home directory of its own and no bytecode files."""
    home.mkdir(parents=True, exist_ok=True)
    return {"PATH": "/usr/local/bin:/usr/bin:/bin", "HOME": str(home), "PYTHONDONTWRITEBYTECODE": "1", "LC_ALL": "C.UTF-8"}


def call(condition, command, work, home, nurt):
    """Run one command of a condition and return (seconds, characters, exit code); a command over the time limit counts as a failure with exit code 124."""
    work_text = str(work)
    text = command.replace("{work}", work_text)
    arguments = ["bash", "-c", text] if condition == "bash" else [nurt, text]
    started = time.monotonic()
    try:
        done = subprocess.run(arguments, cwd=work, capture_output=True, text=True, check=False, env=run_environment(home), timeout=TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired:
        return time.monotonic() - started, 0, TIMEOUT_EXIT_CODE
    return time.monotonic() - started, len(done.stdout) + len(done.stderr), done.returncode


def directory_bytes(paths):
    """Return the size of the files below the paths."""
    total = 0
    for path in paths:
        for entry in Path(path).rglob("*"):
            if entry.is_file() and not entry.is_symlink():
                total += entry.stat().st_size
    return total


def run_step(step, condition, work, home, nurt, seen):
    """Run the commands of a step and return its measures; `seen` holds the commands of the run so far."""
    result = {"id": step["id"], "phase": step["phase"], "calls": 0, "chars": 0, "seconds": 0.0, "errors": 0, "repeats": 0}
    for command in step[condition]:
        seconds, chars, code = call(condition, command, work, home, nurt)
        result["calls"] += 1
        result["chars"] += chars
        result["seconds"] += seconds
        if code != 0 and not step.get("expect_failure"):
            result["errors"] += 1
        if command in seen:
            result["repeats"] += 1
        seen.add(command)
    return result


def run_scenario(data, condition, nurt):
    """Run a scenario in a condition on a fresh project and return the measures."""
    with tempfile.TemporaryDirectory(prefix="nurt-sessions-") as directory:
        work, home = Path(directory) / "work", Path(directory) / "home"
        fixture.build(work)
        before = directory_bytes([work])
        seen = set()
        steps = [run_step(step, condition, work, home, nurt, seen) for step in data["steps"]]
        after = directory_bytes([work, home])
    totals = {key: sum(step[key] for step in steps) for key in ("calls", "chars", "seconds", "errors", "repeats")}
    totals["disk"] = after - before
    return {"scenario": data["name"], "condition": condition, "steps": steps, "totals": totals}


def phase_totals(result):
    """Return the calls and the characters of a run by phase, in the order of the first step of each."""
    phases = {}
    for step in result["steps"]:
        entry = phases.setdefault(step["phase"], [0, 0])
        entry[0] += step["calls"]
        entry[1] += step["chars"]
    return phases


def table(headers, rows):
    """Return a Markdown table."""
    lines = ["| " + " | ".join(headers) + " |", "|" + "---|" * len(headers)]
    lines.extend("| " + " | ".join(str(cell) for cell in row) + " |" for row in rows)
    return "\n".join(lines)


def compare(results):
    """Return a Markdown comparison of runs: the totals, the ratio to the first run and the phases."""
    base = results[0]["totals"]
    rows = []
    for result in results:
        totals = result["totals"]
        ratio = lambda key: f"{totals[key] / base[key]:.2f}" if base[key] else "-"  # noqa: E731
        rows.append((result["scenario"], result["condition"], totals["calls"], ratio("calls"), totals["chars"], ratio("chars"), f"{totals['seconds']:.1f}", totals["errors"], totals["repeats"], totals["disk"]))
    parts = [table(("Scenario", "Condition", "Calls", "Calls vs the first", "Chars", "Chars vs the first", "Seconds", "Errors", "Repeats", "Disk growth"), rows)]
    for result in results:
        phases = [(name, calls, chars) for name, (calls, chars) in phase_totals(result).items()]
        parts.append(f"### {result['scenario']}, {result['condition']}: phases\n\n" + table(("Phase", "Calls", "Chars"), phases))
    return "\n\n".join(parts) + "\n"


def goal_verdict(bash, nurt, reduction):
    """Return (met, text): whether the run with Nurt reaches the goal against the run with bash, and the lines that show the numbers."""
    calls_limit = bash["totals"]["calls"] * (100 - reduction) / 100
    calls_ok = nurt["totals"]["calls"] <= calls_limit
    chars_ok = nurt["totals"]["chars"] < bash["totals"]["chars"]
    cut = 100 * (1 - nurt["totals"]["calls"] / bash["totals"]["calls"]) if bash["totals"]["calls"] else 0.0
    lines = [
        f"scenario {bash['scenario']}: calls {bash['totals']['calls']} -> {nurt['totals']['calls']} ({cut:.0f}% fewer, goal {reduction:g}%): {'met' if calls_ok else 'MISSED'}",
        f"characters of results {bash['totals']['chars']} -> {nurt['totals']['chars']}: {'fewer' if chars_ok else 'NOT FEWER'}",
    ]
    return calls_ok and chars_ok, "\n".join(lines) + "\n"


def command_goal(rest, options):
    """Print the verdict of the goal for the runs of the two files and return the exit code."""
    if len(rest) != 2:
        raise UsageError("goal needs the run with bash and the run with Nurt")
    bash, nurt = (json.loads(Path(name).read_text(encoding="utf-8")) for name in rest)
    if bash["scenario"] != nurt["scenario"] or (bash["condition"], nurt["condition"]) != ("bash", "nurt"):
        raise UsageError("goal compares a run with bash and a run with Nurt of the same scenario")
    met, text = goal_verdict(bash, nurt, float(options.get("reduction", 40)))
    sys.stdout.write(text)
    return 0 if met else 1


def command_list():
    """Print the scenarios with the number of their steps and calls."""
    for path in scenario_paths():
        data = load_scenario(path)
        steps = data["steps"]
        print(f"{data['name']}: {len(steps)} steps, {sum(len(s['bash']) for s in steps)} bash calls, {sum(len(s['nurt']) for s in steps)} nurt calls - {data['title']}")
    return 0


def command_validate(nurt):
    """Check every scenario and return 1 when a check fails."""
    failed = 0
    for path in scenario_paths():
        data = load_scenario(path)
        problems = form_problems(data) + bash_problems(data) + (nurt_problems(data, nurt) if nurt else [])
        print(f"{data['name']}: {'ok' if not problems else str(len(problems)) + ' problem(s)'}")
        for problem in problems:
            print(f"  {problem}")
        failed += bool(problems)
    return 1 if failed else 0


def option_values(argv):
    """Return the options of the command line as a dictionary and the other arguments as a list."""
    options, rest, index = {}, [], 0
    while index < len(argv):
        if argv[index].startswith("--"):
            if index + 1 >= len(argv):
                raise UsageError(f"incomplete option: {argv[index]}")
            options[argv[index][2:]] = argv[index + 1]
            index += 2
        else:
            rest.append(argv[index])
            index += 1
    return options, rest


def command_run(options):
    """Run one scenario in one condition, write the measures and return the exit code."""
    for name in ("scenario", "condition", "out"):
        if name not in options:
            raise UsageError(f"run needs --{name}")
    if options["condition"] not in CONDITIONS:
        raise UsageError("the condition is bash or nurt")
    nurt = options.get("nurt") or shutil.which("nurt")
    if options["condition"] == "nurt" and not nurt:
        raise UsageError("the condition nurt needs --nurt or nurt in PATH")
    data = next((load_scenario(path) for path in scenario_paths() if load_scenario(path)["name"] == options["scenario"]), None)
    if data is None:
        raise UsageError(f"no scenario {options['scenario']}")
    Path(options["out"]).write_text(json.dumps(run_scenario(data, options["condition"], nurt), indent=1) + "\n", encoding="utf-8")
    return 0


def main(argv):
    """Run the command of the command line and return the exit code of the script."""
    try:
        if not argv[1:]:
            raise UsageError("expected a command")
        options, rest = option_values(argv[2:])
        command = argv[1]
        if command == "list":
            return command_list()
        if command == "validate":
            return command_validate(options.get("nurt"))
        if command == "run":
            return command_run(options)
        if command == "goal":
            return command_goal(rest, options)
        if command == "compare" and len(rest) >= 2:
            sys.stdout.write(compare([json.loads(Path(name).read_text(encoding="utf-8")) for name in rest]))
            return 0
        raise UsageError("expected list, validate, run, compare or goal")
    except UsageError as error:
        print(f"session_bench.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The exit code")[0].rstrip(), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
