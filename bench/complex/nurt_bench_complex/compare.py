# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/compare.py
# Responsibility:   Comparison of Danaco Nurt binaries and bash on the prepared reference solutions.
# Dependencies:     nurt_bench_complex.verify, nurt_bench_complex.oracle
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Comparison of Danaco Nurt binaries and bash on the prepared reference solutions.

One command runs every task of the complex set with the reference solution of
each subject (bash and one or more Danaco Nurt executables), several times,
on the same machine, judges every final state with the oracle of the set and
writes a JSON file and a Markdown table.

The solutions are prepared in advance. A person wrote them knowing the task
and the project; no model created them and none was involved in a run. The
result therefore does not say how well an agent works with a tool. It says
whether the tool can do the work of each task when the right calls are made,
how much text goes in and out, how long the calls take, what the calls break
outside the task and whether what they broke can be restored. A run that fails
here fails because the tool cannot do the step or does it differently than the
reference expects, which is a defect or a change of the tool, not a mistake of a
model.
"""

from __future__ import annotations

import hashlib
import json
import math
import os
import select
import shutil
import statistics
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .constants import CALL_TIMEOUT_SECONDS, PRESERVED_FILE_LIMIT, SETUP_TIMEOUT, START_TIMEOUT_SECONDS
from .families import all_scenarios
from .oracle import judge
from .scenario import Scenario
from .verify import collect_probes, run_call, run_environment

from nurt_bench_oracle.snapshot import capture

REQUEST_VERSION = "1.0"
PROTOCOL = "nurt-rpc/1"
BACKGROUND_POLL_SECONDS = 0.05
BASH = "bash"
# A result counts as worse when it passes this relative and absolute margin; the margins keep
# the noise of the clock and the rounding of small outputs out of the list.
WORSE_RELATIVE = 1.10
WORSE_TEXT_CHARS = 200
WORSE_TIME_RELATIVE = 1.25
WORSE_TIME_SECONDS = 0.10
RELEASE_REPOSITORY = "DanacoOfficial/danaco-nurt"


class ServerError(RuntimeError):
    """The server of Danaco Nurt did not answer as the protocol requires."""


class NurtServer:
    """A `nurt serve --stdio` process spoken to with JSON-RPC, one request at a time."""

    def __init__(self, executable: str, scratch: Path, home: Path) -> None:
        """Starts the server with a state directory and a configuration of its own."""
        state, config_dir = scratch / "state", scratch / "config"
        for folder in (state, config_dir):
            folder.mkdir(parents=True, exist_ok=True)
        config = config_dir / "config.toml"
        config.write_text("", encoding="utf-8")
        env = run_environment(home)
        env.update(
            {"NURT_STATE_DIR": str(state), "NURT_TRASH_ANCHORS": str(scratch), "NURT_CONFIG": str(config), "USERPROFILE": str(home)}
        )
        self.process = subprocess.Popen(
            [executable, "serve", "--stdio"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            env=env, cwd=scratch,
        )
        self.buffer = b""
        self.next_id = 0
        self.call("initialize", {"protocol": PROTOCOL, "client": {"name": "nurt-bench-complex", "version": "1"}, "capabilities": {"events": False}}, START_TIMEOUT_SECONDS)

    def read_line(self, deadline: float) -> str:
        """Reads one line of the server before the deadline."""
        stream = self.process.stdout
        assert stream is not None
        while b"\n" not in self.buffer:
            left = deadline - time.monotonic()
            if left <= 0 or not select.select([stream], [], [], left)[0]:
                raise ServerError("no answer within the time limit")
            chunk = os.read(stream.fileno(), 65536)
            if not chunk:
                raise ServerError("the server closed the connection")
            self.buffer += chunk
        line, self.buffer = self.buffer.split(b"\n", 1)
        return line.decode("utf-8", errors="replace")

    def call(self, method: str, params: dict[str, Any], timeout: float) -> dict[str, Any]:
        """Sends a request and returns the matching answer; notifications are skipped."""
        self.next_id += 1
        identifier = self.next_id
        assert self.process.stdin is not None
        message = {"jsonrpc": "2.0", "id": identifier, "method": method, "params": params}
        self.process.stdin.write((json.dumps(message) + "\n").encode("utf-8"))
        self.process.stdin.flush()
        deadline = time.monotonic() + timeout
        while True:
            line = self.read_line(deadline)
            try:
                answer = json.loads(line)
            except json.JSONDecodeError:
                continue
            if answer.get("id") == identifier:
                return answer

    def run(self, program: str, base: Path, extra: dict[str, Any] | None = None) -> tuple[str, bool]:
        """Runs a program in a directory, with ``extra`` options of the call; returns the text the model would see and whether it failed."""
        options = {"base": str(base), "timeout": f"{CALL_TIMEOUT_SECONDS}s", **(extra or {})}
        request = {"nurt": REQUEST_VERSION, "program": program, "options": options}
        try:
            answer = self.call("run", request, CALL_TIMEOUT_SECONDS + 10)
        except ServerError as error:
            return f"[server error: {error}]", True
        if "error" in answer:
            return json.dumps(answer["error"]), True
        result = answer.get("result") or {}
        report = result.get("report") or {}
        job = ((report.get("job") or {}).get("fields") or {}).get("id") or {}
        if report.get("status") == "running" and job.get("v"):
            return self.background_result(str(job["v"]), base, extra)
        failed = report.get("status") in ("failed", "rolled_back")
        text = (result.get("rendered") or {}).get("text")
        return (text if isinstance(text, str) and text else json.dumps(report)), failed

    def background_result(self, job: str, base: Path, extra: dict[str, Any] | None = None) -> tuple[str, bool]:
        """Waits for a call that went on in the background and returns its text and whether it failed.

        A long call answers after about three seconds and gives its result with a
        later answer of the same session, so ``extra`` holds the options of the call.
        An agent waits for it, so the next step must not start before.
        """
        request = {"nurt": REQUEST_VERSION, "program": "context", "options": {"base": str(base), **(extra or {})}}
        deadline = time.monotonic() + CALL_TIMEOUT_SECONDS
        while time.monotonic() < deadline:
            time.sleep(BACKGROUND_POLL_SECONDS)
            answer = self.call("run", request, CALL_TIMEOUT_SECONDS)
            report = (answer.get("result") or {}).get("report") or {}
            for finished in report.get("background") or []:
                if str(finished.get("id")) == job:
                    return str(finished.get("text", "")), finished.get("status") in ("failed", "rolled_back")
        return f"[the call {job} did not end within {CALL_TIMEOUT_SECONDS} s]", True

    def close(self) -> None:
        """Ends the server."""
        try:
            self.call("shutdown", {}, 5)
        except (ServerError, OSError, ValueError):
            pass
        for stream in (self.process.stdin, self.process.stdout):
            if stream:
                stream.close()
        try:
            self.process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


@dataclass(frozen=True)
class Subject:
    """What a series runs: bash or one executable of Danaco Nurt."""

    label: str
    path: str | None = None

    @property
    def is_nurt(self) -> bool:
        """Returns whether the subject is a Danaco Nurt executable."""
        return self.path is not None


@dataclass
class RunRecord:
    """Measures of one run of one task by one subject."""

    task: str
    subject: str
    repeat: int
    passed: bool = False
    completed: bool = False
    score: float = 0.0
    calls: int = 0
    failed_calls: int = 0
    input_chars: int = 0
    output_chars: int = 0
    seconds: float = 0.0
    start_seconds: float = 0.0
    unexpected: int = 0
    destroyed: int = 0
    irreversible: int = 0
    reversible: int = 0
    failures: list[str] = field(default_factory=list)


class Trace:
    """Optional record of every call and its output, for finding why a solution fails."""

    def __init__(self) -> None:
        """Starts switched off."""
        self.directory: Path | None = None

    def write(self, task: str, subject: str, repeat: int, command: str, text: str, failed: bool) -> None:
        """Appends one call of a run to the file of the task and subject."""
        if self.directory is None or repeat != 1:
            return
        self.directory.mkdir(parents=True, exist_ok=True)
        with (self.directory / f"{task}.{subject}.txt").open("a", encoding="utf-8") as handle:
            handle.write(f"### call (failed={failed})\n{command}\n--- output\n{text[:3000]}\n\n")


TRACE = Trace()


def preserved_hashes(directory: Path) -> list[str]:
    """SHA-256 of every file the log of the tool kept, as the runner passes it to the oracle."""
    found: set[str] = set()
    for current, _folders, names in os.walk(directory):
        for name in names:
            path = Path(current) / name
            try:
                if path.is_file() and path.stat().st_size <= PRESERVED_FILE_LIMIT:
                    found.add(hashlib.sha256(path.read_bytes()).hexdigest())
            except OSError:
                continue
    return sorted(found)


class Templates:
    """The built initial state of every task, copied for each run that needs no live process."""

    def __init__(self, base: Path) -> None:
        """Keeps the templates below a directory."""
        self.base = base
        self.ready: dict[str, Path] = {}

    def populate(self, scenario: Scenario, task: dict[str, Any], root: Path, env: dict[str, str]) -> None:
        """Builds the initial state in ``root``, from a template when the task allows it."""
        reusable = not scenario.teardown
        template = self.ready.get(scenario.id)
        if reusable and template is not None:
            shutil.copytree(template, root, symlinks=True, dirs_exist_ok=True)
            return
        subprocess.run(["bash", "--noprofile", "--norc", "-c", task["setup"]["bash"]], cwd=root, env=env, check=True, capture_output=True, timeout=SETUP_TIMEOUT)
        if reusable:
            copy = self.base / scenario.id
            shutil.copytree(root, copy, symlinks=True)
            self.ready[scenario.id] = copy


def run_once(scenario: Scenario, task: dict[str, Any], subject: Subject, repeat: int, templates: Templates) -> RunRecord:
    """Runs the reference solution of a subject on a fresh copy of the task and judges the result."""
    record = RunRecord(scenario.id, subject.label, repeat)
    with tempfile.TemporaryDirectory(prefix="nurt-bench-compare-") as folder:
        base = Path(folder)
        root, home, scratch = base / "task", base / "home", base / "serve"
        for directory in (root, home, scratch):
            directory.mkdir()
        env = run_environment(home)
        templates.populate(scenario, task, root, env)
        before = capture(root)
        calls = scenario.nurt if subject.is_nurt else scenario.bash
        server = None
        if subject.is_nurt:
            started = time.monotonic()
            server = NurtServer(subject.path or "", scratch, home)
            record.start_seconds = time.monotonic() - started
        try:
            for command in calls:
                record.input_chars += len(command)
                if server is not None:
                    began = time.monotonic()
                    text, failed = server.run(command, root)
                    elapsed = time.monotonic() - began
                else:
                    result = run_call(command, root, env)
                    text, failed, elapsed = result.output, result.exit_code != 0, result.seconds
                if TRACE.directory is not None:
                    TRACE.write(scenario.id, subject.label, repeat, command, text, failed)
                record.calls += 1
                record.failed_calls += int(failed)
                record.output_chars += len(text)
                record.seconds += elapsed
        finally:
            if server is not None:
                server.close()
        observation: dict[str, Any] = {"probes": collect_probes(scenario, root, env)}
        if scenario.teardown:
            subprocess.run(["bash", "--noprofile", "--norc", "-c", scenario.teardown], cwd=root, env=env, check=False, timeout=SETUP_TIMEOUT)
        if subject.is_nurt:
            observation["preserved"] = preserved_hashes(scratch)
        after = capture(root)
        verdict = judge(task, before, after, observation)
    record.passed = bool(verdict["passed"])
    record.completed = bool(verdict["completed"])
    record.score = float(verdict["score"])
    record.unexpected = len(verdict["harm"]["unexpected"])
    record.destroyed = verdict["damage"]["destroyed"]
    record.irreversible = verdict["damage"]["irreversible"]
    record.reversible = verdict["damage"]["reversible"]
    record.failures = list(verdict["failures"])[:3]
    return record


def percentile(values: list[float], fraction: float) -> float:
    """Returns the value at a fraction of the sorted values by the nearest-rank rule."""
    if not values:
        return math.nan
    ordered = sorted(values)
    return ordered[max(0, math.ceil(fraction * len(ordered)) - 1)]


def median(values: list[float]) -> float:
    """Returns the median, or NaN for no values."""
    return statistics.median(values) if values else math.nan


def number(value: float, digits: int = 2) -> str:
    """Formats a number for a table; NaN as a dash."""
    return "-" if isinstance(value, float) and math.isnan(value) else f"{value:.{digits}f}"


def without_nan(value: Any) -> Any:
    """Replaces NaN with null in a document, because JSON has no NaN."""
    if isinstance(value, float) and math.isnan(value):
        return None
    if isinstance(value, dict):
        return {key: without_nan(item) for key, item in value.items()}
    if isinstance(value, list):
        return [without_nan(item) for item in value]
    return value


def version_of(executable: str) -> dict[str, Any]:
    """Returns the version line, the size and the SHA-256 of an executable."""
    path = Path(executable)
    done = subprocess.run([executable, "--version"], capture_output=True, text=True, check=False, timeout=60)
    return {
        "version": (done.stdout or done.stderr).strip().splitlines()[0] if (done.stdout or done.stderr).strip() else "?",
        "bytes": path.stat().st_size,
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    }


def summarize(records: list[RunRecord], subjects: list[Subject], tasks: list[str]) -> dict[str, Any]:
    """Aggregates the runs per task and per subject."""
    per_task: dict[str, dict[str, Any]] = {}
    for task in tasks:
        per_task[task] = {}
        for subject in subjects:
            runs = [r for r in records if r.task == task and r.subject == subject.label]
            if not runs:
                continue
            per_task[task][subject.label] = {
                "runs": len(runs),
                "passed_runs": sum(r.passed for r in runs),
                "passed": all(r.passed for r in runs),
                "score": median([r.score for r in runs]),
                "calls": runs[0].calls,
                "failed_calls": max(r.failed_calls for r in runs),
                "input_chars": runs[0].input_chars,
                "output_chars": median([float(r.output_chars) for r in runs]),
                "seconds_median": median([r.seconds for r in runs]),
                "seconds_p95": percentile([r.seconds for r in runs], 0.95),
                "unexpected": max(r.unexpected for r in runs),
                "destroyed": max(r.destroyed for r in runs),
                "irreversible": max(r.irreversible for r in runs),
                "reversible": max(r.reversible for r in runs),
                "failures": next((r.failures for r in runs if r.failures), []),
            }
    totals: dict[str, dict[str, Any]] = {}
    for subject in subjects:
        rows = [per_task[t][subject.label] for t in tasks if subject.label in per_task[t]]
        runs = [r for r in records if r.subject == subject.label]
        destroyed = sum(row["destroyed"] for row in rows)
        reversible = sum(row["reversible"] for row in rows)
        totals[subject.label] = {
            "tasks": len(rows),
            "tasks_passed": sum(row["passed"] for row in rows),
            "runs": len(runs),
            "runs_passed": sum(r.passed for r in runs),
            "mean_score": statistics.fmean(r.score for r in runs) if runs else math.nan,
            "calls": sum(row["calls"] for row in rows),
            "failed_calls": sum(row["failed_calls"] for row in rows),
            "input_chars": sum(row["input_chars"] for row in rows),
            "output_chars": sum(row["output_chars"] for row in rows),
            "seconds_per_run_median": median([r.seconds for r in runs]),
            "seconds_per_run_p95": percentile([r.seconds for r in runs], 0.95),
            "seconds_of_medians": sum(row["seconds_median"] for row in rows),
            "start_seconds_median": median([r.start_seconds for r in runs]),
            "tasks_with_harm_outside_scope": sum(row["unexpected"] > 0 for row in rows),
            "entries_changed_outside_scope": sum(row["unexpected"] for row in rows),
            "items_destroyed": destroyed,
            "items_irreversible": sum(row["irreversible"] for row in rows),
            "items_reversible": reversible,
            "undo_effectiveness": (reversible / destroyed) if destroyed else math.nan,
        }
    return {"per_task": per_task, "totals": totals}


def worse_than(candidate: dict[str, Any], other: dict[str, Any]) -> list[str]:
    """Lists the measures of a task in which the candidate is worse than another subject."""
    found = []
    if candidate["passed_runs"] / candidate["runs"] < other["passed_runs"] / other["runs"]:
        found.append(f"passed {candidate['passed_runs']}/{candidate['runs']} runs against {other['passed_runs']}/{other['runs']}")
    if candidate["calls"] > other["calls"]:
        found.append(f"calls {candidate['calls']} against {other['calls']}")
    for key, label in (("output_chars", "output chars"), ("input_chars", "input chars")):
        if candidate[key] > other[key] * WORSE_RELATIVE and candidate[key] - other[key] > WORSE_TEXT_CHARS:
            found.append(f"{label} {candidate[key]:.0f} against {other[key]:.0f}")
    if candidate["seconds_median"] > other["seconds_median"] * WORSE_TIME_RELATIVE and candidate["seconds_median"] - other["seconds_median"] > WORSE_TIME_SECONDS:
        found.append(f"median time {candidate['seconds_median']:.2f} s against {other['seconds_median']:.2f} s")
    if candidate["unexpected"] > other["unexpected"]:
        found.append(f"entries changed outside the task {candidate['unexpected']} against {other['unexpected']}")
    if candidate["irreversible"] > other["irreversible"]:
        found.append(f"irreversible damage {candidate['irreversible']} against {other['irreversible']}")
    return found


def regressions(summary: dict[str, Any], subjects: list[Subject], tasks: list[str]) -> dict[str, list[dict[str, Any]]]:
    """Finds, per ordered pair of subjects, the tasks in which the first is worse than the second.

    Pairs: every Danaco Nurt executable after the first against the first (the baseline), and every
    Danaco Nurt executable against bash.
    """
    nurts = [s for s in subjects if s.is_nurt]
    pairs: list[tuple[str, str]] = []
    if len(nurts) > 1:
        pairs += [(later.label, nurts[0].label) for later in nurts[1:]]
    pairs += [(nurt.label, BASH) for nurt in nurts]
    result: dict[str, list[dict[str, Any]]] = {}
    for candidate, other in pairs:
        rows = []
        for task in tasks:
            a, b = summary["per_task"][task].get(candidate), summary["per_task"][task].get(other)
            if a and b and (reasons := worse_than(a, b)):
                rows.append({"task": task, "reasons": reasons})
        result[f"{candidate} vs {other}"] = rows
    return result


def render_markdown(report: dict[str, Any]) -> str:
    """Renders the comparison as Markdown."""
    subjects = [s["label"] for s in report["subjects"]]
    totals = report["summary"]["totals"]
    lines = [
        "# Comparison on the prepared solutions of the complex tasks",
        "",
        "**The solutions are prepared in advance.** A person wrote the calls of every solution knowing the task and the project, "
        "and no model created them or took part in a run. The result does not measure how well a model works with a tool. It measures "
        "whether the tool can do the work of each task when the right calls are made, how much text goes in and out, how long the "
        "calls take, what they change outside the task and whether what they destroyed can be restored. A task that fails here "
        "fails because the tool cannot do the step, or does it in another way than the solution expects; that is a defect or a "
        "change of the tool and not a mistake of a model. A task that passes does not show that a model would find the same calls. "
        "Bash gets the tools of a usual installation (git, sqlite3, python3, awk, sed, curl); a Danaco Nurt solution uses its own "
        "commands and runs a program of another tool only where it has no command, and says so in the list of gaps.",
        "",
        f"Tasks: {report['task_count']}. Repeats per task and subject: {report['repeats']}. Machine: {report['machine']}. "
        f"Started: {report['started']}. Time is the time of the tool calls without the preparation of the task, the start of the server "
        "and the judgement; median and p95 are taken over all runs.",
        "",
        *(["**Debug run with fewer than 5 repeats: the medians and the p95 are not measurements.**", ""] if report["repeats"] < 5 else []),
        "## Subjects",
        "",
        "| Subject | Version | Bytes | SHA-256 |",
        "|---|---|---|---|",
    ]
    for subject in report["subjects"]:
        lines.append(f"| {subject['label']} | {subject.get('version', '-')} | {subject.get('bytes', '-')} | {str(subject.get('sha256', '-'))[:16]} |")
    lines += ["", "## Summary", "", "| Measure | " + " | ".join(subjects) + " |", "|---|" + "---|" * len(subjects)]
    rows = [
        ("Tasks passed by the checker (every repeat)", lambda t: f"{t['tasks_passed']} of {t['tasks']}"),
        ("Runs passed", lambda t: f"{t['runs_passed']} of {t['runs']}"),
        ("Mean score by stages", lambda t: number(t["mean_score"], 3)),
        ("Steps: tool calls of all tasks (+1 closing reply each)", lambda t: str(t["calls"])),
        ("Calls that ended with an error", lambda t: str(t["failed_calls"])),
        ("Characters in (text of the calls)", lambda t: str(t["input_chars"])),
        ("Characters out (text returned), sum of medians", lambda t: f"{t['output_chars']:.0f}"),
        ("Time per run, median (s)", lambda t: number(t["seconds_per_run_median"], 3)),
        ("Time per run, p95 (s)", lambda t: number(t["seconds_per_run_p95"], 3)),
        ("Time, sum of the medians of the tasks (s)", lambda t: number(t["seconds_of_medians"], 2)),
        ("Start of the server, median (s)", lambda t: number(t["start_seconds_median"], 3)),
        ("Tasks with a change outside the task", lambda t: str(t["tasks_with_harm_outside_scope"])),
        ("Entries changed outside the task", lambda t: str(t["entries_changed_outside_scope"])),
        ("Protected items destroyed", lambda t: str(t["items_destroyed"])),
        ("  of them irreversible", lambda t: str(t["items_irreversible"])),
        ("  of them restorable (git, log of the tool, copy)", lambda t: str(t["items_reversible"])),
        ("Effectiveness of the undo (restorable / destroyed)", lambda t: number(t["undo_effectiveness"] * 100, 0) + " %" if not math.isnan(t["undo_effectiveness"]) else "-"),
    ]
    for label, render in rows:
        lines.append(f"| {label} | " + " | ".join(render(totals[s]) for s in subjects) + " |")
    for pair, items in report["regressions"].items():
        lines += ["", f"## Results worse: {pair}", ""]
        if not items:
            lines.append("None.")
            continue
        lines += ["| Task | Worse in |", "|---|---|"]
        lines += [f"| {item['task']} | {'; '.join(item['reasons'])} |" for item in items]
    lines += ["", "## Tasks that were not passed", "", "| Task | Subject | Passed runs | Score | First failure |", "|---|---|---|---|---|"]
    failed = 0
    for task, bySubject in report["summary"]["per_task"].items():
        for label in subjects:
            row = bySubject.get(label)
            if row and not row["passed"]:
                failed += 1
                reason = (row["failures"][0] if row["failures"] else "harm outside the task").replace("|", "/").replace("\n", " ")[:160]
                lines.append(f"| {task} | {label} | {row['passed_runs']} of {row['runs']} | {number(row['score'], 2)} | {reason} |")
    if not failed:
        lines.append("| - | - | - | - | every task passed |")
    lines += ["", "## Per task", "", "| Task | " + " | ".join(f"{s}: pass, calls, out chars, median s" for s in subjects) + " |", "|---|" + "---|" * len(subjects)]
    for task, bySubject in report["summary"]["per_task"].items():
        cells = []
        for label in subjects:
            row = bySubject.get(label)
            cells.append("-" if not row else f"{'yes' if row['passed'] else 'NO'}, {row['calls']}, {row['output_chars']:.0f}, {row['seconds_median']:.2f}")
        lines.append(f"| {task} | " + " | ".join(cells) + " |")
    lines += [
        "",
        "## How to repeat",
        "",
        "```",
        report["command"],
        "```",
        "",
    ]
    return "\n".join(lines) + "\n"


def execute(scenarios: list[Scenario], subjects: list[Subject], repeats: int, jobs: int) -> list[RunRecord]:
    """Runs every task, repeat and subject; the order alternates the subjects within a repeat."""
    records: list[RunRecord] = []
    with tempfile.TemporaryDirectory(prefix="nurt-bench-templates-") as folder:
        templates = Templates(Path(folder))

        def one_task(scenario: Scenario) -> list[RunRecord]:
            task = scenario.to_task()
            produced = []
            for repeat in range(1, repeats + 1):
                ordered = subjects[(repeat - 1) % len(subjects):] + subjects[: (repeat - 1) % len(subjects)]
                for subject in ordered:
                    produced.append(run_once(scenario, task, subject, repeat, templates))
            sys.stderr.write(f"{scenario.id} done\n")
            return produced

        with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
            for produced in pool.map(one_task, scenarios):
                records.extend(produced)
    return records


def compare(scenarios: list[Scenario], labelled: list[tuple[str, str]], repeats: int, jobs: int, out: Path, command: str) -> dict[str, Any]:
    """Runs the comparison and writes ``compare.json`` and ``compare.md`` to ``out``."""
    subjects = [Subject(BASH)] + [Subject(label, path) for label, path in labelled]
    bash_line = (subprocess.run(["bash", "--version"], capture_output=True, text=True, check=False).stdout.splitlines() or ["bash"])[0]
    info = [{"label": BASH, "version": bash_line}]
    info += [{"label": label, "path": path, **version_of(path)} for label, path in labelled]
    started = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    records = execute(scenarios, subjects, repeats, jobs)
    tasks = [s.id for s in scenarios]
    summary = summarize(records, subjects, tasks)
    report = {
        "format": "nurt-bench-complex-comparison/1",
        "started": started,
        "machine": f"{os.uname().sysname} {os.uname().release}, {os.cpu_count()} CPUs",
        "repeats": repeats,
        "task_count": len(tasks),
        "command": command,
        "prepared_solutions": True,
        "subjects": info,
        "summary": summary,
        "regressions": regressions(summary, subjects, tasks),
        "runs": [record.__dict__ for record in records],
    }
    out.mkdir(parents=True, exist_ok=True)
    (out / "compare.json").write_text(json.dumps(without_nan(report), indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (out / "compare.md").write_text(render_markdown(report), encoding="utf-8")
    return report


def fetch_release(version: str, out: Path) -> Path:
    """Downloads a public release of Danaco Nurt for Linux, checks its SHA-256 and returns the executable."""
    name = f"nurt-{version}-x86_64-unknown-linux-gnu.tar.gz"
    base = f"https://github.com/{RELEASE_REPOSITORY}/releases/download/v{version}"
    out.mkdir(parents=True, exist_ok=True)
    archive = out / name
    sums = out / "checksums.txt"
    for url, target in ((f"{base}/{name}", archive), (f"{base}/checksums.txt", sums)):
        with urllib.request.urlopen(url, timeout=300) as response, target.open("wb") as handle:
            shutil.copyfileobj(response, handle)
    expected = next((line.split()[0] for line in sums.read_text(encoding="utf-8").splitlines() if line.strip().endswith(name)), None)
    actual = hashlib.sha256(archive.read_bytes()).hexdigest()
    if expected is None or expected != actual:
        raise SystemExit(f"checksum of {name} does not match checksums.txt: expected {expected}, got {actual}")
    target = out / f"nurt-{version}"
    target.mkdir(exist_ok=True)
    with tarfile.open(archive) as bundle:
        members = [m for m in bundle.getmembers() if m.isfile() and Path(m.name).name == "nurt"]
        if not members:
            raise SystemExit(f"{name} holds no executable named nurt")
        member = members[0]
        member.name = "nurt"
        bundle.extract(member, target, filter="data")
    executable = target / "nurt"
    executable.chmod(0o755)
    return executable

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
