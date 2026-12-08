#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           /tests/acceptance/linux/undo.py (path in the repository)
# Responsibility:   Checks that undo and redo restore every change on every volume of the host.
# Dependencies:     python3, the nurt executable under test
# Author:           Danaco Official
# Version:          0.1.8, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Usage: python3 -I undo.py NURT [--results DIR] [--volume NAME=DIR ...] [--directory NAME]
#
# Every scenario prepares files with Python, changes them with one Nurt
# program, and then checks three transitions against snapshots of the
# directories involved: undo of the change gives the state before, redo gives
# the state after, and undo of the redo gives the state before again. A
# snapshot holds, per path, the type, the permission bits, and the content
# hash or the link target. Scenarios run on each volume alone and on every
# ordered pair of volumes (moves and copies across volumes).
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


def main():
    """Run every scenario and print one result line per scenario."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--results")
    parser.add_argument("--volume", action="append", default=[], help="NAME=DIR")
    parser.add_argument("--directory", default="nurt-undo-%d" % os.getpid(), help="name of the test directory on each volume")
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
            if scenario in skipped:
                results.append(("%s/%s" % (name, scenario), "SKIP: " + skipped[scenario]))
                continue
            problem = guarded(args.binary, session, [d], fixture, program)
            results.append(("%s/%s" % (name, scenario), problem))
    for a_name, a in dirs.items():
        for b_name, b in dirs.items():
            if a_name == b_name:
                continue
            for scenario, fixture, program in pair_scenarios(a, b):
                problem = guarded(args.binary, session, [a, b], fixture, program)
                results.append(("%s->%s/%s" % (a_name, b_name, scenario), problem))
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
