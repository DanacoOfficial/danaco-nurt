#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           /tests/acceptance/linux/undo_run.py (path in the repository)
# Responsibility:   Checks that undo and redo restore the changes of programs started with run, also outside their directory, and that irreversible runs are announced.
# Dependencies:     python3, flock, the nurt executable under test
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Usage: python3 -I undo_run.py NURT [--results DIR] [--volume NAME=DIR ...] [--directory NAME]
#
# The change scenarios prepare files with Python, change them with one `run`
# program, and check three transitions against snapshots of the directories
# involved: undo of the run gives the state before, redo gives the state after,
# and undo of the redo gives the state before again. The scenarios cover a
# program that names a path outside its working directory, a shell that writes
# there, a run ended by `timeout`, and a program that waits for a lock longer
# than `idle_timeout`.
#
# The announcement scenarios send a program without an approval and check that
# nothing runs and that the answer says that the change cannot be undone:
# `git push`, `curl -X POST`, `ssh`, `scp`, `rsync` to a remote host,
# `sendmail`, a removal of a system directory, and `erase`.
#
# Default volumes: /tmp and /dev/shm (memory volumes without a trash of their
# own) and /var/tmp (a disk volume). Each run uses its own session
# (NURT_SESSION) and removes its directories at the end.
#
# Results: one line per scenario with the identifier, PASS or FAIL and the
# detail, separated by tabs, printed and written to the file undo_run.tsv in DIR
# when --results is given. The exit code is 1 when any scenario failed.

import argparse
import hashlib
import json
import os
import shutil
import stat
import subprocess
import sys
import time

DEFAULT_VOLUMES = {"tmp": "/tmp", "shm": "/dev/shm", "disk": "/var/tmp"}

# Directory with stubs of the programs that the announcement scenarios name and
# that a machine may lack (`sendmail`); a stub ends at once, and no scenario
# approves its run.
STUB_BIN = ""
STUB_PROGRAMS = ("sendmail", "ssh", "scp", "rsync", "curl", "git")


def nurt(binary, session, program, approve=True, timeout=180):
    """Run one Nurt program and return its report as a dictionary."""
    env = dict(os.environ, NURT_SESSION=session)
    env.pop("NURT_APPROVE", None)
    if STUB_BIN:
        env["PATH"] = STUB_BIN + os.pathsep + env.get("PATH", "")
    command = [binary, "--json"]
    if approve:
        command.append("--approve")
    command.append(program)
    proc = subprocess.run(command, capture_output=True, text=True, env=env, timeout=timeout, check=False)
    try:
        report = json.loads(proc.stdout).get("report", {})
    except json.JSONDecodeError:
        report = {"status": "error", "error": {"code": "E_OUTPUT", "message": proc.stdout + proc.stderr}}
    return report


def latest_op(binary, session):
    """Return the number of the newest entry of the session, or None."""
    env = dict(os.environ, NURT_SESSION=session)
    proc = subprocess.run([binary, "--json", "history", "limit: 1"], capture_output=True, text=True, env=env, check=False)
    try:
        rows = json.loads(proc.stdout)["report"]["records"]["rows"]
        return rows[0]["fields"]["id"]["v"]
    except (json.JSONDecodeError, KeyError, IndexError, TypeError):
        return None


def failure(report):
    """Return a short description of a failed report, or None when it succeeded."""
    if report.get("status") == "ok":
        return None
    error = report.get("error") or {}
    return "%s %s" % (error.get("code", report.get("status")), error.get("message", "")[:300])


def snapshot(roots):
    """Return the state of the directories: path to (type, mode, content hash or link target)."""
    state = {}
    for root in roots:
        if not os.path.lexists(root):
            continue
        for current, dirs, files in os.walk(root, followlinks=False):
            for name in dirs + files:
                path = os.path.join(current, name)
                info = os.lstat(path)
                mode = stat.S_IMODE(info.st_mode)
                if stat.S_ISLNK(info.st_mode):
                    state[path] = ("link", mode, os.readlink(path))
                elif stat.S_ISDIR(info.st_mode):
                    state[path] = ("dir", mode, "")
                else:
                    with open(path, "rb") as handle:
                        digest = hashlib.sha256(handle.read()).hexdigest()
                    state[path] = ("file", mode, digest)
    return state


def difference(expected, actual):
    """Describe the first differences between two snapshots."""
    lines = []
    for path in sorted(set(expected) | set(actual)):
        if expected.get(path) != actual.get(path):
            lines.append("%s: expected %s, found %s" % (path, expected.get(path), actual.get(path)))
    return "; ".join(lines[:4])


def write_file(path, text, mode=0o644):
    """Create a fixture file with the given text and permission bits."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)
    os.chmod(path, mode)


def rescue_directories(roots):
    """Return the rescue directories that a run left below the directories."""
    found = []
    for root in roots:
        for current, dirs, _ in os.walk(root, followlinks=False):
            found.extend(os.path.join(current, name) for name in dirs if name == ".nurt-rescue")
    return found


def change_scenarios(d):
    """Return the scenarios of changes: (name, fixture function, program, directories to compare)."""
    work, other = d + "/work", d + "/other"
    old, out = other + "/old.log", other + "/out.txt"

    def outside():
        write_file(work + "/in.txt", "inside\n")
        write_file(old, "old content\n", 0o600)
        os.makedirs(other, exist_ok=True)

    def new_file():
        write_file(work + "/in.txt", "inside\n")
        os.makedirs(other, exist_ok=True)

    def inside():
        write_file(work + "/in.txt", "inside\n")

    roots = [work, other]
    return [
        ("rm-outside-cwd", outside, 'run ["rm", "%s"] cwd: "%s"' % (old, work), roots),
        ("truncate-outside-cwd", outside, 'run ["truncate", "-s", "0", "%s"] cwd: "%s"' % (old, work), roots),
        ("sh-writes-outside-cwd", new_file, 'run ["sh", "-c", "echo made > %s"] cwd: "%s"' % (out, work), roots),
        ("sh-removes-and-writes", outside, 'run ["sh", "-c", "rm %s; echo x > %s"] cwd: "%s"' % (old, out, work), roots),
        ("rm-inside-cwd", inside, 'run ["rm", "%s/in.txt"] cwd: "%s"' % (work, work), roots),
        (
            "ended-by-timeout",
            inside,
            'run ["sh", "-c", "echo late > %s/late.txt; sleep 30"] cwd: "%s" timeout: 2s' % (work, work),
            roots,
        ),
    ]


def run_change(binary, session, roots, fixture, program, expect_error):
    """Run one change scenario and return None on success or the description of the failure."""
    for root in roots:
        shutil.rmtree(root, ignore_errors=True)
    fixture()
    before = snapshot(roots)
    change = nurt(binary, session, program)
    problem = failure(change)
    if problem and not expect_error:
        return "change: " + problem
    after = snapshot(roots)
    if after == before:
        return "change: nothing changed"
    if change.get("irreversible"):
        return "change reported irreversible: %s" % json.dumps(change.get("irreversible"))[:300]
    leftovers = rescue_directories(roots)
    if leftovers:
        return "rescue directories left in the tree: %s" % leftovers[:3]
    # The report of a run ended by a limit is an error and names no entry.
    op = change.get("op") or latest_op(binary, session)
    if op is None:
        return "change: no operation id"
    undo = nurt(binary, session, "undo %s" % op)
    problem = failure(undo)
    if problem:
        return "undo: " + problem
    state = snapshot(roots)
    if state != before:
        return "undo: " + difference(before, state)
    redo = nurt(binary, session, "redo %s" % undo.get("op"))
    problem = failure(redo)
    if problem:
        return "redo: " + problem
    state = snapshot(roots)
    if state != after:
        return "redo: " + difference(after, state)
    again = nurt(binary, session, "undo %s" % redo.get("op"))
    problem = failure(again)
    if problem:
        return "undo after redo: " + problem
    state = snapshot(roots)
    if state != before:
        return "undo after redo: " + difference(before, state)
    return None


def joined_timeout(binary, session, d):
    """A run of `steps` that a limit ends is rolled back with the whole entry: nothing stays."""
    work = d + "/work"
    shutil.rmtree(d, ignore_errors=True)
    write_file(work + "/in.txt", "inside\n")
    before = snapshot([work])
    program = 'steps {\nrun ["sh", "-c", "echo late > %s/late.txt; sleep 30"] cwd: "%s" timeout: 2s wait: forever\n}' % (work, work)
    change = nurt(binary, session, program)
    if not failure(change):
        return "the run ended by its limit reported success"
    state = snapshot([work])
    if state != before:
        return "the files of the ended run stayed: " + difference(before, state)
    return None


def lock_wait(binary, session, d):
    """A program that waits for a lock longer than idle_timeout is not stopped, and its change is undone."""
    work = d + "/work"
    lock = d + "/lock"
    shutil.rmtree(d, ignore_errors=True)
    write_file(work + "/in.txt", "inside\n")
    write_file(lock, "")
    before = snapshot([work])
    with subprocess.Popen(["flock", lock, "sleep", "6"]):
        time.sleep(1)
        program = 'run ["sh", "-c", "flock %s sh -c \\"echo done > %s/done.txt\\""] cwd: "%s" idle_timeout: 2s wait: forever' % (
            lock,
            work,
            work,
        )
        change = nurt(binary, session, program)
    problem = failure(change)
    if problem:
        return "run: " + problem
    if not os.path.exists(work + "/done.txt"):
        return "run: the program did not finish its work"
    undo = nurt(binary, session, "undo %s" % (change.get("op") or latest_op(binary, session)))
    problem = failure(undo)
    if problem:
        return "undo: " + problem
    state = snapshot([work])
    if state != before:
        return "undo: " + difference(before, state)
    return None


def announced(binary, session, program, needle):
    """A program sent without an approval does not run and says that it cannot be undone."""
    report = nurt(binary, session, program, approve=False)
    error = report.get("error") or {}
    if error.get("code") != "E_APPROVAL_REQUIRED":
        return "expected E_APPROVAL_REQUIRED, got %s" % json.dumps(error)[:300]
    text = json.dumps(report)
    if "cannot be undone" not in text and "cannot bring" not in text:
        return "the answer does not say that the change cannot be undone: %s" % text[:300]
    if needle not in text:
        return "the answer does not name %s" % needle
    return None


def erase_announced(binary, session, d):
    """`erase` without a confirmation removes nothing and says that undo cannot bring the files back."""
    shutil.rmtree(d, ignore_errors=True)
    write_file(d + "/a.txt", "a\n")
    report = nurt(binary, session, 'erase "%s/a.txt"' % d, approve=False)
    error = report.get("error") or {}
    if error.get("code") != "E_CONFIRM":
        return "expected E_CONFIRM, got %s" % json.dumps(error)[:300]
    if "cannot bring them back" not in error.get("message", ""):
        return "the answer does not say that undo cannot bring the files back: %s" % error.get("message", "")[:300]
    if not os.path.exists(d + "/a.txt"):
        return "the file was removed without a confirmation"
    return None


def main():
    """Run every scenario and print one result line per scenario."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--results")
    parser.add_argument("--volume", action="append", default=[], help="NAME=DIR")
    parser.add_argument("--directory", default="nurt-undo-run-%d" % os.getpid(), help="name of the test directory on each volume")
    args = parser.parse_args()
    volumes = dict(DEFAULT_VOLUMES)
    for item in args.volume:
        name, _, path = item.partition("=")
        volumes[name] = path
    stamp = "%d-%d" % (int(time.time()), os.getpid())
    session = "undo-run-acceptance-" + stamp
    dirs = {name: os.path.join(path, args.directory) for name, path in volumes.items()}
    results = []
    for name, d in dirs.items():
        for scenario, fixture, program, roots in change_scenarios(d):
            problem = run_change(args.binary, session, roots, fixture, program, scenario == "ended-by-timeout")
            results.append(("%s/%s" % (name, scenario), problem))
        results.append(("%s/lock-wait-longer-than-idle-timeout" % name, lock_wait(args.binary, session, d)))
        results.append(("%s/steps-run-ended-by-timeout" % name, joined_timeout(args.binary, session, d)))
    disk = dirs["disk"]
    global STUB_BIN
    STUB_BIN = os.path.join(disk, "stub-bin")
    os.makedirs(STUB_BIN, exist_ok=True)
    for program in STUB_PROGRAMS:
        stub = os.path.join(STUB_BIN, program)
        if not shutil.which(program):
            write_file(stub, "#!/bin/sh\nexit 0\n", 0o755)
    announcements = [
        ("git-push", 'run ["git", "push", "origin", "main"] cwd: "%s"' % disk, "git push"),
        ("curl-post", 'run ["curl", "-X", "POST", "https://example.com/x"] cwd: "%s"' % disk, "curl"),
        ("ssh", 'run ["ssh", "host.example.com", "true"] cwd: "%s"' % disk, "ssh"),
        ("scp", 'run ["scp", "a.txt", "host.example.com:/tmp/a.txt"] cwd: "%s"' % disk, "scp"),
        ("rsync-remote", 'run ["rsync", "-a", "a/", "host.example.com:/tmp/a/"] cwd: "%s"' % disk, "rsync"),
        ("sendmail", 'run ["sendmail", "user@example.com"] cwd: "%s"' % disk, "sendmail"),
        # A system path that does not exist: the removal changes nothing even when it is approved by mistake.
        (
            "rm-system-directory",
            'run ["rm", "-rf", "/usr/nurt-undo-run-missing"] cwd: "%s"' % disk,
            "/usr/nurt-undo-run-missing",
        ),
    ]
    os.makedirs(disk, exist_ok=True)
    for scenario, program, needle in announcements:
        results.append(("announce/%s" % scenario, announced(args.binary, session, program, needle)))
    results.append(("announce/erase", erase_announced(args.binary, session, disk + "/erase")))
    for d in dirs.values():
        shutil.rmtree(d, ignore_errors=True)
    lines = ["%s\t%s\t%s" % (ident, "FAIL" if problem else "PASS", problem or "") for ident, problem in results]
    print("\n".join(lines))
    failed = sum(1 for _, problem in results if problem)
    print("total %d, passed %d, failed %d" % (len(results), len(results) - failed, failed))
    if args.results:
        os.makedirs(args.results, exist_ok=True)
        with open(os.path.join(args.results, "undo_run.tsv"), "w", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
