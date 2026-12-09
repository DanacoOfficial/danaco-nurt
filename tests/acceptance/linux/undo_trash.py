#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           /tests/acceptance/linux/undo_trash.py (path in the repository)
# Responsibility:   Checks that the limits and the volumes of the trash never make a change irreversible without a warning.
# Dependencies:     python3, the nurt executable under test, undo.py of the same directory
# Author:           Danaco Official
# Version:          0.1.9, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Usage: python3 -I undo_trash.py NURT [--results DIR] [--directory DIR] [--only TEXT]
#
# Every scenario sets the limits of the trash with environment variables or a
# configuration file, runs Nurt programs without the option `approve` unless
# the scenario says so, and checks the result of the call and the state of the
# files. Each scenario has its own session. The directory of the scenarios
# lies under /tmp, in the free zone of the host, so that only the size of the
# change can require an approval.
#
# The scenarios of a read-only volume and of a full volume mount a small tmpfs
# and need root or sudo without a password; without it they are reported as
# SKIP. The scenario of the expiry waits 65 seconds: the age limit is 10 seconds and the journal reviews its entries once in 60 seconds.
#
# Results: one line per scenario with the identifier, PASS or FAIL and the
# detail, separated by tabs, printed and written to the file undo_trash.tsv in
# DIR when --results is given. The exit code is 1 when any scenario failed.

import argparse
import contextlib
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("undo_harness", os.path.join(HERE, "undo.py"))
HARNESS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HARNESS)

BIG = "x" * 4096 + "\n"


def call(binary, session, program, env=None, approve=False):
    """Run one Nurt program and return its report."""
    variables = dict(os.environ, NURT_SESSION=session)
    variables.pop("NURT_APPROVE", None)
    variables.update(env or {})
    argv = [binary, "--json"] + (["--approve"] if approve else []) + [program]
    proc = subprocess.run(argv, capture_output=True, text=True, env=variables, timeout=120, check=False)
    try:
        return json.loads(proc.stdout).get("report", {})
    except json.JSONDecodeError:
        return {"status": "error", "error": {"code": "E_OUTPUT", "message": proc.stdout + proc.stderr}}


def code(report):
    """Return the error code of a report, or None."""
    return (report.get("error") or {}).get("code")


def reasons(report):
    """Return the reasons of the irreversible effects of a report."""
    return [entry.get("reason") for entry in report.get("irreversible") or []]


def scenario_oversize_needs_approval(binary, session, d):
    """A change above `nurt-trash.max_op_size` is stopped before it runs and then undone only as irreversible."""
    f = d + "/big.txt"
    HARNESS.write_file(f, BIG)
    before = HARNESS.snapshot([d])
    env = {"NURT_TRASH_MAX_OP_SIZE": "1kib"}
    program = 'write "%s" "new\\n" mode: overwrite' % f
    report = call(binary, session, program, env)
    if code(report) != "E_APPROVAL_REQUIRED":
        return "no approval was required: %s %s" % (report.get("status"), code(report))
    if report.get("status") != "planned":
        return "status %s instead of planned" % report.get("status")
    if "too_large_for_trash" not in json.dumps(report):
        return "the report does not name too_large_for_trash"
    if HARNESS.snapshot([d]) != before:
        return "the file changed before the approval"
    approved = call(binary, session, program, env, approve=True)
    if HARNESS.failure(approved):
        return "approved change failed: " + HARNESS.failure(approved)
    if "too_large_for_trash" not in reasons(approved):
        return "the approved change is not marked irreversible: %s" % reasons(approved)
    return None


def scenario_raised_limit_keeps_undo(binary, session, d):
    """With the limit raised the same change needs no approval and is undone."""
    f = d + "/big.txt"
    HARNESS.write_file(f, BIG)
    before = HARNESS.snapshot([d])
    env = {"NURT_TRASH_MAX_OP_SIZE": "1mib"}
    report = call(binary, session, 'write "%s" "new\\n" mode: overwrite' % f, env)
    if HARNESS.failure(report):
        return "change: " + HARNESS.failure(report)
    undo = call(binary, session, "undo %s" % report.get("op"), env)
    if HARNESS.failure(undo):
        return "undo: " + HARNESS.failure(undo)
    state = HARNESS.snapshot([d])
    return None if state == before else "undo: " + HARNESS.difference(before, state)


def scenario_oversize_keep_needs_no_approval(binary, session, d):
    """With `nurt-trash.oversize = keep` an operation above the budget is kept and undone."""
    f = d + "/big.txt"
    HARNESS.write_file(f, "y" * (2 << 20))
    before = HARNESS.snapshot([d])
    env = {"NURT_TRASH_MAX_SIZE": "1mib", "NURT_TRASH_MAX_OP_SIZE": "unlimited", "NURT_TRASH_OVERSIZE": "keep"}
    report = call(binary, session, 'write "%s" "new\\n" mode: overwrite' % f, env)
    if HARNESS.failure(report):
        return "change: " + HARNESS.failure(report)
    undo = call(binary, session, "undo %s" % report.get("op"), env)
    if HARNESS.failure(undo):
        return "undo: " + HARNESS.failure(undo)
    state = HARNESS.snapshot([d])
    return None if state == before else "undo: " + HARNESS.difference(before, state)


def scenario_preview_names_oversize(binary, session, d):
    """A preview names the irreversible effect and changes nothing."""
    f = d + "/big.txt"
    HARNESS.write_file(f, BIG)
    before = HARNESS.snapshot([d])
    env = {"NURT_TRASH_MAX_OP_SIZE": "1kib"}
    report = call(binary, session, 'write "%s" "new\\n" mode: overwrite preview: true' % f, env)
    if "too_large_for_trash" not in json.dumps(report):
        return "the preview does not name too_large_for_trash"
    return None if HARNESS.snapshot([d]) == before else "the preview changed the file"


def history_row(binary, session, op, env=None):
    """Return the fields of the record of an operation in `history`, or None."""
    report = call(binary, session, "history %s" % op, env)
    rows = ((report.get("records") or {}).get("rows")) or []
    for row in rows:
        fields = {
            name: value.get("v") if isinstance(value, dict) and "v" in value else value
            for name, value in (row.get("fields") or row).items()
        }
        if str(fields.get("id")) == str(op):
            return fields
    return None


def release_entries(binary, session, d, env):
    """Overwrite files until a report names the first operation as released; return the error, the operations and the named entries."""
    files = ["%s/f%d.txt" % (d, n) for n in range(3)]
    source = d + "/replacement.txt"
    HARNESS.write_file(source, "b" * 600000)
    for path in files:
        HARNESS.write_file(path, "a" * 600000)
    ops = []
    named = []
    # Every change keeps 600 kB of the previous content in a trash of 1 MiB, so
    # each one releases the oldest entries. An account with a long history
    # first releases that history, and the report names only the newest twelve
    # of the entries it releases, so the changes go on until a report names the
    # first operation of the scenario.
    for step in range(10):
        path = files[step % len(files)]
        report = call(binary, session, 'copy "%s" "%s" on_conflict: overwrite' % (source, path), env, approve=True)
        if HARNESS.failure(report):
            return "change: " + HARNESS.failure(report), ops, named
        ops.append(report.get("op"))
        named += [entry for entry in report.get("irreversible") or [] if entry.get("reason") == "trash_entries_expired"]
        if step >= 2 and str(ops[0]) in json.dumps(named):
            break
    return None, ops, named


def scenario_released_entries_are_named(binary, session, d):
    """An operation that releases older entries names them; history and undo say why they expired."""
    env = {"NURT_TRASH_MAX_SIZE": "1mib", "NURT_TRASH_MAX_OP_SIZE": "unlimited"}
    error, ops, named = release_entries(binary, session, d, env)
    if error:
        return error
    if not named:
        return "no operation named the entries that it released"
    if str(ops[0]) not in json.dumps(named):
        return "no report names operation %s: %s" % (ops[0], json.dumps(named)[:300])
    row = history_row(binary, session, ops[0], env)
    if not row or row.get("state") != "expired" or row.get("expired_by") != "size":
        return "history does not show why operation %s expired: %s" % (ops[0], row)
    undo = call(binary, session, "undo %s" % ops[0], env)
    if code(undo) != "E_TRASH_EXPIRED":
        return "undo of the released operation: %s" % (HARNESS.failure(undo) or "succeeded")
    message = (undo.get("error") or {}).get("message", "")
    if "nurt-trash.max_size" not in message:
        return "the error does not name the size budget: %s" % message
    return None


def config_file(d, text):
    """Write a configuration file of the scenario and return its path."""
    path = d + "/nurt-config.toml"
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)
    return path


def scenario_expiry_is_shown_and_explained(binary, session, d):
    """History shows when an operation expires; after that undo says that the age limit expired it."""
    path = config_file(d, '[nurt-trash]\nmax_age = "10s"\n[nurt-log]\nsession_idle = "0s"\n')
    env = {"NURT_CONFIG": path}
    f = d + "/f.txt"
    HARNESS.write_file(f, "before\n")
    report = call(binary, session, 'write "%s" "after\\n" mode: overwrite' % f, env, approve=True)
    if HARNESS.failure(report):
        return "change: " + HARNESS.failure(report)
    op = report.get("op")
    row = history_row(binary, session, op, env)
    if not row or not row.get("expires"):
        return "history shows no expiry time: %s" % row
    # The journal reviews its entries at most once in 60 seconds.
    time.sleep(65)
    later = call(binary, session, 'write "%s" "later\\n" mode: overwrite' % f, env, approve=True)
    if HARNESS.failure(later):
        return "the change after the wait failed: " + HARNESS.failure(later)
    row = history_row(binary, session, op, env)
    if not row or row.get("state") != "expired" or row.get("expired_by") != "time":
        return "history does not show that the age limit expired the operation: %s (the change after the wait: %s)" % (row, later.get("op"))
    undo = call(binary, session, "undo %s" % op, env)
    if code(undo) != "E_TRASH_EXPIRED":
        return "undo of the expired operation: %s" % (HARNESS.failure(undo) or "succeeded")
    if "nurt-trash.max_age" not in (undo.get("error") or {}).get("message", ""):
        return "the error does not name the age limit: %s" % undo.get("error")
    return None


def roundtrip(binary, session, roots, program, env=None):
    """Change, undo, redo and undo of the redo with one environment; None on success."""
    before = HARNESS.snapshot(roots)
    change = call(binary, session, program, env, approve=True)
    if HARNESS.failure(change):
        return "change: " + HARNESS.failure(change)
    after = HARNESS.snapshot(roots)
    if change.get("irreversible"):
        return "change reported irreversible: %s" % json.dumps(change.get("irreversible"))[:300]
    undo = call(binary, session, "undo %s" % change.get("op"), env)
    if HARNESS.failure(undo):
        return "undo: " + HARNESS.failure(undo)
    state = HARNESS.snapshot(roots)
    if state != before:
        return "undo: " + HARNESS.difference(before, state)
    redo = call(binary, session, "redo %s" % undo.get("op"), env)
    if HARNESS.failure(redo):
        return "redo: " + HARNESS.failure(redo)
    state = HARNESS.snapshot(roots)
    if state != after:
        return "redo: " + HARNESS.difference(after, state)
    return None


def scenario_host_without_a_disk_trash(binary, session, d):
    """With the state of the account on a memory volume no trash can name the previous content: the change asks for an approval."""
    home = "/dev/shm/nurt-undo-trash-home-%d" % os.getpid()
    shutil.rmtree(home, ignore_errors=True)
    os.makedirs(home, exist_ok=True)
    env = {"HOME": home, "NURT_STATE_DIR": home + "/state", "XDG_STATE_HOME": home + "/state"}
    try:
        f = d + "/f.txt"
        HARNESS.write_file(f, "before\n")
        before = HARNESS.snapshot([d])
        program = 'write "%s" "after\\n" mode: overwrite' % f
        refused = call(binary, session, program, env)
        if code(refused) != "E_APPROVAL_REQUIRED":
            return "no approval was required: %s" % (HARNESS.failure(refused) or refused.get("status"))
        if HARNESS.snapshot([d]) != before:
            return "the file changed before the approval"
        approved = call(binary, session, program, env, approve=True)
        if HARNESS.failure(approved):
            return "approved change failed: " + HARNESS.failure(approved)
        if not reasons(approved):
            return "the approved change is not marked irreversible"
        return None
    finally:
        shutil.rmtree(home, ignore_errors=True)


def mount_available():
    """Whether the scenarios may mount volumes: root or sudo without a password."""
    if os.geteuid() == 0:
        return True
    return subprocess.run(["sudo", "-n", "true"], capture_output=True, check=False).returncode == 0


def privileged(*argv):
    """Run a command as root and return its exit code."""
    prefix = [] if os.geteuid() == 0 else ["sudo", "-n"]
    return subprocess.run(prefix + list(argv), capture_output=True, check=False).returncode


class Volume:
    """A small tmpfs volume mounted for one scenario."""

    def __init__(self, path, size):
        self.path = path
        self.size = size

    def __enter__(self):
        os.makedirs(self.path, exist_ok=True)
        if privileged("mount", "-t", "tmpfs", "-o", "size=%s,uid=%d" % (self.size, os.getuid()), "tmpfs", self.path) != 0:
            raise OSError("mount of %s failed" % self.path)
        return self

    def remount(self, mode):
        """Remount read-only (ro) or read-write (rw)."""
        return privileged("mount", "-o", "remount,%s" % mode, self.path) == 0

    def __exit__(self, *unused):
        privileged("umount", "-l", self.path)
        shutil.rmtree(self.path, ignore_errors=True)


def leftovers(root):
    """Names of the temporary files that an interrupted change left under a directory."""
    found = []
    for current, _, files in os.walk(root):
        found.extend(os.path.join(current, name) for name in files if name.startswith(".nurt-tmp"))
    return found


def scenario_read_only_volume(binary, session, d):
    """A change on a read-only volume says so and loses nothing; undo works after the volume is writable again."""
    if not mount_available():
        return "SKIP: mounting needs root or sudo without a password"
    mount = d + "/ro"
    with Volume(mount, "4m") as volume:
        env = {"NURT_SPACE_RESERVE": "1mib", "NURT_SPACE_SOFT": "2mib"}
        f = mount + "/f.txt"
        HARNESS.write_file(f, "before\n")
        done = call(binary, session, 'write "%s" "after\\n" mode: overwrite' % f, env, approve=True)
        if HARNESS.failure(done):
            return "change: " + HARNESS.failure(done)
        if not volume.remount("ro"):
            return "SKIP: remount failed"
        state = HARNESS.snapshot([mount])
        refused = call(binary, session, 'write "%s" "again\\n" mode: overwrite' % f, env, approve=True)
        if code(refused) != "E_PERMISSION" or "read-only" not in (refused.get("error") or {}).get("message", ""):
            return "the change on a read-only volume: %s" % (HARNESS.failure(refused) or "succeeded")
        undo = call(binary, session, "undo %s" % done.get("op"), env)
        if code(undo) != "E_PERMISSION" or "read-only" not in (undo.get("error") or {}).get("message", ""):
            return "undo on a read-only volume: %s" % (HARNESS.failure(undo) or "succeeded")
        if HARNESS.snapshot([mount]) != state:
            return "a refused change altered the volume"
        if leftovers(mount):
            return "temporary files were left: %s" % leftovers(mount)
        if not volume.remount("rw"):
            return "SKIP: remount failed"
        undo = call(binary, session, "undo %s" % done.get("op"), env)
        if HARNESS.failure(undo):
            return "undo after the volume is writable: " + HARNESS.failure(undo)
        with open(f, encoding="utf-8") as handle:
            if handle.read() != "before\n":
                return "undo did not restore the content"
    return None


def scenario_full_volume(binary, session, d):
    """A change and an undo on a full volume fail with a clear error, lose nothing and leave no temporary file."""
    if not mount_available():
        return "SKIP: mounting needs root or sudo without a password"
    mount = d + "/full"
    with Volume(mount, "1m"):
        env = {"NURT_SPACE_RESERVE": "100kib", "NURT_SPACE_SOFT": "200kib"}
        f = mount + "/f.txt"
        HARNESS.write_file(f, "before\n")
        done = call(binary, session, 'write "%s" "after\\n" mode: overwrite' % f, env, approve=True)
        if HARNESS.failure(done):
            return "change: " + HARNESS.failure(done)
        filler = mount + "/filler"
        with open(filler, "wb") as handle, contextlib.suppress(OSError):
            while True:
                handle.write(b"\0" * 4096)
                handle.flush()
        state = HARNESS.snapshot([mount])
        source = d + "/replacement.txt"
        HARNESS.write_file(source, "z" * 200000)
        refused = call(binary, session, 'copy "%s" "%s" on_conflict: overwrite' % (source, f), env, approve=True)
        if code(refused) != "E_NO_SPACE":
            return "the change on a full volume: %s" % (HARNESS.failure(refused) or "succeeded")
        if HARNESS.snapshot([mount]) != state:
            return "a refused change altered the volume"
        undo = call(binary, session, "undo %s" % done.get("op"), env)
        if undo.get("status") == "ok":
            with open(f, encoding="utf-8") as handle:
                if handle.read() != "before\n":
                    return "undo reported success without restoring the content"
        elif code(undo) != "E_NO_SPACE" or "full" not in (undo.get("error") or {}).get("message", ""):
            return "undo on a full volume: %s" % HARNESS.failure(undo)
        elif HARNESS.snapshot([mount]) != state:
            return "a refused undo altered the volume"
        if leftovers(mount):
            return "temporary files were left: %s" % leftovers(mount)
        os.remove(filler)
        if undo.get("status") != "ok":
            undo = call(binary, session, "undo %s" % done.get("op"), env)
            if HARNESS.failure(undo):
                return "undo after space was freed: " + HARNESS.failure(undo)
        with open(f, encoding="utf-8") as handle:
            if handle.read() != "before\n":
                return "undo did not restore the content"
    return None


SCENARIOS = [
    ("oversize-needs-approval", scenario_oversize_needs_approval),
    ("raised-limit-keeps-undo", scenario_raised_limit_keeps_undo),
    ("oversize-keep-needs-no-approval", scenario_oversize_keep_needs_no_approval),
    ("preview-names-oversize", scenario_preview_names_oversize),
    ("released-entries-are-named", scenario_released_entries_are_named),
    ("expiry-is-shown-and-explained", scenario_expiry_is_shown_and_explained),
    ("host-without-a-disk-trash", scenario_host_without_a_disk_trash),
    ("read-only-volume", scenario_read_only_volume),
    ("full-volume", scenario_full_volume),
]


def main():
    """Run every scenario and print one result line per scenario."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--results")
    parser.add_argument("--directory", default="/tmp/nurt-undo-trash-%d" % os.getpid())
    parser.add_argument("--only", default="", help="run the scenarios whose name contains this text")
    args = parser.parse_args()
    results = []
    stamp = "%d-%d" % (int(time.time()), os.getpid())
    for name, scenario in SCENARIOS:
        shutil.rmtree(args.directory, ignore_errors=True)
        os.makedirs(args.directory, exist_ok=True)
        if args.only not in name:
            continue
        try:
            problem = scenario(args.binary, "undo-trash-%s-%s" % (name, stamp), args.directory)
        except OSError as error:
            problem = "fixture or snapshot: %s" % error
        results.append((name, problem))
    shutil.rmtree(args.directory, ignore_errors=True)

    def verdict(problem):
        if not problem:
            return "PASS"
        return "SKIP" if problem.startswith("SKIP:") else "FAIL"

    lines = ["%s\t%s\t%s" % (name, verdict(problem), problem or "") for name, problem in results]
    print("\n".join(lines))
    failed = sum(1 for _, problem in results if verdict(problem) == "FAIL")
    skipped = sum(1 for _, problem in results if verdict(problem) == "SKIP")
    print(
        "total %d, passed %d, skipped %d, failed %d"
        % (len(results), len(results) - failed - skipped, skipped, failed)
    )
    if args.results:
        os.makedirs(args.results, exist_ok=True)
        with open(os.path.join(args.results, "undo_trash.tsv"), "w", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
