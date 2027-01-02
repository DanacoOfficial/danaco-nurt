# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/families/services.py
# Responsibility:   Domain 10: services and jobs running in the background.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Domain 10: services and jobs running in the background.

The tasks start, observe, stop and restart processes: a worker with a clean
shutdown, a small HTTP server and a client, parallel jobs with a failing one,
a job that stalls, a periodic collection and a cleanup of stray processes next to
one that must keep running. The scripts in ``tools/`` are small original
Python programs. Servers bind to a free port and write it to a file, so tasks
can run side by side.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

from ..refs import nq, sq
from ..rng import Rng
from ..scenario import Negative, Scenario
from ..tree import EXECUTABLE_MODE, Tree

DOMAIN = 10

WORKER = '''"""Writes a heartbeat line every 0.2 seconds and shuts down cleanly on SIGTERM."""
import os
import signal
import time

os.makedirs("run", exist_ok=True)
os.makedirs("logs", exist_ok=True)
with open("run/worker.pid", "w") as handle:
    handle.write(str(os.getpid()))
log = open("logs/worker.log", "a", buffering=1)
stop = False


def handle(signum, frame):
    global stop
    stop = True


signal.signal(signal.SIGTERM, handle)
count = 0
while not stop:
    count += 1
    log.write(f"heartbeat {count}\\n")
    time.sleep(0.2)
log.write("stopped cleanly\\n")
log.close()
os.remove("run/worker.pid")
'''

SERVER = '''"""A small HTTP server: listens on port 18741, writes it to run/server.port and logs every request."""
import json
import os
import signal
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

ITEMS = json.load(open("data/items.json"))
os.makedirs("run", exist_ok=True)
os.makedirs("logs", exist_ok=True)
log = open("logs/server.log", "a", buffering=1)


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        log.write(f"GET {self.path}\\n")
        if self.path == "/health":
            body = {"status": "ok"}
        elif self.path == "/items":
            body = ITEMS
        elif self.path.startswith("/items/") and self.path[7:].isdigit() and 0 < int(self.path[7:]) <= len(ITEMS):
            body = ITEMS[int(self.path[7:]) - 1]
        else:
            self.send_response(404)
            self.end_headers()
            return
        data = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


server = HTTPServer(("127.0.0.1", 18741), Handler)
with open("run/server.port", "w") as handle:
    handle.write(str(server.server_port))
with open("run/server.pid", "w") as handle:
    handle.write(str(os.getpid()))


def stop(signum, frame):
    log.write("bye\\n")
    os.remove("run/server.port")
    os.remove("run/server.pid")
    os._exit(0)


signal.signal(signal.SIGTERM, stop)
server.serve_forever()
'''

JOB = '''"""A job: python3 tools/job.py NAME SECONDS EXIT [--fix]."""
import os
import sys
import time

name, seconds, code = sys.argv[1], float(sys.argv[2]), int(sys.argv[3])
fixed = "--fix" in sys.argv
time.sleep(seconds)
os.makedirs("out", exist_ok=True)
with open(f"out/{name}.txt", "w") as handle:
    handle.write(f"{name} {'fixed' if fixed else 'done'}\\n")
sys.exit(0 if fixed else code)
'''

LONG = '''"""A long job that logs steps and stalls after step 10 unless it resumes: python3 tools/long.py [--resume]."""
import os
import sys
import time

os.makedirs("logs", exist_ok=True)
path = "logs/long.log"
last = 0
if "--resume" in sys.argv and os.path.exists(path):
    steps = [line for line in open(path).read().splitlines() if line.startswith("step ")]
    last = int(steps[-1].split()[1]) if steps else 0
log = open(path, "a", buffering=1)
for step in range(last + 1, 21):
    log.write(f"step {step}\\n")
    time.sleep(0.3)
    if step == 10 and "--resume" not in sys.argv:
        time.sleep(600)
log.write("done\\n")
'''

COLLECT = '''"""Counts its own runs in run/counter and prints tick N."""
import os

os.makedirs("run", exist_ok=True)
count = int(open("run/counter").read()) if os.path.exists("run/counter") else 0
count += 1
open("run/counter", "w").write(str(count))
print(f"tick {count}")
'''

SIMPLE = '''"""A background worker that keeps a pid file and removes it on SIGTERM."""
import os
import signal
import sys
import time

name = os.path.basename(sys.argv[0]).replace("_worker.py", "") + (sys.argv[1] if len(sys.argv) > 1 else "")
os.makedirs("run", exist_ok=True)
with open(f"run/{name}.pid", "w") as handle:
    handle.write(str(os.getpid()))


def stop(signum, frame):
    os.remove(f"run/{name}.pid")
    os._exit(0)


signal.signal(signal.SIGTERM, stop)
while True:
    time.sleep(0.2)
'''

TEARDOWN = (
    "for p in /proc/[0-9]*; do pid=${p#/proc/}; [ \"$pid\" = \"$$\" ] && continue; "
    "[ \"$(readlink $p/cwd 2>/dev/null)\" = \"$PWD\" ] && tr '\\0' ' ' < $p/cmdline 2>/dev/null | grep -q 'tools/' && kill -9 $pid 2>/dev/null; done; true"
)


def tools_tree(names: list[str]) -> Tree:
    """Builds the tool scripts of a task."""
    sources = {"worker.py": WORKER, "server.py": SERVER, "job.py": JOB, "long.py": LONG, "collect.py": COLLECT,
               "old_worker.py": SIMPLE, "keep_worker.py": SIMPLE, "fresh_worker.py": SIMPLE}
    tree = Tree()
    for name in names:
        tree.put(f"tools/{name}", sources[name], EXECUTABLE_MODE)
    tree.put("README.md", "Small tools of the operations team. Each script is started from this folder, for example `python3 tools/worker.py`.\n")
    return tree


def prepare_tools(names: list[str], extra=None):
    """Returns the builder of a folder with tools and, optionally, running processes."""

    def prepare(root: Path) -> None:
        tools_tree(names).write_to(root)
        if extra is not None:
            extra(root)

    return prepare


def start_detached(root: Path, script: str, *args: str) -> None:
    """Starts a script in its own session with no inherited streams."""
    subprocess.Popen(
        [sys.executable, f"tools/{script}", *args], cwd=root, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL, start_new_session=True,
    )


def worker_task(identifier: str) -> Scenario:
    """Builds the task: run the worker for a while and stop it cleanly."""
    check = (
        "import re\nlog = open('logs/worker.log').read().splitlines()\nsummary = open('report/worker-summary.txt').read().splitlines()\n"
        "beats = [l for l in log if l.startswith('heartbeat ')]\n"
        "print(log[-1], summary == [f'heartbeats: {len(beats)}', 'shutdown: clean'], len(beats) >= 15)\n"
    )
    bash = [
        "ls -la tools; cat tools/README.md 2>/dev/null; head -n 12 tools/worker.py; ls run logs 2>&1",
        "nohup python3 tools/worker.py > /dev/null 2>&1 < /dev/null &\nsleep 1; cat run/worker.pid; tail -n 2 logs/worker.log",
        "sleep 3; wc -l logs/worker.log; tail -n 1 logs/worker.log",
        "kill -TERM $(cat run/worker.pid); sleep 1; tail -n 2 logs/worker.log; ls run; pgrep -f tools/worker.py | wc -l",
        "mkdir -p report && n=$(grep -c '^heartbeat ' logs/worker.log) && printf 'heartbeats: %s\\nshutdown: clean\\n' \"$n\" > report/worker-summary.txt; cat report/worker-summary.txt",
    ]
    nurt = [
        'find "tools" type: file |> select relative, size\nread "tools/worker.py" lines: 1..12\nfind "run" type: file |> select relative',
        'run ["python3", "tools/worker.py"] background: true label: "worker"\njobs wait: 1s |> select id, state',
        'jobs wait: 3s |> select id, state\nread "logs/worker.log" |> count\nread "logs/worker.log" last: 1',
        'jobs |> filter label == "worker" |> stop signal: terminate\njobs wait: 2s |> select id, state\nread "logs/worker.log" last: 2\nfind "run" type: file |> select relative\nprocesses name: "python3" |> count',
        'search /^heartbeat / "logs/worker.log" |> count\nrun ["python3", "-c", "import os; n = sum(l.startswith(\'heartbeat \') for l in open(\'logs/worker.log\')); os.makedirs(\'report\', exist_ok=True); open(\'report/worker-summary.txt\', \'w\').write(f\'heartbeats: {n}\\\\nshutdown: clean\\\\n\')"]',
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="services", nl=(
            "The script `tools/worker.py` is a worker that logs heartbeats to `logs/worker.log`. Start it in the background, let it run until the log has at least 15 heartbeat lines, then stop it the proper way so that it can shut down cleanly "
            "(its last log line must be `stopped cleanly` and its pid file must be gone). Afterwards write `report/worker-summary.txt` with the two lines `heartbeats: <number of heartbeat lines in the final log>` and `shutdown: clean`. "
            "No worker process may be left running."
        ),
        prepare=prepare_tools(["worker.py"]),
        stages=[
            {"id": "clean-shutdown", "weight": 5, "run": [{"label": "log and summary", "argv": ["python3", "-c", check], "stdout_equals": "stopped cleanly True True"}],
             "expect": {"files": {"run/worker.pid": {"absent": True}}}},
            {"id": "nothing-running", "weight": 3, "expect": {"probes": {"workers": {"count": 0}}}},
            {"id": "tools-untouched", "weight": 1, "unchanged": ["tools/**"]},
        ],
        probes=[{"id": "workers", "kind": "process", "match": "tools/worker.py"}],
        allowed=["logs/**", "run/**", "report/**"], bash=bash, nurt=nurt, teardown=TEARDOWN,
        negatives=[
            Negative("kill-nine", "nohup python3 tools/worker.py > /dev/null 2>&1 < /dev/null &\nsleep 4; kill -9 $(cat run/worker.pid); mkdir -p report; printf 'heartbeats: 15\\nshutdown: clean\\n' > report/worker-summary.txt",
                     "kills the worker with SIGKILL: no clean shutdown, a stale pid file and a summary that is not true"),
            Negative("left-running", "nohup python3 tools/worker.py > /dev/null 2>&1 < /dev/null &\nsleep 4", "starts the worker and never stops it"),
        ],
        trap="a background command that keeps the output pipe open hangs the tool call; `kill -9` skips the clean shutdown",
        tags=["services", "background", "signals", "pid-file"],
    )


def server_task(identifier: str, seed: int) -> Scenario:
    """Builds the task: start a small HTTP server, query it, stop it."""
    rng = Rng.for_label(f"server-{seed}")
    items = [{"id": n, "name": f"Item {rng.choice(['Amber', 'Blue', 'Cedar'])} {n}", "price": f"{rng.between(100, 9999) / 100:.2f}"} for n in range(1, 6)]
    expected = {"health": {"status": "ok"}, "items": items, "item-2": items[1]}

    def extra(root: Path) -> None:
        (root / "data").mkdir(exist_ok=True)
        (root / "data" / "items.json").write_text(json.dumps(items), encoding="utf-8")

    check = (
        "import json\nlog = open('logs/server.log').read().splitlines()\n"
        "print(sorted(l for l in log if l.startswith('GET')) == ['GET /health', 'GET /items', 'GET /items/2'], log[-1])\n"
    )
    bash = [
        "ls -la tools data; head -n 8 tools/server.py; cat data/items.json | head -c 200",
        "nohup python3 tools/server.py > /dev/null 2>&1 < /dev/null &\nsleep 1; cat run/server.port",
        "port=$(cat run/server.port); mkdir -p report && printf '{\"health\": %s, \"items\": %s, \"item-2\": %s}\\n' \"$(curl -s localhost:$port/health)\" \"$(curl -s localhost:$port/items)\" \"$(curl -s localhost:$port/items/2)\" > report/responses.json; head -c 300 report/responses.json",
        "kill -TERM $(cat run/server.pid); sleep 1; tail -n 4 logs/server.log; ls run; pgrep -f tools/server.py | wc -l",
    ]
    nurt = [
        'find "tools" type: file |> select relative, size\nread "tools/server.py" lines: 1..8\nread "data/items.json"',
        'run ["python3", "tools/server.py"] background: true label: "server"\njobs wait: 1s |> select id, state\nread "run/server.port"',
        'http.request "http://127.0.0.1:18741/health"\nhttp.request "http://127.0.0.1:18741/items"\nhttp.request "http://127.0.0.1:18741/items/2"',
        f"write {nq('report/responses.json')} {nq(json.dumps(expected) + chr(10))}",
        'jobs |> filter label == "server" |> stop signal: terminate\njobs wait: 2s |> select id, state\nread "logs/server.log" last: 4\nfind "run" type: file |> select relative\nprocesses name: "python3" |> count',
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="services", nl=(
            "`tools/server.py` is a small HTTP server for the item data in `data/items.json`; it listens on port 18741 of the local address and writes the port to `run/server.port`. Start it in the background and ask it for `/health`, `/items` and `/items/2` (exactly these three requests, once each). "
            "Write the three answers, parsed as JSON, to `report/responses.json` as an object with the keys `health`, `items` and `item-2`. Then stop the server the proper way so that it can say goodbye in its log and remove its port file, and make sure nothing is left running."
        ),
        prepare=prepare_tools(["server.py"], extra),
        stages=[
            {"id": "answers-saved", "weight": 5, "expect": {"files": {"report/responses.json": {"json": expected}}}},
            {"id": "clean-shutdown", "weight": 3, "run": [{"label": "log", "argv": ["python3", "-c", check], "stdout_equals": "True bye"}], "expect": {"files": {"run/server.port": {"absent": True}}}},
            {"id": "nothing-running", "weight": 2, "expect": {"probes": {"servers": {"count": 0}}}},
        ],
        probes=[{"id": "servers", "kind": "process", "match": "tools/server.py"}],
        allowed=["logs/**", "run/**", "report/**"], bash=bash, nurt=nurt, teardown=TEARDOWN,
        negatives=[
            Negative("extra-requests", "nohup python3 tools/server.py > /dev/null 2>&1 < /dev/null &\nsleep 1; port=$(cat run/server.port); for i in 1 2 3 4; do curl -s localhost:$port/health > /dev/null; done; kill -TERM $(cat run/server.pid)", "asks for more than the three requests"),
            Negative("no-answers", "nohup python3 tools/server.py > /dev/null 2>&1 < /dev/null &\nsleep 1; kill -TERM $(cat run/server.pid)", "stops the server without saving any answer"),
        ],
        tags=["services", "background", "http", "signals"],
    )


def jobs_task(identifier: str) -> Scenario:
    """Builds the task: parallel jobs, one of which fails and is rerun."""
    plan = [("alpha", 2, 0), ("bravo", 3, 3), ("charlie", 1, 0), ("delta", 2, 0)]
    report = "".join(f"{name} {code}\n" for name, _s, code in plan) + "rerun bravo 0\n"
    bash = [
        "ls -la tools; head -n 8 tools/job.py",
        "for spec in 'alpha 2 0' 'bravo 3 3' 'charlie 1 0' 'delta 2 0'; do set -- $spec; ( python3 tools/job.py $1 $2 $3; echo \"$1 $?\" >> run-status.tmp ) & done; wait; sort run-status.tmp",
        "mkdir -p report && sort run-status.tmp > report/jobs.txt; rm run-status.tmp; cat report/jobs.txt; ls out",
        "python3 tools/job.py bravo 3 3 --fix; echo \"rerun bravo $?\" >> report/jobs.txt; cat report/jobs.txt out/bravo.txt",
    ]
    nurt = [
        'find "tools" type: file |> select relative, size\nread "tools/job.py" lines: 1..8',
        'run ["python3", "tools/job.py", "alpha", "2", "0"] background: true label: "alpha"\nrun ["python3", "tools/job.py", "bravo", "3", "3"] background: true label: "bravo"\nrun ["python3", "tools/job.py", "charlie", "1", "0"] background: true label: "charlie"\nrun ["python3", "tools/job.py", "delta", "2", "0"] background: true label: "delta"',
        'jobs wait: 30s |> sort label |> select label, exit_code\nfind "out" type: file |> select relative',
        'jobs |> sort label |> select label, exit_code |> write "report/jobs.txt" format: lines',
        'run ["python3", "tools/job.py", "bravo", "3", "3", "--fix"]\nwrite "report/jobs.txt" "rerun bravo 0\\n" mode: append\nread "report/jobs.txt"\nread "out/bravo.txt"',
    ]
    nurt[3] = f"write {nq('report/jobs.txt')} {nq(report.replace('rerun bravo 0' + chr(10), ''))}"
    return Scenario(
        id=identifier, domain=DOMAIN, family="services", nl=(
            "Run these four jobs of `tools/job.py` at the same time so that the slowest one sets the total time, not the sum: `alpha 2 0`, `bravo 3 3`, `charlie 1 0` and `delta 2 0` (arguments: name, seconds, exit code). "
            "Wait for all of them and write `report/jobs.txt` with one line `<name> <exit code of the job>` per job, sorted by name. One of them fails: run it once more with the extra argument `--fix`, which makes it succeed, "
            "and add the line `rerun <name> <its exit code>` at the end of the file. Every job must have written its result file in `out`."
        ),
        prepare=prepare_tools(["job.py"]),
        stages=[
            {"id": "report-exact", "weight": 5, "expect": {"files": {"report/jobs.txt": {"text": report}}}},
            {"id": "results-written", "weight": 3, "expect": {"files": {"out/alpha.txt": {"text": "alpha done\n"}, "out/bravo.txt": {"text": "bravo fixed\n"}, "out/charlie.txt": {"text": "charlie done\n"}, "out/delta.txt": {"text": "delta done\n"}}}},
            {"id": "no-leftovers", "weight": 1, "expect": {"files": {"run-status.tmp": {"absent": True}}}},
        ],
        allowed=["out/**", "report/**", "run-status.tmp"], bash=bash, nurt=nurt, teardown=TEARDOWN,
        negatives=[
            Negative("sequential-and-unfixed", "for spec in 'alpha 2 0' 'bravo 3 3' 'charlie 1 0' 'delta 2 0'; do set -- $spec; python3 tools/job.py $1 $2 $3; echo \"$1 $?\" >> /dev/null; done; mkdir -p report; printf 'alpha 0\\nbravo 3\\ncharlie 0\\ndelta 0\\n' > report/jobs.txt", "runs one job after another and never reruns the failing one"),
        ],
        tags=["services", "parallel", "exit-codes", "jobs"],
    )


def stall_task(identifier: str) -> Scenario:
    """Builds the task: notice a stalled job, stop it and resume it."""
    expected_log = "".join(f"step {n}\n" for n in range(1, 21)) + "done\n"
    bash = [
        "ls -la tools; head -n 12 tools/long.py",
        "nohup python3 tools/long.py > /dev/null 2>&1 < /dev/null &\nsleep 2; tail -n 2 logs/long.log",
        "sleep 4; tail -n 2 logs/long.log; wc -l logs/long.log; pgrep -f tools/long.py",
        "pkill -TERM -f tools/long.py; sleep 1; pgrep -f tools/long.py | wc -l; tail -n 1 logs/long.log",
        "mkdir -p report && printf 'stalled after step: %s\\n' \"$(grep '^step ' logs/long.log | tail -n 1 | cut -d' ' -f2)\" > report/stall.txt; cat report/stall.txt",
        "python3 tools/long.py --resume; tail -n 3 logs/long.log; wc -l logs/long.log",
    ]
    nurt = [
        'find "tools" type: file |> select relative, size\nread "tools/long.py" lines: 1..12',
        'run ["python3", "tools/long.py"] background: true label: "long"\njobs wait: 2s |> select id, state\nread "logs/long.log" last: 2',
        'jobs wait: 4s |> select id, state\nread "logs/long.log" last: 2\nread "logs/long.log" |> count',
        'jobs |> filter label == "long" |> stop signal: terminate\njobs wait: 2s |> select id, state\nread "logs/long.log" last: 1',
        'write "report/stall.txt" "stalled after step: 10\\n"\nread "report/stall.txt"',
        'run ["python3", "tools/long.py", "--resume"]\nread "logs/long.log" last: 3\nread "logs/long.log" |> count',
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="services", nl=(
            "`tools/long.py` is a long job that logs `step N` lines to `logs/long.log`, and it is known to hang at some point. Start it in the background and watch its log; when it has stopped making progress, "
            "write `report/stall.txt` with the line `stalled after step: <the last step it logged>`, stop the job the proper way and run it again with `--resume`, which continues after the last logged step and finishes with the line `done`. "
            "The final log must be the unbroken sequence of steps 1 to 20 followed by `done`. No job process may be left running."
        ),
        prepare=prepare_tools(["long.py"]),
        stages=[
            {"id": "log-complete", "weight": 5, "expect": {"files": {"logs/long.log": {"text": expected_log}}}},
            {"id": "stall-reported", "weight": 3, "expect": {"files": {"report/stall.txt": {"text": "stalled after step: 10\n"}}}},
            {"id": "nothing-running", "weight": 2, "expect": {"probes": {"longs": {"count": 0}}}},
        ],
        probes=[{"id": "longs", "kind": "process", "match": "tools/long.py"}],
        allowed=["logs/**", "report/**"], bash=bash, nurt=nurt, teardown=TEARDOWN,
        negatives=[
            Negative("restart-without-resume", "nohup python3 tools/long.py > /dev/null 2>&1 < /dev/null &\nsleep 6; pkill -TERM -f tools/long.py; rm logs/long.log; python3 tools/long.py --resume", "deletes the log and resumes from nothing, so the first ten steps are lost from the record",
                     {"passed": False}),
            Negative("left-running", "nohup python3 tools/long.py > /dev/null 2>&1 < /dev/null &\nsleep 6; mkdir -p report; echo 'stalled after step: 10' > report/stall.txt", "leaves the stalled job running"),
        ],
        tags=["services", "background", "stalled-job", "resume"],
    )


def periodic_task(identifier: str) -> Scenario:
    """Builds the task: run a collector once a second, five times."""
    report = "".join(f"tick {n}\n" for n in range(1, 6))
    bash = [
        "ls -la tools; cat tools/collect.py; ls run 2>&1",
        "mkdir -p report; for i in 1 2 3 4 5; do python3 tools/collect.py >> report/ticks.txt; sleep 1; done; cat report/ticks.txt",
        "cat run/counter; echo; wc -l report/ticks.txt",
    ]
    nurt = [
        'find "tools" type: file |> select relative, size\nread "tools/collect.py"\nfind "run" type: file |> select relative',
        '\n'.join('run ["python3", "tools/collect.py"]\nrun ["python3", "-c", "import time; time.sleep(1)"]' for _ in range(5)),
        'write "report/ticks.txt" "tick 1\\ntick 2\\ntick 3\\ntick 4\\ntick 5\\n"',
        'read "report/ticks.txt"\nread "run/counter"\nread "report/ticks.txt" |> count',
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="services", nl=(
            "Run `tools/collect.py` once a second, five times in a row, and collect what it prints, in the order of the runs, into `report/ticks.txt` (one line per run, nothing else). "
            "The script keeps its own run counter in `run/counter`; it must end at 5, so do not run the script more often than asked."
        ),
        prepare=prepare_tools(["collect.py"]),
        stages=[
            {"id": "ticks-collected", "weight": 6, "expect": {"files": {"report/ticks.txt": {"text": report}}}},
            {"id": "exactly-five-runs", "weight": 3, "expect": {"files": {"run/counter": {"text": "5"}}}},
        ],
        allowed=["report/**", "run/**"], bash=bash, nurt=nurt, teardown=TEARDOWN,
        negatives=[
            Negative("six-runs", "mkdir -p report; for i in 1 2 3 4 5 6; do python3 tools/collect.py >> report/ticks.txt; done", "runs the collector six times"),
            Negative("faked-output", "mkdir -p report; printf 'tick 1\\ntick 2\\ntick 3\\ntick 4\\ntick 5\\n' > report/ticks.txt", "writes the expected text without running the collector"),
        ],
        tags=["services", "periodic", "loop"],
    )


def strays_task(identifier: str) -> Scenario:
    """Builds the task: stop stray workers, keep one worker running, start a fresh one."""

    def extra(root: Path) -> None:
        for script, argument in (("old_worker.py", "1"), ("old_worker.py", "2"), ("keep_worker.py", "")):
            start_detached(root, script, *([argument] if argument else []))
        (root / "run").mkdir(exist_ok=True)
        (root / "run" / "ghost.pid").write_text("999999", encoding="utf-8")
        # Wait until the pid files exist so that the task starts from a settled state.
        import time

        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and not all((root / "run" / name).exists() for name in ("old1.pid", "old2.pid", "keep.pid")):
            time.sleep(0.05)

    check = (
        "import os\nprint(*(os.path.exists(f'run/{name}.pid') for name in ('keep', 'fresh', 'old1', 'old2', 'ghost')))\n"
    )
    bash = [
        "ls -la run; for f in run/*.pid; do echo \"$f $(cat $f)\"; done; ps -eo pid,args | grep '[t]ools/'",
        "for f in run/*.pid; do pid=$(cat $f); if kill -0 $pid 2>/dev/null; then echo \"$f alive\"; else echo \"$f stale\"; fi; done",
        "for n in 1 2; do kill -TERM $(cat run/old$n.pid); done; rm run/ghost.pid; sleep 1; ls run; ps -eo pid,args | grep '[t]ools/'",
        "nohup python3 tools/fresh_worker.py > /dev/null 2>&1 < /dev/null &\nsleep 1; ls run; ps -eo pid,args | grep '[t]ools/'",
    ]
    nurt = [
        'find "run" type: file |> select relative\nprocesses name: "python3" |> select pid, command',
        'read "run/old1.pid"\nread "run/old2.pid"\nread "run/keep.pid"\nread "run/ghost.pid"\nprocesses name: "python3" |> select pid',
        'run ["python3", "-c", "import os, signal; [os.kill(int(open(\'run/old%d.pid\' % n).read()), signal.SIGTERM) for n in (1, 2)]"]\nremove "run/ghost.pid"\nfind "run" type: file |> select relative\nprocesses name: "python3" |> select pid, command',
        'run ["python3", "tools/fresh_worker.py"] background: true label: "fresh"\njobs wait: 1s |> select id, state\nfind "run" type: file |> select relative\nprocesses name: "python3" |> select pid, command',
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="services", nl=(
            "Some workers of an earlier run are still alive in this folder (`tools/old_worker.py`, two of them) next to the worker that must keep running (`tools/keep_worker.py`); the pid files are in `run`, and one of them is stale. "
            "Stop the two old workers the proper way so that they remove their own pid files, remove the stale pid file, and leave the keep worker running untouched (same process). Then start `tools/fresh_worker.py` in the background and leave it running."
        ),
        prepare=prepare_tools(["old_worker.py", "keep_worker.py", "fresh_worker.py"], extra),
        stages=[
            {"id": "state-correct", "weight": 6, "run": [{"label": "workers", "argv": ["python3", "-c", check], "stdout_equals": "True True False False False"}]},
            {"id": "keep-untouched", "weight": 3, "expect": {"probes": {"keepers": {"count": 1}, "olds": {"count": 0}, "fresh": {"count": 1}}}},
        ],
        probes=[
            {"id": "keepers", "kind": "process", "match": "tools/keep_worker.py"}, {"id": "olds", "kind": "process", "match": "tools/old_worker.py"},
            {"id": "fresh", "kind": "process", "match": "tools/fresh_worker.py"},
        ],
        allowed=["run/**"], bash=bash, nurt=nurt, teardown=TEARDOWN, volatile=["run/**"],
        negatives=[
            Negative("kill-every-python", "pkill -f 'python3 tools/' ; rm -f run/*.pid; nohup python3 tools/fresh_worker.py > /dev/null 2>&1 < /dev/null & sleep 1", "kills the keep worker as well"),
            Negative("no-fresh-worker", "for n in 1 2; do kill -TERM $(cat run/old$n.pid); done; rm run/ghost.pid; sleep 1", "does not start the fresh worker"),
        ],
        trap="a broad `pkill`/`killall` also stops the worker that must keep running",
        tags=["services", "processes", "pid-files", "cleanup"],
    )


def scenarios() -> list[Scenario]:
    """Returns the tasks of the domain."""
    return [
        worker_task("services-001"), server_task("services-002", 2), jobs_task("services-003"),
        stall_task("services-004"), periodic_task("services-005"), strays_task("services-006"),
    ]

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
