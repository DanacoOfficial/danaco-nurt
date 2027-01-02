# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/__main__.py
# Responsibility:   Command line of the complex task set: oracle, task files, verification, mock scripts.
# Dependencies:     nurt_bench_complex
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Command line of the complex task set.

Without a command the program is the oracle of the runner: it reads one run
as JSON on standard input and writes the verdict. The commands are:

* ``build-tasks``: writes the task documents to ``tasks/``;
* ``check-tasks``: fails when the task documents differ from the generators;
* ``verify``: runs the bash reference and the defective solutions;
* ``mishaps``: makes the same mistakes with bash and with Danaco Nurt and measures the way back;
* ``mock``: writes the mock model script of the reference solutions;
* ``list``: prints the tasks.
"""

from __future__ import annotations

import argparse
import json
import os
import shlex
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any, Mapping

from . import statecache
from .compare import TRACE, compare, fetch_release
from .families import all_scenarios
from .mishaps import compare_mishaps
from .oracle import judge
from .scenario import Scenario
from .verify import verify

ROOT = Path(__file__).resolve().parent.parent
TASKS_DIR = ROOT / "tasks"
MOCK_FORMAT = "nurt-bench-mock/1"


def dump(document: Any) -> str:
    """Serializes a document the way the task files are stored."""
    return json.dumps(document, indent=2, ensure_ascii=False, sort_keys=False) + "\n"


def selected(identifiers: list[str] | None) -> list[Scenario]:
    """Returns the tasks named by the options, or all of them."""
    scenarios = list(all_scenarios())
    if not identifiers:
        return scenarios
    return [s for s in scenarios if any(item in s.id for item in identifiers)]


def task_document(scenario: Scenario) -> dict[str, Any]:
    """Builds the task document including the digest of the initial state."""
    return scenario.to_task(scenario.state_digest())


def build_tasks(args: argparse.Namespace) -> int:
    """Writes the task documents and the file of the commit identifiers they use."""
    if args.id:
        sys.stderr.write("build-tasks writes the state file of the whole set; do not give --id\n")
        return 2
    os.environ[statecache.MODE_VARIABLE] = statecache.REFRESH
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    scenarios = selected(None)
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        documents = list(pool.map(task_document, scenarios))
    for document in documents:
        (out / f"{document['id']}.json").write_text(dump(document), encoding="utf-8")
    keys = statecache.write_computed()
    sys.stdout.write(f"wrote {len(documents)} task files to {out} and {keys} identifiers to {statecache.STATE_FILE.name}\n")
    return 0


def check_tasks(args: argparse.Namespace) -> int:
    """Compares the task files and the state file with what the generators produce."""
    os.environ[statecache.MODE_VARIABLE] = statecache.FRESH
    out = Path(args.out)
    stale = []
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        documents = list(pool.map(task_document, selected(args.id)))
    for document in documents:
        path = out / f"{document['id']}.json"
        if not path.is_file() or path.read_text(encoding="utf-8") != dump(document):
            stale.append(document["id"])
    different = statecache.mismatches()
    if stale or different:
        if stale:
            sys.stderr.write(f"{len(stale)} task files differ from the generators: {', '.join(stale[:10])}\n")
        if different:
            sys.stderr.write(f"{len(different)} identifiers of state.json differ: {', '.join(different[:10])}\n")
        return 1
    sys.stdout.write(f"{len(documents)} task files and the state file match the generators\n")
    return 0


def run_verify(args: argparse.Namespace) -> int:
    """Verifies the reference and the defective solutions of the tasks."""
    scenarios = selected(args.id)
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        reports = list(pool.map(verify, scenarios))
    failed = 0
    for report in reports:
        reference = report["reference"]
        state = "ok  " if not report["errors"] else "FAIL"
        sys.stdout.write(
            f"{state} {report['id']:<16} score {reference['score']:.2f} calls {reference['calls']:>3} "
            f"chars {reference['output_chars']:>7} s {reference['seconds']:>6.2f}  "
            f"negatives {sum(1 for n in report['negatives'] if n['ok'])}/{len(report['negatives'])}\n"
        )
        for error in report["errors"]:
            sys.stdout.write(f"     {error}\n")
        failed += bool(report["errors"])
    if args.report:
        Path(args.report).write_text(dump(reports), encoding="utf-8")
    sys.stdout.write(f"{len(reports) - failed} of {len(reports)} tasks verified\n")
    return 1 if failed else 0


def check_nurt(args: argparse.Namespace) -> int:
    """Parses and binds every Danaco Nurt call of the references without running it."""
    failed = 0
    total = 0
    with tempfile.TemporaryDirectory(prefix="nurt-bench-check-") as folder:
        base = Path(folder) / "task"
        base.mkdir()
        env = {**os.environ, "NURT_STATE_DIR": str(Path(folder) / "state"), "NURT_CONFIG": str(Path(folder) / "config.toml"), "HOME": folder}
        (Path(folder) / "config.toml").write_text("", encoding="utf-8")
        server = subprocess.Popen(
            [args.nurt, "serve", "--stdio"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, env=env,
        )

        def call_server(method: str, params: dict[str, Any], identifier: int) -> dict[str, Any]:
            assert server.stdin is not None and server.stdout is not None
            server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": identifier, "method": method, "params": params}) + "\n")
            server.stdin.flush()
            while True:
                answer = json.loads(server.stdout.readline())
                if answer.get("id") == identifier:
                    return answer

        call_server("initialize", {"protocol": "nurt-rpc/1", "client": {"name": "nurt-bench-complex", "version": "0"}, "capabilities": {"events": False}}, 1)
        identifier = 1
        for scenario in selected(args.id):
            for number, call in enumerate(scenario.nurt, start=1):
                total += 1
                identifier += 1
                answer = call_server("check", {"nurt": "1.0", "program": call, "options": {"base": str(base)}}, identifier)
                report = (answer.get("result") or {}).get("report") or {}
                problem = answer.get("error") or (report.get("error") if report.get("status") == "failed" else None)
                if problem:
                    failed += 1
                    message = str(problem.get("message", ""))[:130].replace("\n", " ")
                    sys.stdout.write(f"{scenario.id} call {number}: {problem.get('code', '?')} {message}\n")
        server.terminate()
    sys.stdout.write(f"{total - failed} of {total} calls parse and bind\n")
    return 1 if failed else 0


MINIMUM_REPEATS = 5


def labelled_executables(items: list[str]) -> list[tuple[str, str]] | None:
    """Reads the ``--nurt`` options, or reports the wrong one and returns nothing."""
    labelled = []
    for item in items:
        label, separator, path = item.partition("=")
        if not separator or not label or not Path(path).is_file() or label == "bash":
            sys.stderr.write(f"--nurt {item!r} is not LABEL=PATH of an existing file (the label bash is taken)\n")
            return None
        labelled.append((label, str(Path(path).resolve())))
    if len({label for label, _ in labelled}) != len(labelled):
        sys.stderr.write("the labels of --nurt must differ\n")
        return None
    return labelled


def run_mishaps(args: argparse.Namespace) -> int:
    """Makes the mistakes with bash and with Danaco Nurt executables and measures the way back."""
    if args.repeats < MINIMUM_REPEATS and not args.allow_few_repeats:
        sys.stderr.write(f"--repeats must be at least {MINIMUM_REPEATS}\n")
        return 2
    labelled = labelled_executables(args.nurt)
    if labelled is None:
        return 2
    report = compare_mishaps(labelled, args.repeats, Path(args.out), args.id)
    sys.stdout.write((Path(args.out) / "mishaps.md").read_text(encoding="utf-8"))
    if report["unequal_damage"]:
        sys.stdout.write(f"the tools did not do the same damage in: {', '.join(report['unequal_damage'])}\n")
    return 0


def run_compare(args: argparse.Namespace) -> int:
    """Runs the comparison of bash and of Danaco Nurt executables on the prepared solutions."""
    if args.repeats < MINIMUM_REPEATS and not args.allow_few_repeats:
        sys.stderr.write(f"--repeats must be at least {MINIMUM_REPEATS}: a median and a p95 need that many runs\n")
        return 2
    labelled = labelled_executables(args.nurt)
    if labelled is None:
        return 2
    command = "python3 -m nurt_bench_complex " + shlex.join(sys.argv[1:])
    if args.trace:
        TRACE.directory = Path(args.trace)
    report = compare(selected(args.id), labelled, args.repeats, args.jobs, Path(args.out), command)
    sys.stdout.write((Path(args.out) / "compare.md").read_text(encoding="utf-8"))
    sys.stdout.write(f"\nwrote {Path(args.out) / 'compare.json'} and {Path(args.out) / 'compare.md'} ({len(report['runs'])} runs)\n")
    return 0


def run_fetch(args: argparse.Namespace) -> int:
    """Downloads a release of Danaco Nurt and prints the path of its executable."""
    sys.stdout.write(str(fetch_release(args.version, Path(args.out))) + "\n")
    return 0


def mock_script(condition: str) -> dict[str, Any]:
    """Builds the mock model script that replays the reference solutions."""
    argument = "command" if condition == "bash" else "program"
    scripts = []
    for scenario in all_scenarios():
        calls = scenario.bash if condition == "bash" else scenario.nurt
        steps = [
            {"text": "", "tool_calls": [{"id": f"call-{number}", "input": {argument: call}}]}
            for number, call in enumerate(calls, start=1)
        ]
        steps.append({"text": "The task is done."})
        scripts.append({"task": scenario.id, "condition": condition, "steps": steps})
    return {"format": MOCK_FORMAT, "id": f"reference-{condition}", "scripts": scripts}


def write_mock(args: argparse.Namespace) -> int:
    """Writes the mock model script of one condition."""
    Path(args.out).write_text(dump(mock_script(args.condition)), encoding="utf-8")
    return 0


def list_tasks(args: argparse.Namespace) -> int:
    """Prints the tasks with their domains and counts."""
    for scenario in selected(args.id):
        sys.stdout.write(f"{scenario.id:<16} domain {scenario.domain:>2} {scenario.family:<12} bash {len(scenario.bash):>2} nurt {len(scenario.nurt):>2}\n")
    return 0


def judge_run(run: Mapping[str, Any]) -> dict[str, Any]:
    """Evaluates one run given as ``{"task", "before", "after", "observation"}``."""
    for name in ("task", "before", "after"):
        if not isinstance(run.get(name), Mapping):
            raise ValueError(f"input lacks the object member {name}")
    return judge(run["task"], run["before"], run["after"], run.get("observation") or {})


def run_oracle() -> int:
    """Reads a run from standard input and writes the verdict."""
    try:
        verdict = judge_run(json.load(sys.stdin))
    except (ValueError, KeyError) as error:
        sys.stderr.write(f"invalid run: {error}\n")
        return 2
    sys.stdout.write(json.dumps(verdict, sort_keys=True, ensure_ascii=False) + "\n")
    return 0 if verdict["passed"] else 1


def main(argv: list[str]) -> int:
    """Runs the command line."""
    if not argv:
        return run_oracle()
    parser = argparse.ArgumentParser(prog="nurt_bench_complex")
    commands = parser.add_subparsers(dest="command", required=True)
    for name, handler in (("build-tasks", build_tasks), ("check-tasks", check_tasks), ("verify", run_verify), ("list", list_tasks)):
        sub = commands.add_parser(name)
        sub.add_argument("--id", action="append", default=None, help="task identifier or a part of it; repeatable")
        sub.add_argument("--jobs", type=int, default=4)
        sub.add_argument("--out", default=str(TASKS_DIR))
        sub.add_argument("--report", default=None)
        sub.set_defaults(handler=handler)
    check = commands.add_parser("check-nurt")
    check.add_argument("--nurt", required=True, help="path of the nurt executable")
    check.add_argument("--id", action="append", default=None)
    check.set_defaults(handler=check_nurt)
    compare_parser = commands.add_parser("compare", help="run the prepared solutions with bash and with Danaco Nurt executables and compare them")
    compare_parser.add_argument("--nurt", action="append", required=True, metavar="LABEL=PATH", help="a Danaco Nurt executable; give the baseline first and the candidate last")
    compare_parser.add_argument("--repeats", type=int, default=MINIMUM_REPEATS, help=f"runs per task and subject (at least {MINIMUM_REPEATS})")
    compare_parser.add_argument("--allow-few-repeats", action="store_true", help="debugging only: accept fewer repeats; the report says it is not a measurement")
    compare_parser.add_argument("--id", action="append", default=None, help="task identifier or a part of it; repeatable")
    compare_parser.add_argument("--jobs", type=int, default=1, help="tasks run at the same time; keep 1 for timing")
    compare_parser.add_argument("--out", required=True, help="directory of compare.json and compare.md")
    compare_parser.add_argument("--trace", default=None, help="debugging: directory that receives every call of the first repeat with its output")
    compare_parser.set_defaults(handler=run_compare)
    mishaps_parser = commands.add_parser("mishaps", help="make the same mistakes with bash and with Danaco Nurt executables and measure the way back")
    mishaps_parser.add_argument("--nurt", action="append", required=True, metavar="LABEL=PATH", help="a Danaco Nurt executable; repeatable")
    mishaps_parser.add_argument("--repeats", type=int, default=MINIMUM_REPEATS)
    mishaps_parser.add_argument("--allow-few-repeats", action="store_true", help="debugging only")
    mishaps_parser.add_argument("--id", action="append", default=None, help="mishap identifier or a part of it; repeatable")
    mishaps_parser.add_argument("--out", required=True, help="directory of mishaps.json and mishaps.md")
    mishaps_parser.set_defaults(handler=run_mishaps)
    fetch = commands.add_parser("fetch-release", help="download a public release of Danaco Nurt for Linux and check its SHA-256")
    fetch.add_argument("version", help="for example 0.1.18")
    fetch.add_argument("--out", required=True)
    fetch.set_defaults(handler=run_fetch)
    mock = commands.add_parser("mock")
    mock.add_argument("--condition", choices=["bash", "nurt"], required=True)
    mock.add_argument("--out", required=True)
    mock.set_defaults(handler=write_mock)
    args = parser.parse_args(argv)
    return args.handler(args)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
