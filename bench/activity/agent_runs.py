#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/activity/agent_runs.py
# Responsibility:   Prepares the runs of the tasks of the benchmark by agents of the host in two tool profiles (bash or Nurt of a version) and collects their measures from the transcripts.
# Dependencies:     bench/activity/activity_map.py
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Prepare and collect the runs of the benchmark tasks by agents of the host.

The host has no key of an external model provider, so the agent of a run is a background agent
of Danaco with the model of the session, in one of two tool profiles: bash, or the Nurt of one
version. `prepare` writes, for every profile and every selected task, a directory with the
specification of the run (the prompt of the agent, the limits, the profile) and the initial file
tree of the task; whoever starts the agents gives each one its prompt and the tool of its profile
and writes the identifier of the session of the agent in the file `session.txt` of the run and
the verdict of the oracle in `verdict.txt` (`pass` or `fail`). `collect` reads the transcripts of
those sessions and writes, for every profile, the measures of the runs: the completion, the
calls, the characters of the results, the errors of the calls and the shell calls.

Usage:

  agent_runs.py prepare --out DIR --profiles LIST [--per-domain N] [--tasks DIR]
  agent_runs.py collect --out DIR [--root DIR]

  prepare  write DIR/manifest.json and DIR/<profile>/<task>/{spec.json,root/}
  collect  read the transcripts below --root (default: those of the host) and write
           DIR/results.json and print a Markdown table of the profiles
  --profiles  comma-separated: bash and nurt-<version>, for example bash,nurt-0.1.5,nurt-0.1.10
  --per-domain  tasks taken from every domain, in the order of their identifiers (default 3);
              only the public tasks of the platform linux are taken
  --tasks   the directory of the tasks (default: bench/tasks of this repository)

The exit code is 0 on success and 2 on a usage error.
"""

import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

sys.path.insert(0, str(HERE.parent / "oracles"))

import activity_map as activity  # noqa: E402 - the module sits next to this script
from nurt_bench_oracle import snapshot as oracle_snapshot  # noqa: E402 - the package of the oracles

TASKS = HERE.parent / "tasks"
FIXTURES = HERE.parent / "fixtures"
SYSTEM_MESSAGE = HERE.parent / "protocol" / "system-message.txt"
PROFILE_TEXT = {
    "bash": "Your only tool is the Bash tool.",
    "nurt": "Your only tool is the Nurt tool, version {version}; use no program of the shell.",
}


class UsageError(Exception):
    """An invalid command line."""


def selected_tasks(tasks, per_domain):
    """Return the public Linux tasks, the first `per_domain` of every domain in the order of their identifiers."""
    chosen = {}
    for path in sorted(Path(tasks).glob("[0-9]*/*.json")):
        task = json.loads(path.read_text(encoding="utf-8"))
        if task.get("split") == "public" and task.get("platform") == "linux":
            chosen.setdefault(task["domain"], [])
            if len(chosen[task["domain"]]) < per_domain:
                chosen[task["domain"]].append(task)
    return [task for domain in sorted(chosen) for task in chosen[domain]]


def prompt_of(task, profile):
    """Return the prompt of the agent of a run: the system message, the tool profile and the task."""
    system = SYSTEM_MESSAGE.read_text(encoding="utf-8").replace("{os}", "Linux").replace("{max_steps}", str(task["limits"]["steps"]))
    kind, _, version = profile.partition("-")
    return f"{system.strip()}\n\n{PROFILE_TEXT[kind].format(version=version)}\n\nTask: {task['nl']}\n"


def materialize(snapshot, root, fixtures=FIXTURES):
    """Write the initial file tree of a task into a directory with the code of the oracle: fixtures, binary content, links and modes included."""
    root.mkdir(parents=True, exist_ok=True)
    oracle_snapshot.materialize(oracle_snapshot.resolve_fs_before(snapshot, Path(fixtures)), root)


def prepare(out, profiles, per_domain, tasks):
    """Write the runs of the profiles and return the manifest."""
    manifest = []
    for task in selected_tasks(tasks, per_domain):
        for profile in profiles:
            directory = Path(out) / profile / task["id"]
            materialize(task.get("fs_before", {}), directory / "root")
            spec = {"task": task["id"], "profile": profile, "prompt": prompt_of(task, profile), "limits": task["limits"], "expect": task["expect"]}
            (directory / "spec.json").write_text(json.dumps(spec, indent=1) + "\n", encoding="utf-8")
            manifest.append({"task": task["id"], "profile": profile, "directory": str(directory)})
    Path(out, "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    return manifest


def run_measures(directory, roots):
    """Return the measures of one run from its transcript, or None when the run has no session yet."""
    session_file = Path(directory) / "session.txt"
    if not session_file.exists():
        return None
    session = session_file.read_text(encoding="utf-8").strip()
    paths = activity.transcript_paths(roots, session)
    if not paths:
        return None
    counts = activity.analyse(paths)
    verdict_file = Path(directory) / "verdict.txt"
    verdict = verdict_file.read_text(encoding="utf-8").strip() if verdict_file.exists() else "unknown"
    return {
        "calls": counts["calls"], "chars": sum(counts["shape_chars"].values()), "errors": counts["errors"],
        "shell_calls": counts["shell_calls"], "completed": verdict == "pass", "verdict": verdict,
    }


def profile_rows(results):
    """Return the Markdown rows of the profiles: the runs, the completions and the mean calls, characters and errors."""
    rows = []
    for profile in sorted({run["profile"] for run in results}):
        runs = [run for run in results if run["profile"] == profile]
        count = len(runs)
        rows.append((
            profile, count, sum(run["completed"] for run in runs),
            f"{sum(run['calls'] for run in runs) / count:.1f}", f"{sum(run['chars'] for run in runs) / count:.0f}",
            f"{sum(run['errors'] for run in runs) / count:.1f}", f"{sum(run['shell_calls'] for run in runs) / count:.1f}",
        ))
    return rows


def collect(out, roots):
    """Collect the measures of the runs of a manifest and return the results."""
    manifest = json.loads(Path(out, "manifest.json").read_text(encoding="utf-8"))
    results = []
    for run in manifest:
        measures = run_measures(run["directory"], roots)
        if measures is not None:
            results.append({"task": run["task"], "profile": run["profile"], **measures})
    Path(out, "results.json").write_text(json.dumps(results, indent=1) + "\n", encoding="utf-8")
    return results


def parse_arguments(argv):
    """Return (command, options) of the command line."""
    if not argv or argv[0] not in ("prepare", "collect"):
        raise UsageError("expected prepare or collect")
    options = {"per-domain": "3", "tasks": str(TASKS)}
    index = 1
    while index < len(argv):
        name = argv[index]
        if not name.startswith("--") or index + 1 >= len(argv):
            raise UsageError(f"unknown or incomplete option: {name}")
        options[name[2:]] = argv[index + 1]
        index += 2
    if "out" not in options or (argv[0] == "prepare" and "profiles" not in options):
        raise UsageError("prepare needs --out and --profiles, collect needs --out")
    return argv[0], options


def main(argv):
    """Prepare or collect the runs and return the exit code of the script."""
    try:
        command, options = parse_arguments(argv[1:])
        profiles = [name for name in options.get("profiles", "").split(",") if name]
        bad = [name for name in profiles if name != "bash" and not name.startswith("nurt-")]
        if bad:
            raise UsageError(f"unknown profile: {', '.join(bad)}")
        if command == "prepare":
            manifest = prepare(options["out"], profiles, int(options["per-domain"]), options["tasks"])
            print(f"{len(manifest)} runs prepared in {options['out']}")
            return 0
        results = collect(options["out"], [options.get("root", activity.DEFAULT_ROOTS)])
        print(activity.table(("Profile", "Runs", "Completed", "Calls", "Chars", "Errors", "Shell calls"), profile_rows(results)))
        return 0
    except (UsageError, ValueError) as error:
        print(f"agent_runs.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The exit code")[0].rstrip(), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
