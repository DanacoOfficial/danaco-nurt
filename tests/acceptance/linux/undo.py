#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           /tests/acceptance/linux/undo.py (path in the repository)
# Responsibility:   Checks that undo and redo restore every change on every volume of the host.
# Dependencies:     python3, the nurt executable under test
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Usage: python3 -I undo.py NURT [--results DIR] [--volume NAME=DIR ...] [--directory NAME] [--only TEXT ...]
#
# Every scenario prepares files with Python, changes them with one Nurt
# program, and then checks three transitions against snapshots of the
# directories involved: undo of the change gives the state before, redo gives
# the state after, and undo of the redo gives the state before again. A
# snapshot holds, per path, the type, the permission bits, and the content
# hash or the link target. Scenarios run on each volume alone and on every
# ordered pair of volumes (moves and copies across volumes).
#
# Further groups: "conflict-*" (another program changes the result of the
# operation; the default undo must refuse with E_LOG_CONFLICT and a program to
# send, and a forced undo must keep the later content), "multi-*" (undo of
# several operations on all volumes by since, session, to and paths),
# "sessions-*" (undo of one session beside another, also in parallel) and
# "kill-*" (the process of an undo or a redo is killed after a delay and the
# next start must leave the state before or after, never a partial one).
# --only TEXT limits a run to the scenarios whose identifier contains TEXT.
#
# Default volumes: /tmp and /dev/shm (memory volumes without a trash of their
# own) and /var/tmp (a disk volume). Each run uses its own session
# (NURT_SESSION) and removes its directories at the end.
#
# Results: one line per scenario with the identifier, PASS, FAIL or SKIP (a
# volume that keeps no permission bits or links skips the scenarios that need
# them) and the
# detail, separated by tabs, printed and written to the file undo.tsv in DIR when
# --results is given. The exit code is 1 when any scenario failed.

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


def nurt(binary, session, program):
    """Run one Nurt program and return its report as a dictionary."""
    env = dict(os.environ, NURT_SESSION=session, NURT_APPROVE="1")
    proc = subprocess.run(
        [binary, "--json", "--approve", program],
        capture_output=True,
        text=True,
        env=env,
        timeout=120,
        check=False,
    )
    try:
        report = json.loads(proc.stdout).get("report", {})
    except json.JSONDecodeError:
        report = {"status": "error", "error": {"code": "E_OUTPUT", "message": proc.stdout + proc.stderr}}
    return report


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
                    try:
                        target = os.readlink(path)
                    except OSError as error:
                        # sshfs refuses to read an absolute link; the entry still counts.
                        target = "unreadable:%d" % error.errno
                    state[path] = ("link", mode, target)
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


def single_scenarios(d):
    """Return the scenarios on one volume: (name, fixture function, program)."""
    f, g = d + "/f.txt", d + "/g.txt"

    def one():
        write_file(f, "alpha beta\nsecond line\n")

    def two():
        write_file(f, "alpha beta\nsecond line\n")
        write_file(g, "old target\n")

    def tree():
        write_file(d + "/tree/a.txt", "a\n")
        write_file(d + "/tree/sub/b.txt", "b\n", 0o600)

    def nothing():
        os.makedirs(d, exist_ok=True)

    return [
        ("write-create", nothing, 'write "%s" "new\\n"' % f),
        ("write-overwrite", one, 'write "%s" "new\\n" mode: overwrite' % f),
        ("write-append", one, 'write "%s" "more\\n" mode: append' % f),
        ("replace", one, 'replace "alpha" "gamma" in: "%s"' % f),
        ("edit-delete-line", one, 'edit "%s" changes: [{delete_lines: 1..1}]' % f),
        ("remove-file", one, 'remove "%s"' % f),
        ("remove-tree", tree, 'remove "%s/tree"' % d),
        ("create-directory", nothing, 'create "%s/newdir" type: directory' % d),
        ("create-link", one, 'create "%s/link" type: link target: "%s"' % (d, f)),
        ("attributes-mode", one, 'attributes "%s" mode: "0600"' % f),
        ("move-rename", one, 'move "%s" "%s"' % (f, g)),
        ("move-overwrite", two, 'move "%s" "%s" on_conflict: overwrite' % (f, g)),
        ("move-tree", tree, 'move "%s/tree" "%s/moved"' % (d, d)),
        ("copy-new", one, 'copy "%s" "%s"' % (f, g)),
        ("copy-overwrite", two, 'copy "%s" "%s" on_conflict: overwrite' % (f, g)),
        ("run-remove-watched", one, 'run ["rm", "%s"] watch: ["%s"]' % (f, d)),
        ("run-truncate-watched", one, 'run ["truncate", "-s", "0", "%s"] watch: ["%s"]' % (f, d)),
        ("run-create-watched", nothing, 'run ["touch", "%s/made.txt"] watch: ["%s"]' % (d, d)),
        ("steps", one, 'steps {\nwrite "%s" "x\\n" mode: overwrite\ncopy "%s" "%s"\nremove "%s"\n}' % (f, f, g, f)),
    ]


def pair_scenarios(a, b):
    """Return the scenarios across two volumes: (name, fixture function, program)."""
    src, dst = a + "/f.txt", b + "/g.txt"

    def one():
        write_file(src, "moving content\n")
        os.makedirs(b, exist_ok=True)

    def two():
        write_file(src, "moving content\n")
        write_file(dst, "old target\n", 0o600)

    def tree():
        write_file(a + "/tree/a.txt", "a\n")
        write_file(a + "/tree/sub/b.txt", "b\n", 0o600)
        os.makedirs(b, exist_ok=True)

    return [
        ("move-file", one, 'move "%s" "%s"' % (src, dst)),
        ("move-overwrite", two, 'move "%s" "%s" on_conflict: overwrite' % (src, dst)),
        ("move-tree", tree, 'move "%s/tree" "%s/tree"' % (a, b)),
        ("copy-overwrite", two, 'copy "%s" "%s" on_conflict: overwrite' % (src, dst)),
    ]


def run_scenario(binary, session, roots, fixture, program):
    """Run one scenario and return None on success or the description of the failure."""
    for root in roots:
        shutil.rmtree(root, ignore_errors=True)
    fixture()
    before = snapshot(roots)
    change = nurt(binary, session, program)
    problem = failure(change)
    if problem:
        return "change: " + problem
    after = snapshot(roots)
    if after == before:
        return "change: nothing changed"
    if change.get("irreversible"):
        return "change reported irreversible: %s" % json.dumps(change.get("irreversible"))[:300]
    op = change.get("op")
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


def guarded(binary, session, roots, fixture, program):
    """As run_scenario, with an error of the file system of the volume reported as a failure."""
    try:
        return run_scenario(binary, session, roots, fixture, program)
    except OSError as error:
        return "fixture or snapshot: %s" % error


def unsupported(d):
    """Return the scenarios that the file system of a directory cannot run, with the reason.

    FAT and exFAT keep no permission bits and no links, and an SMB share mounted
    without the Unix extensions accepts chmod and ignores it: Nurt has nothing
    to undo there, and the scenario would only measure the file system."""
    skipped = {}
    os.makedirs(d, exist_ok=True)
    probe = os.path.join(d, "probe")
    try:
        with open(probe, "w", encoding="utf-8") as handle:
            handle.write("x")
        os.chmod(probe, 0o600)
        if stat.S_IMODE(os.lstat(probe).st_mode) != 0o600:
            skipped["attributes-mode"] = "the file system keeps no permission bits"
    except OSError:
        skipped["attributes-mode"] = "the file system keeps no permission bits"
    try:
        os.symlink(probe, probe + "-link")
    except OSError:
        skipped["create-link"] = "the file system has no symbolic links"
    shutil.rmtree(d, ignore_errors=True)
    return skipped


def conflict_scenarios(d):
    """Return the scenarios with a later change by another program: (name, fixture, program, tamper)."""
    f, g = d + "/f.txt", d + "/g.txt"

    def one():
        write_file(f, "alpha beta\nsecond line\n")

    def two():
        write_file(f, "alpha beta\nsecond line\n")
        write_file(g, "old target\n")

    def tree():
        write_file(d + "/tree/a.txt", "a\n")
        write_file(d + "/tree/sub/b.txt", "b\n", 0o600)

    def nothing():
        os.makedirs(d, exist_ok=True)

    def rewrite(path):
        def change():
            write_file(path, "changed by another program\n")
            return [path]

        return change

    def put(path):
        def change():
            write_file(path, "created by another program\n")
            return [path]

        return change

    def replace_with_link():
        os.remove(d + "/link")
        os.symlink("elsewhere", d + "/link")
        return []

    def set_mode():
        os.chmod(f, 0o640)
        return []

    return [
        ("write-create", nothing, 'write "%s" "new\\n"' % f, rewrite(f)),
        ("write-overwrite", one, 'write "%s" "new\\n" mode: overwrite' % f, rewrite(f)),
        ("write-append", one, 'write "%s" "more\\n" mode: append' % f, rewrite(f)),
        ("replace", one, 'replace "alpha" "gamma" in: "%s"' % f, rewrite(f)),
        ("edit-delete-line", one, 'edit "%s" changes: [{delete_lines: 1..1}]' % f, rewrite(f)),
        ("remove-file", one, 'remove "%s"' % f, put(f)),
        ("remove-tree", tree, 'remove "%s/tree"' % d, put(d + "/tree/a.txt")),
        ("remove-tree-new-file", tree, 'remove "%s/tree"' % d, put(d + "/tree/sub/c.txt")),
        ("create-directory", nothing, 'create "%s/newdir" type: directory' % d, put(d + "/newdir/inner.txt")),
        ("create-link", one, 'create "%s/link" type: link target: "%s"' % (d, f), replace_with_link),
        ("attributes-mode", one, 'attributes "%s" mode: "0600"' % f, set_mode),
        ("move-rename-destination", one, 'move "%s" "%s"' % (f, g), rewrite(g)),
        ("move-rename-source", one, 'move "%s" "%s"' % (f, g), put(f)),
        ("move-overwrite", two, 'move "%s" "%s" on_conflict: overwrite' % (f, g), rewrite(g)),
        ("move-tree", tree, 'move "%s/tree" "%s/moved"' % (d, d), put(d + "/moved/sub/b.txt")),
        ("copy-new", one, 'copy "%s" "%s"' % (f, g), rewrite(g)),
        ("copy-overwrite", two, 'copy "%s" "%s" on_conflict: overwrite' % (f, g), rewrite(g)),
        ("run-truncate-watched", one, 'run ["truncate", "-s", "0", "%s"] watch: ["%s"]' % (f, d), rewrite(f)),
        ("run-create-watched", nothing, 'run ["touch", "%s/made.txt"] watch: ["%s"]' % (d, d), rewrite(d + "/made.txt")),
    ]


def run_conflict(binary, session, roots, fixture, program, tamper):
    """Change, let another program change the result, and check what undo does with it.

    The default undo must refuse and leave everything as the other program
    left it. The forced undos must either refuse without a change or keep the
    content that they replace, so that redo of the undo brings it back.
    """
    for mode in ("report", "force", "restore"):
        for root in roots:
            shutil.rmtree(root, ignore_errors=True)
        fixture()
        change = nurt(binary, session, program)
        problem = failure(change)
        if problem:
            return "change: " + problem
        op = change.get("op")
        if op is None:
            return "change: no operation id"
        touched = tamper()
        tampered = snapshot(roots)
        command = "undo %s" % op if mode == "report" else "undo %s on_conflict: %s" % (op, mode)
        undone = nurt(binary, session, command)
        state = snapshot(roots)
        problem = failure(undone)
        if problem:
            if state != tampered:
                return "undo %s: the refusal changed files: %s" % (mode, difference(tampered, state))
            code = (undone.get("error") or {}).get("code")
            if code != "E_LOG_CONFLICT":
                return "undo %s: refused with %s instead of E_LOG_CONFLICT" % (mode, problem)
            if not conflict_advice(undone):
                return "undo %s: the refusal offers no program to send: %s" % (mode, json.dumps(undone.get("error"))[:300])
            continue
        if mode == "report":
            lost = lost_content(tampered, state, touched)
            if lost:
                return "undo destroyed the content of another program: " + lost
            continue
        back = nurt(binary, session, "redo %s" % undone.get("op"))
        problem = failure(back)
        if problem:
            return "redo of undo %s: %s" % (mode, problem)
        state = snapshot(roots)
        if state != tampered:
            return "redo of undo %s lost the change of another program: %s" % (mode, difference(tampered, state))
    return None


def lost_content(tampered, state, touched):
    """Return the files written by another program whose content no file has after an undo."""
    kept = {entry[2] for entry in state.values() if entry[0] == "file"}
    lost = [path for path in touched if path in tampered and tampered[path][2] not in kept]
    return ", ".join(lost[:4])


MULTI_VARIANTS = ("since", "session", "range", "paths")


def multi_programs(dirs):
    """Return the fixture and the five changes of the multi-operation scenarios on three volumes."""
    names = list(dirs)
    first, second, third = (dirs[names[position % len(names)]] for position in range(3))
    f, new, moved_to, tree, copied = (
        first + "/f.txt",
        second + "/new.txt",
        second + "/g.txt",
        third + "/tree",
        third + "/h.txt",
    )

    def fixture():
        write_file(f, "first volume file\n")
        write_file(third + "/f.txt", "third volume file\n")
        write_file(tree + "/a.txt", "a\n")
        write_file(tree + "/sub/b.txt", "b\n", 0o600)
        write_file(second + "/keep.txt", "second volume file\n")

    programs = [
        'write "%s" "changed\\n" mode: overwrite' % f,
        'write "%s" "new\\n"' % new,
        'move "%s/f.txt" "%s"' % (third, moved_to),
        'remove "%s"' % tree,
        'copy "%s" "%s"' % (f, copied),
    ]
    return fixture, programs, f


def run_multi(binary, session, dirs, variant):
    """Make five changes on three volumes, undo several of them at once and redo the undo."""
    roots = list(dirs.values())
    fixture, programs, watched = multi_programs(dirs)
    for root in roots:
        shutil.rmtree(root, ignore_errors=True)
    fixture()
    states = [snapshot(roots)]
    ops = []
    for program in programs:
        change = nurt(binary, session, program)
        problem = failure(change)
        if problem:
            return "change: " + problem
        if change.get("irreversible"):
            return "SKIP: the volume could not keep the previous content: %s" % irreversible_reason(change)
        if change.get("op") is None:
            return "change: no operation id"
        ops.append(change["op"])
        states.append(snapshot(roots))
    if variant == "since":
        command, expected = "undo since: %d" % ops[1], states[2]
    elif variant == "session":
        command, expected = "undo session: true", states[0]
    elif variant == "range":
        command, expected = "undo to: %d" % ops[2], states[3]
    else:
        command = 'undo %d paths: ["%s"]' % (ops[0], watched)
        expected = dict(states[5])
        expected[watched] = states[0][watched]
    undo = nurt(binary, session, command)
    problem = failure(undo)
    if problem:
        return "undo: " + problem
    state = snapshot(roots)
    if state != expected:
        return "undo: " + difference(expected, state)
    redo = nurt(binary, session, "redo %s" % undo.get("op"))
    problem = failure(redo)
    if problem:
        return "redo: " + problem
    state = snapshot(roots)
    if state != states[5]:
        return "redo: " + difference(states[5], state)
    again = nurt(binary, session, "undo %s" % redo.get("op"))
    problem = failure(again)
    if problem:
        return "undo after redo: " + problem
    state = snapshot(roots)
    if state != expected:
        return "undo after redo: " + difference(expected, state)
    return None


SESSION_VARIANTS = ("disjoint", "same-file", "same-file-include-later", "parallel-disjoint", "parallel-many", "parallel-same-op")


def run_sessions(binary, base_session, dirs, variant):
    """Check that the undo of one session leaves the work of another session alone."""
    d = list(dirs.values())[0]
    roots = [d]
    shutil.rmtree(d, ignore_errors=True)
    a_session, b_session = base_session + "-a", base_session + "-b"
    f, g, shared = d + "/a.txt", d + "/b.txt", d + "/shared.txt"
    write_file(f, "a original\n")
    write_file(g, "b original\n")
    write_file(shared, "shared original\n")
    start = snapshot(roots)
    if variant == "disjoint":
        a = nurt(binary, a_session, 'write "%s" "a changed\\n" mode: overwrite' % f)
        b = nurt(binary, b_session, 'write "%s" "b changed\\n" mode: overwrite' % g)
        for report in (a, b):
            if failure(report):
                return "change: " + failure(report)
        both = snapshot(roots)
        undo = nurt(binary, a_session, "undo")
        if failure(undo):
            return "undo of session a: " + failure(undo)
        expected = dict(both)
        expected[f] = start[f]
        state = snapshot(roots)
        if state != expected:
            return "undo of session a: " + difference(expected, state)
        undo = nurt(binary, b_session, "undo")
        if failure(undo):
            return "undo of session b: " + failure(undo)
        state = snapshot(roots)
        if state != start:
            return "undo of session b: " + difference(start, state)
        return None
    if variant in ("same-file", "same-file-include-later"):
        a = nurt(binary, a_session, 'write "%s" "from a\\n" mode: overwrite' % shared)
        b = nurt(binary, b_session, 'write "%s" "from b\\n" mode: overwrite' % shared)
        for report in (a, b):
            if failure(report):
                return "change: " + failure(report)
        both = snapshot(roots)
        refused = nurt(binary, a_session, "undo %s" % a.get("op"))
        if failure(refused) is None:
            return "undo of the older session overwrote the newer change: " + difference(both, snapshot(roots))
        state = snapshot(roots)
        if state != both:
            return "the refused undo changed files: " + difference(both, state)
        if variant == "same-file":
            return None
        later = nurt(binary, a_session, "undo %s on_conflict: include_later" % a.get("op"))
        if failure(later):
            return "undo with include_later: " + failure(later)
        state = snapshot(roots)
        if state != start:
            return "undo with include_later: " + difference(start, state)
        back = nurt(binary, a_session, "redo %s" % later.get("op"))
        if failure(back):
            return "redo of include_later: " + failure(back)
        state = snapshot(roots)
        if state != both:
            return "redo of include_later: " + difference(both, state)
        return None
    if variant == "parallel-disjoint":
        programs = [(a_session, 'write "%s" "a changed\\n" mode: overwrite' % f), (b_session, 'write "%s" "b changed\\n" mode: overwrite' % g)]
        for report in parallel(binary, programs):
            if failure(report):
                return "parallel change: " + failure(report)
        changed = snapshot(roots)
        reports = parallel(binary, [(a_session, "undo"), (b_session, "undo")])
        for report in reports:
            if failure(report):
                return "parallel undo: " + failure(report)
        state = snapshot(roots)
        if state != start:
            return "parallel undo: " + difference(start, state)
        reports = parallel(binary, [(a_session, "redo"), (b_session, "redo")])
        for report in reports:
            if failure(report):
                return "parallel redo: " + failure(report)
        state = snapshot(roots)
        if state != changed:
            return "parallel redo: " + difference(changed, state)
        return None
    if variant == "parallel-many":
        names = ["%s-%d" % (base_session, number) for number in range(8)]
        for number in range(8):
            write_file("%s/many%d.txt" % (d, number), "original %d\n" % number)
        start = snapshot(roots)
        programs = [(name, 'write "%s/many%d.txt" "changed %d\\n" mode: overwrite' % (d, number, number)) for number, name in enumerate(names)]
        for report in parallel(binary, programs):
            if failure(report):
                return "parallel change: " + failure(report)
        changed = snapshot(roots)
        for report in parallel(binary, [(name, "undo") for name in names]):
            if failure(report):
                return "parallel undo: " + failure(report)
        state = snapshot(roots)
        if state != start:
            return "parallel undo: " + difference(start, state)
        for report in parallel(binary, [(name, "redo") for name in names]):
            if failure(report):
                return "parallel redo: " + failure(report)
        state = snapshot(roots)
        if state != changed:
            return "parallel redo: " + difference(changed, state)
        return None
    change = nurt(binary, a_session, 'write "%s" "from a\\n" mode: overwrite' % shared)
    if failure(change):
        return "change: " + failure(change)
    changed = snapshot(roots)
    reports = parallel(binary, [(a_session, "undo %s" % change.get("op")), (b_session, "undo %s" % change.get("op"))])
    done = [report for report in reports if failure(report) is None]
    state = snapshot(roots)
    if state != start:
        return "parallel undo of one entry: " + difference(start, state)
    if len(done) != 1:
        return "parallel undo of one entry: %d of 2 succeeded: %s" % (len(done), [failure(report) for report in reports])
    refusal = [report for report in reports if failure(report)][0]
    if (refusal.get("error") or {}).get("code") not in ("E_LOG_NOOP", "E_LOG_CONFLICT", "E_LOG_BUSY"):
        return "parallel undo of one entry: unexpected refusal %s" % failure(refusal)
    redo = nurt(binary, a_session, "redo %s" % done[0].get("op"))
    if failure(redo):
        return "redo: " + failure(redo)
    state = snapshot(roots)
    if state != changed:
        return "redo: " + difference(changed, state)
    return None


KILL_DELAYS_MS = (0, 2, 5, 10, 20, 35, 50, 80, 120, 200)


def spawn(binary, session, program):
    """Start one Nurt program without waiting for it."""
    env = dict(os.environ, NURT_SESSION=session, NURT_APPROVE="1")
    return subprocess.Popen([binary, "--json", "--approve", program], stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)


def run_kill(binary, session, dirs, kind, delay_ms):
    """Kill the process of an undo or a redo after a delay, then check that the next start recovers a whole state."""
    d = list(dirs.values())[0]
    roots = [d]
    shutil.rmtree(d, ignore_errors=True)
    for number in range(40):
        write_file("%s/tree/dir%d/file%d.txt" % (d, number % 5, number), "content %d\n" % number, 0o600 if number % 2 else 0o644)
    before = snapshot(roots)
    change = nurt(binary, session, 'remove "%s/tree"' % d)
    if failure(change):
        return "change: " + failure(change)
    after = snapshot(roots)
    if change.get("irreversible"):
        return "SKIP: the volume could not keep the previous content: %s" % irreversible_reason(change)
    op = change.get("op")
    if kind == "undo":
        victim, wanted, other = "undo %s" % op, before, after
    else:
        undone = nurt(binary, session, "undo %s" % op)
        if failure(undone):
            return "undo: " + failure(undone)
        victim, wanted, other = "redo %s" % undone.get("op"), after, before
    process = spawn(binary, session, victim)
    time.sleep(delay_ms / 1000.0)
    process.kill()
    process.communicate()
    state = snapshot(roots)
    if state not in (before, after):
        recovered = nurt(binary, session, "history limit: 3")
        state = snapshot(roots)
        if state not in (before, after):
            return "after the kill and a recovering start the state is neither the one before nor the one after: " + difference(wanted, state)
        if failure(recovered):
            return "history after the kill: " + failure(recovered)
    nurt(binary, session, "history limit: 3")
    state = snapshot(roots)
    if state not in (before, after):
        return "the state after recovery is partial: " + difference(wanted, state)
    if state == other:
        return retry(binary, session, victim, wanted, roots)
    return None


def irreversible_reason(report):
    """Return the reason of the first irreversible marker of a report."""
    marks = report.get("irreversible") or [{}]
    return str(marks[0].get("reason", "unknown"))


def retry(binary, session, victim, wanted, roots):
    """Repeat the interrupted undo or redo and check that it reaches the wanted state."""
    again = nurt(binary, session, victim)
    if failure(again):
        return "repeat after the kill: " + failure(again)
    state = snapshot(roots)
    if state != wanted:
        return "repeat after the kill: " + difference(wanted, state)
    return None


def parallel(binary, programs):
    """Run Nurt programs of several sessions at the same time and return their reports in order."""
    import concurrent.futures

    with concurrent.futures.ThreadPoolExecutor(max_workers=len(programs)) as pool:
        futures = [pool.submit(nurt, binary, session, program) for session, program in programs]
        return [future.result() for future in futures]


def conflict_advice(report):
    """Return whether a refused undo carries a ready program or a statement of the way on."""
    fixes = (report.get("error") or {}).get("fix") or []
    return any(isinstance(fix, str) and fix.startswith("undo ") for fix in fixes)


def selected(only, ident):
    """Return whether the scenario identifier matches the filter."""
    return not only or any(part in ident for part in only)


def main():
    """Run every scenario and print one result line per scenario."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--results")
    parser.add_argument("--volume", action="append", default=[], help="NAME=DIR")
    parser.add_argument("--directory", default="nurt-undo-%d" % os.getpid(), help="name of the test directory on each volume")
    parser.add_argument("--only", action="append", default=[], help="run only scenarios whose identifier contains the text")
    args = parser.parse_args()
    volumes = dict(DEFAULT_VOLUMES)
    for item in args.volume:
        name, _, path = item.partition("=")
        volumes[name] = path
    stamp = "%d-%d" % (int(time.time()), os.getpid())
    session = "undo-acceptance-" + stamp
    dirs = {name: os.path.join(path, args.directory) for name, path in volumes.items()}
    results = []
    for name, d in dirs.items():
        skipped = unsupported(d)
        for scenario, fixture, program in single_scenarios(d):
            ident = "%s/%s" % (name, scenario)
            if not selected(args.only, ident):
                continue
            if scenario in skipped:
                results.append((ident, "SKIP: " + skipped[scenario]))
                continue
            results.append((ident, guarded(args.binary, session, [d], fixture, program)))
    for a_name, a in dirs.items():
        for b_name, b in dirs.items():
            if a_name == b_name:
                continue
            for scenario, fixture, program in pair_scenarios(a, b):
                ident = "%s->%s/%s" % (a_name, b_name, scenario)
                if selected(args.only, ident):
                    results.append((ident, guarded(args.binary, session, [a, b], fixture, program)))
    for name, d in dirs.items():
        for scenario, fixture, program, tamper in conflict_scenarios(d):
            ident = "%s/conflict-%s" % (name, scenario)
            if selected(args.only, ident):
                results.append((ident, run_conflict(args.binary, session, [d], fixture, program, tamper)))
    for variant in MULTI_VARIANTS:
        ident = "all-volumes/multi-%s" % variant
        if selected(args.only, ident):
            results.append((ident, run_multi(args.binary, "%s-multi-%s" % (session, variant), dirs, variant)))
    for variant in SESSION_VARIANTS:
        ident = "first-volume/sessions-%s" % variant
        if selected(args.only, ident):
            results.append((ident, run_sessions(args.binary, "%s-%s" % (session, variant), dirs, variant)))
    for name, d in dirs.items():
        for kind in ("undo", "redo"):
            for delay in KILL_DELAYS_MS:
                ident = "%s/kill-%s-after-%dms" % (name, kind, delay)
                if selected(args.only, ident):
                    results.append((ident, run_kill(args.binary, "%s-kill-%s-%d" % (session, kind, delay), {name: d}, kind, delay)))
    for d in dirs.values():
        shutil.rmtree(d, ignore_errors=True)
    def verdict(problem):
        if not problem:
            return "PASS"
        return "SKIP" if problem.startswith("SKIP:") else "FAIL"

    lines = ["%s\t%s\t%s" % (ident, verdict(problem), problem or "") for ident, problem in results]
    print("\n".join(lines))
    failed = sum(1 for _, problem in results if verdict(problem) == "FAIL")
    skipped = sum(1 for _, problem in results if verdict(problem) == "SKIP")
    print("total %d, passed %d, skipped %d, failed %d" % (len(results), len(results) - failed - skipped, skipped, failed))
    if args.results:
        os.makedirs(args.results, exist_ok=True)
        with open(os.path.join(args.results, "undo.tsv"), "w", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
