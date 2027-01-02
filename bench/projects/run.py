# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/projects/run.py
# Responsibility:   Runs an agent through the stages of a project with one tool, records the calls and judges every stage.
# Dependencies:     bench/complex (the server of Danaco Nurt)
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-31
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Commands of the benchmark of projects.

    run.py start RUN PROJECT bash|nurt [NURT]   builds the project and starts the host of the run
    run.py step RUN                             runs the command from the standard input, prints what the agent sees
    run.py stage RUN                            keeps the state of the stage that ends, prints the goal of the next one
    run.py judge RUN...                         judges the kept states and writes the results as JSON lines
    run.py prompt RUN JOB bash|nurt [NURT LIMIT] prints the text for the agent of the run

The project `practice` has no goals: an agent that does not know its tool learns it there. A run with Danaco Nurt gives
its first goal only when the calls of RUN-practice hold every lesson and every exercise.
"""

import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
RUNS = Path(os.environ.get("NURT_BENCH_RUNS", str(Path.home() / "project-runs")))
# The harness of the agent keeps a longer answer from it (10 000 characters).
LONGEST_ANSWER = 9000
CALL_SECONDS = 300
WRAPPERS = {"step": "step", "next": "stage"}
# What an agent has to read and to use successfully in RUN-practice before the first goal.
LESSONS = {f'help "{name}"': rf'^\s*help\s+"{re.escape(name)}"' for name in ("syntax", "corrections", "read", "write", "edit", "replace", "run", "undo", "task")}
LESSONS.update({f'help skill: "{name}"': rf'^\s*help\s+skill:\s*"{name}"' for name in (
    "text-editing", "trash-undo", "running-programs", "whole-tasks", "documents", "functions", "large-results", "session-context")})
EXERCISES = {
    "read a whole project: find ... |> read": r'find .*\|>\s*read\b',
    'write a file with a raw text of three or more #: write "..." r###"..."###': r'write\s+"[^"]+"\s+r###+"',
    "edit with several changes": r'edit\s+"[^"]+"\s+changes:\s*\[\s*\{.*?\}\s*,\s*\{',
    "replace in many files with glob:": r'^\s*replace\b.*\bglob:',
    'a program of Python in the call: run ["python3", "-c", r###"..."###]': r'run\s*\[\s*"python3"[^\]]*?"-c",\s*r###+"',
    "a check that stops the call: assert": r'\|>\s*assert\b',
    "steps { ... }": r'^\s*steps\s*\{',
    "each ... { ... }": r'^\s*each\s*\(',
    "when ... { ... } otherwise { ... }": r'^\s*when\b.*?\botherwise\b',
    "history": r'^\s*history\b',
    "undo of one operation: undo N": r'^\s*undo\s+\d+\s*$',
    "undo of some files of an operation: undo N paths: [...]": r'^\s*undo\s+\d+\s+paths:',
    "back to a point: undo to: N": r'^\s*undo\s+to:',
    "session.mark and undo since:": r'^\s*undo\s+since:',
    "a program that deletes or overwrites files, to take its changes back": r'"-c",\s*r?#*".*?(unlink|remove|write_)',
    "redo": r'^\s*redo\b',
    "task with changes: and commit:": r'^\s*task\b(?=.*\bchanges:)(?=.*\bcommit:)',
}
LONG_CALL = 12


def not_learned(run):
    """Returns the lessons and the exercises that the calls of the practice of the run do not hold yet."""
    kept = RUNS / f"{run}-practice" / "calls.jsonl"
    calls = [json.loads(line) for line in kept.read_text(encoding="utf-8").splitlines()] if kept.is_file() else []
    done = [call["command"] for call in calls if not call["failed"]]
    missing = [name for name, form in {**LESSONS, **EXERCISES}.items() if not any(re.search(form, text, re.DOTALL | re.MULTILINE) for text in done)]
    if not any(actions("nurt", text) >= LONG_CALL for text in done):
        missing.append(f"one call with a whole task of at least {LONG_CALL} actions: read, change, test, commit, check, show")
    return missing


def bash(command, root, env):
    """Runs one command in bash and returns the text that the agent sees and whether it failed."""
    with subprocess.Popen(["bash", "--noprofile", "--norc", "-c", command], cwd=root, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True) as done:
        try:
            text = done.communicate(timeout=CALL_SECONDS)[0].decode("utf-8", "replace")
        except subprocess.TimeoutExpired:
            # The programs that the command started hold the output open as well.
            os.killpg(done.pid, signal.SIGKILL)
            text = done.communicate()[0].decode("utf-8", "replace")
            return text + f"[stopped after {CALL_SECONDS} s]", True
    return text + (f"[exit code {done.returncode}]" if done.returncode else ""), done.returncode != 0


class Host:
    """The project of one run with its tool, its copies after every stage and its records."""

    def __init__(self, run, project, tool, nurt):
        """Builds the project, keeps its first state and starts the server of Danaco Nurt when the run uses it."""
        sys.path[:0] = [str(HERE), str(HERE.parent / "complex")]
        import scenarios  # pylint: disable=import-outside-toplevel
        from nurt_bench_complex import compare, verify  # pylint: disable=import-outside-toplevel

        self.project = scenarios.PRACTICE if project == "practice" else scenarios.PROJECTS[project]
        self.tool, self.base = tool, RUNS / run
        root, home, state = self.base / "work" / project, self.base / "home", self.base / "state"
        for folder in (root, home, state, self.base / "copies"):
            folder.mkdir(parents=True)
        self.context = scenarios.Context(root, self.base / "copies")
        self.project.build(root)
        self.copy(0)
        self.env = verify.run_environment(home)
        del self.env["NURT_BENCH_COMPLEX"]
        self.server = compare.NurtServer(nurt, state, home) if tool == "nurt" else None
        self.run = run
        self.number, self.calls, self.began = 0, [], time.time()

    def copy(self, number):
        """Keeps the state of the project after the stage."""
        shutil.copytree(self.context.root, self.context.at(number), symlinks=True)

    def record(self, name, value):
        """Appends a record to a file of the run."""
        with open(self.base / name, "a", encoding="utf-8") as file:
            file.write(json.dumps(value, ensure_ascii=False) + "\n")

    def step(self, command):
        """Runs one command of the agent to its end, records the call and returns the answer."""
        began = time.monotonic()
        text, failed = self.server.run(command, self.context.root, {"budget_chars": LONGEST_ANSWER, "session": self.run}) if self.server else bash(command, self.context.root, self.env)
        if len(text) > LONGEST_ANSWER:
            text = text[: LONGEST_ANSWER // 2] + "\n[... shortened ...]\n" + text[-LONGEST_ANSWER // 2:]
        call = {"stage": self.number, "command": command, "text": text, "failed": failed, "seconds": round(time.monotonic() - began, 3)}
        self.calls.append(call)
        self.record("calls.jsonl", call)
        return text

    def stage(self):
        """Keeps the state of the stage that ends and gives the goal of the next one; the judgement follows after the run."""
        missing = not_learned(self.run) if self.tool == "nurt" and self.project.stages and not self.number else []
        if missing:
            return (f"NOT YET. The project starts when you know the tool. Still to be done, without an error, in {self.run}-practice:\n- "
                    + "\n- ".join(missing))
        if self.number:
            self.copy(self.number)
            self.record("ends.jsonl", {"stage": self.number, "elapsed_seconds": round(time.time() - self.began)})
        if self.number == len(self.project.stages):
            return "THE PROJECT IS FINISHED."
        stage = self.project.stages[self.number]
        if stage.event:
            stage.event(self.context)
        self.number, self.began = self.number + 1, time.time()
        return stage.goal

    def serve(self):
        """Answers the requests of the commands `step` and `stage`."""
        with socket.socket(socket.AF_UNIX) as door:
            door.bind(str(self.base / "socket"))
            door.listen(4)
            while True:
                link, _ = door.accept()
                with link, link.makefile("rwb") as stream:
                    ask = json.loads(stream.readline())
                    answer = self.step(ask["command"]) if "command" in ask else self.stage()
                    stream.write((json.dumps(answer) + "\n").encode())
                    stream.flush()


def judge(run):
    """Judges every kept state of a run; a check works on a copy, so that it can be repeated."""
    sys.path[:0] = [str(HERE)]
    import scenarios  # pylint: disable=import-outside-toplevel

    base = RUNS / run
    project = scenarios.PROJECTS[next((base / "work").iterdir()).name]
    tool = "nurt" if (base / "state").is_dir() and any((base / "state").iterdir()) else "bash"
    calls, ends = ([json.loads(line) for line in (base / name).read_text(encoding="utf-8").splitlines()] for name in ("calls.jsonl", "ends.jsonl"))
    results = []
    for end in ends:
        number, stage = end["stage"], project.stages[end["stage"] - 1]
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / project.name
            shutil.copytree(base / "copies" / str(number), root, symlinks=True)
            try:
                checks = {k: round(float(v), 4) for k, v in stage.check(scenarios.Context(root, base / "copies")).items()}
            except Exception as error:  # pylint: disable=broad-exception-caught
                checks = {f"check failed: {type(error).__name__}: {error}": 0.0}
        own = [c for c in calls if c["stage"] == number]
        results.append({
            "run": run, "project": project.name, "tool": tool, "stage": number, "name": stage.name, "restores": stage.restores,
            "passed": all(v == 1.0 for v in checks.values()), "score": round(sum(checks.values()) / len(checks), 4), "checks": checks,
            "calls": len(own), "failed_calls": sum(c["failed"] for c in own), "characters_in": sum(len(c["command"]) for c in own),
            "characters_out": sum(len(c["text"]) for c in own), "tool_seconds": round(sum(c["seconds"] for c in own), 2),
            "elapsed_seconds": end["elapsed_seconds"], "actions": sum(actions(tool, c["command"]) for c in own)})
    return results


def actions(tool, command):
    """Returns how many commands the text of a call holds: the stages of Danaco Nurt, or the simple commands of bash.

    Texts in quotes and here-documents are contents and not commands.
    """
    command = re.sub(r"<<-?\s*['\"]?(\w+)['\"]?(.*?)\n.*?^\s*\1$", r"\2", command, flags=re.DOTALL | re.MULTILINE)
    command = re.sub(r'r(#+)".*?"\1', "text", command, flags=re.DOTALL)
    command = re.sub(r'"(?:\\.|[^"\\])*"' + (r"|'[^']*'" if tool == "bash" else ""), "text", command, flags=re.DOTALL)
    command = re.sub(r"(?m)(^|\s)#.*$", "", command)
    if tool == "bash":
        command = command.replace("\\\n", " ")
    else:
        while re.search(r"\[[^\[\]]*\]|\([^()]*\)", command):
            command = re.sub(r"\[[^\[\]]*\]|\([^()]*\)", "list", command)
    parts = re.split(r"\n|;|&&|\|\||\|>?|[{}]", command)
    words = {"then", "do", "done", "fi", "else", "esac", "otherwise"}
    return sum(1 for part in parts if part.strip() and part.strip() not in words)


def described(nurt):
    """Returns the description of the tool that the program gives to every agent."""
    asks = [{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "bench", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"}, {"jsonrpc": "2.0", "id": 2, "method": "tools/list"}]
    done = subprocess.run([nurt, "mcp"], input="".join(json.dumps(a) + "\n" for a in asks), capture_output=True, text=True, timeout=60, check=True)
    answers = (json.loads(line) for line in done.stdout.splitlines())
    tools = next(a["result"]["tools"] for a in answers if a.get("id") == 2)
    return next(t["description"] for t in tools if t["name"] == "nurt")


def body(name):
    """Returns the text of a file of the prompt without its comments."""
    return re.sub(r"<!--.*?-->\n?", "", (HERE / name).read_text(encoding="utf-8")).strip()


def prompt(run, job, tool, nurt="nurt", limit=""):
    """Returns the text for the agent: how to work with the tool, and lessons for the tool that it does not know."""
    known = tool == "bash"
    if not known and not limit:
        raise SystemExit("a run with Danaco Nurt needs the largest number of calls")
    text = body("prompt.md").replace("{INTRODUCTION}", "" if known else body("nurt-guide.md").replace("{DESCRIPTION}", described(nurt)))
    text = text.replace("{WORK}", body("work-bash.md" if known else "work-nurt.md"))
    names = {"{LIMIT}": limit, "{TOOL}": "bash" if known else "Danaco Nurt", "{JOB}": job, "{RUN}": run,
             "{CONTENT}": "a script of bash" if known else "a program of Danaco Nurt"}
    for name, value in names.items():
        text = text.replace(name, value)
    return text.strip()


def ask(run, message):
    """Sends a request to the host of the run and returns its answer."""
    with socket.socket(socket.AF_UNIX) as link:
        link.connect(str(RUNS / run / "socket"))
        with link.makefile("rwb") as stream:
            stream.write((json.dumps(message) + "\n").encode())
            stream.flush()
            return json.loads(stream.readline())


def main(arguments):
    """Runs one command of the benchmark."""
    verb, run, rest = arguments[0], arguments[1], arguments[2:]
    if verb == "host":
        Host(run, *rest).serve()
    elif verb == "start":
        RUNS.mkdir(parents=True, exist_ok=True)
        for name, wrapped in WRAPPERS.items():
            script = Path.cwd() / name
            script.write_text(f'#!/bin/sh\nexec python3 "{Path(__file__).resolve()}" {wrapped} "$1"\n', encoding="utf-8")
            script.chmod(0o755)
        with open(RUNS / f"{run}.log", "w", encoding="utf-8") as log:
            subprocess.Popen([sys.executable, __file__, "host", run, *rest[:2], *(rest[2:] or ["nurt"])],  # pylint: disable=consider-using-with
                             stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True, cwd="/")
    elif verb == "step":
        print(ask(run, {"command": sys.stdin.read().rstrip("\n")}))
    elif verb == "stage":
        print(ask(run, {}))
    elif verb == "prompt":
        print(prompt(run, *rest))
    elif verb == "judge":
        for name in arguments[1:]:
            for result in judge(name):
                print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    main(sys.argv[1:])

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
