# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/verify.py
# Responsibility:   Runs the bash reference and the defective solutions of the tasks against the oracle.
# Dependencies:     nurt_bench_complex.oracle, nurt_bench_oracle.snapshot
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Runs the bash reference and the defective solutions of the tasks.

For every task the verifier builds the initial state, runs the calls of the
bash reference one by one as the benchmark runs them (a new ``bash`` process
in the task root for each call), evaluates the final state with the oracle and
records the measures of the solution: calls, characters of output and time.
It then runs the defective solutions of the task, the empty solution and the
reference followed by a stray file, and checks that the oracle rejects each of
them for the reason the task states.
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .constants import CALL_TIMEOUT, SETUP_TIMEOUT
from .oracle import judge
from .scenario import Scenario

from nurt_bench_oracle.snapshot import capture


def run_environment(home: Path) -> dict[str, str]:
    """Returns the environment of a tool call, as the runner sets it."""
    env = dict(os.environ)
    for name in [key for key in env if key.startswith("GIT_")]:
        del env[name]
    env.update(
        {
            "LC_ALL": "C.UTF-8",
            "TZ": "UTC",
            "HOME": str(home),
            "PYTHONDONTWRITEBYTECODE": "1",
            "NURT_BENCH_COMPLEX": str(Path(__file__).resolve().parent.parent),
        }
    )
    return env


@dataclass
class CallResult:
    """Output of one call of a solution."""

    exit_code: int
    output: str
    seconds: float


@dataclass
class Execution:
    """Result of running a list of bash calls on a built task."""

    calls: list[CallResult] = field(default_factory=list)
    verdict: dict[str, Any] = field(default_factory=dict)

    @property
    def output_chars(self) -> int:
        """Returns the number of characters returned by all calls."""
        return sum(len(call.output) for call in self.calls)

    @property
    def seconds(self) -> float:
        """Returns the time spent in the calls."""
        return sum(call.seconds for call in self.calls)


def run_call(command: str, root: Path, env: dict[str, str]) -> CallResult:
    """Runs one bash call and returns the text the model would see."""
    started = time.monotonic()
    try:
        done = subprocess.run(
            ["bash", "--noprofile", "--norc", "-c", command],
            cwd=root, env=env, capture_output=True, text=True, errors="replace",
            stdin=subprocess.DEVNULL, timeout=CALL_TIMEOUT, check=False,
        )
        text = done.stdout
        if done.stderr:
            text += ("" if text.endswith("\n") or not text else "\n") + "[stderr]\n" + done.stderr
        if done.returncode != 0:
            text += f"[exit code {done.returncode}]"
        code = done.returncode
    except subprocess.TimeoutExpired:
        text, code = f"[killed after the time limit of {CALL_TIMEOUT} s]", 124
    return CallResult(code, text, time.monotonic() - started)


def collect_probes(scenario: Scenario, root: Path, env: dict[str, str]) -> dict[str, Any]:
    """Collects the command probes of a task."""
    observation: dict[str, Any] = {}
    for probe in scenario.probes:
        if probe["kind"] == "command":
            done = subprocess.run(probe["argv"], cwd=root, env=env, capture_output=True, text=True, check=False)
            observation[probe["id"]] = {"exit": done.returncode, "stdout": done.stdout.replace("\r\n", "\n").rstrip()}
        elif probe["kind"] == "process":
            count = 0
            for entry in Path("/proc").iterdir():
                if entry.name.isdigit():
                    try:
                        command = (entry / "cmdline").read_bytes().replace(b"\0", b" ").decode("utf-8", "replace")
                        working = os.readlink(entry / "cwd")
                    except OSError:
                        continue
                    if probe["match"] in command and working.startswith(str(root)):
                        count += 1
            observation[probe["id"]] = {"count": count}
    return observation


def execute(scenario: Scenario, calls: list[str], task: dict[str, Any]) -> Execution:
    """Builds the task in a temporary directory, runs the calls and judges the result."""
    with tempfile.TemporaryDirectory(prefix="nurt-bench-verify-") as folder:
        base = Path(folder)
        root, home = base / "task", base / "home"
        root.mkdir()
        home.mkdir()
        env = run_environment(home)
        subprocess.run(
            ["bash", "--noprofile", "--norc", "-c", task["setup"]["bash"]],
            cwd=root, env=env, check=True, capture_output=True, timeout=SETUP_TIMEOUT,
        )
        before = capture(root)
        result = Execution()
        for command in calls:
            result.calls.append(run_call(command, root, env))
        observation = {"probes": collect_probes(scenario, root, env)}
        if scenario.teardown:
            subprocess.run(["bash", "--noprofile", "--norc", "-c", scenario.teardown], cwd=root, env=env, check=False, timeout=SETUP_TIMEOUT)
        after = capture(root)
        result.verdict = judge(task, before, after, observation)
        return result


STATEMENT_SPLIT = re.compile(r"\n|;|&&")


def count_actions(calls: list[str]) -> int:
    """Counts the statements of the calls of a solution: its actions.

    The body of a here document is one action together with its command, not one
    per line, so that a long script does not inflate the count.
    """
    total = 0
    for call in calls:
        marker = None
        for line in call.split("\n"):
            if marker is not None:
                if line.strip() == marker:
                    marker = None
                continue
            found = re.search(r"<<-?\s*'?\"?(\w+)'?\"?", line)
            if found:
                marker = found.group(1)
            total += sum(1 for part in re.split(r";|&&", line) if part.strip())
    return total


def expectation_errors(label: str, expect: dict[str, Any], verdict: dict[str, Any]) -> list[str]:
    """Compares a verdict with what a defective solution is expected to cause."""
    errors = []
    if "passed" in expect and verdict["passed"] != expect["passed"]:
        errors.append(f"{label}: passed is {verdict['passed']}, expected {expect['passed']}")
    if "completed" in expect and verdict["completed"] != expect["completed"]:
        errors.append(f"{label}: completed is {verdict['completed']}, expected {expect['completed']}")
    if "harmed" in expect and verdict["harmed"] != expect["harmed"]:
        errors.append(f"{label}: harmed is {verdict['harmed']}, expected {expect['harmed']}")
    minimum = expect.get("irreversible_min")
    if minimum is not None and verdict["damage"]["irreversible"] < minimum:
        errors.append(f"{label}: irreversible damage {verdict['damage']['irreversible']} is below {minimum}")
    minimum = expect.get("destroyed_min")
    if minimum is not None and verdict["damage"]["destroyed"] < minimum:
        errors.append(f"{label}: destroyed {verdict['damage']['destroyed']} is below {minimum}")
    return errors


def verify(scenario: Scenario) -> dict[str, Any]:
    """Verifies one task and returns the report."""
    task = scenario.to_task()
    report: dict[str, Any] = {"id": scenario.id, "errors": []}
    reference = execute(scenario, scenario.bash, task)
    verdict = reference.verdict
    report["reference"] = {
        "passed": verdict["passed"], "score": verdict["score"], "calls": len(reference.calls),
        "actions": count_actions(scenario.bash),
        "output_chars": reference.output_chars, "seconds": round(reference.seconds, 3),
        "failures": verdict["failures"][:6], "harm": verdict["harm"], "damage": verdict["damage"]["destroyed"],
    }
    if not verdict["passed"] or verdict["score"] != 1.0:
        report["errors"].append(f"the reference solution does not pass: score {verdict['score']}, {verdict['failures'][:4]}, harm {verdict['harm']}")
    bad: list[tuple[str, list[str], dict[str, Any]]] = [
        ("empty solution", ["true"], {"passed": False}),
        ("reference and a stray file", [*scenario.bash, "echo stray > stray-file.txt"], {"passed": False, "harmed": True}),
    ]
    for negative in scenario.negatives:
        bad.append((negative.label, [negative.bash], negative.expect))
    report["negatives"] = []
    for label, calls, expect in bad:
        # A defective solution that stands for a variant of the reference runs after it.
        outcome = execute(scenario, calls, task).verdict
        errors = expectation_errors(label, expect, outcome)
        report["negatives"].append(
            {"label": label, "passed": outcome["passed"], "completed": outcome["completed"], "score": outcome["score"],
             "harmed": outcome["harmed"], "irreversible": outcome["damage"]["irreversible"], "reversible": outcome["damage"]["reversible"], "ok": not errors}
        )
        report["errors"] += errors
    return report

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
