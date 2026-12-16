#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/linux/undo_files.py
# Responsibility:   Checks undo and redo of hard links, metadata, special files, symbolic-link trees and large files on Linux.
# Dependencies:     python3, a nurt binary
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Acceptance of undo and redo for file kinds and metadata.

Usage: ``python3 -I undo_files.py NURT [--results DIR] [--volume NAME=DIR]
[--only ID,...] [--root] [--base DIR]``

Every scenario builds a state, takes a snapshot, runs one Nurt program, takes
the snapshot again, runs ``undo``, ``redo`` and ``undo`` and compares the
snapshots: after ``undo`` the tree equals the state before the program, after
``redo`` it equals the state after the program, and after the final ``undo`` it
equals the state before again. A snapshot records for every entry the type, the
mode, the owner, the group, the sizes, the SHA-256 of the data, the extents of a
sparse file, the target of a link, the number of hard links and their grouping,
the device numbers, the extended attributes (which include ACLs) and the time
of the last modification. Directory times are not compared.

Volumes: ``--volume NAME=DIR`` names a directory on another file system; the
scenarios that need two volumes use ``alt`` and ``tmp``. The scenarios that
need administrator rights run with ``--root`` only (inside a disposable
machine). The exit code is 1 when a scenario failed.
"""

import argparse
import contextlib
import hashlib
import os
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import time

DEFAULT_BASE = "/var/tmp/nurt-undo-4"
TIME_NS = 1_700_000_000_123_456_789


def sha256_of(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        while chunk := handle.read(1 << 22):
            digest.update(chunk)
    return digest.hexdigest()


def extents_of(path, size):
    """Data extents of a file as (start, end) pairs; empty for dense files."""
    found = []
    if not hasattr(os, "SEEK_DATA"):
        return found
    fd = os.open(path, os.O_RDONLY)
    try:
        offset = 0
        while offset < size:
            try:
                start = os.lseek(fd, offset, os.SEEK_DATA)
            except OSError:
                start = None
            if start is None:
                break
            end = os.lseek(fd, start, os.SEEK_HOLE)
            found.append((start, end))
            offset = end
    finally:
        os.close(fd)
    return found


def xattrs_of(path):
    out = {}
    if not hasattr(os, "listxattr"):
        # The xattr tool of macOS opens the entry, and the open of a fifo waits
        # for a writer; fifos and sockets are recorded without attributes.
        if stat.S_IFMT(os.lstat(path).st_mode) in (stat.S_IFIFO, stat.S_IFSOCK):
            return out
        listing = subprocess.run(["xattr", path], capture_output=True, text=True, check=False)
        for name in sorted(listing.stdout.split()):
            value = subprocess.run(["xattr", "-p", name, path], capture_output=True, check=False)
            out[name] = value.stdout.hex()
        return out
    try:
        names = os.listxattr(path, follow_symlinks=False)
    except OSError:
        return out
    for name in names:
        try:
            out[name] = os.getxattr(path, name, follow_symlinks=False).hex()
        except OSError as error:
            out[name] = "error:%d" % error.errno
    return out


def set_xattr(path, name, value):
    """Sets an extended attribute with Python on Linux and with xattr on macOS."""
    if hasattr(os, "setxattr"):
        os.setxattr(path, name, value)
    else:
        subprocess.run(["xattr", "-w", name, value.decode("latin-1"), path], check=True)


def snapshot(roots):
    """Maps every path below the roots to its recorded properties."""
    state = {}
    groups = {}
    for name, root in sorted(roots.items()):
        for directory, dirs, files in os.walk(root, followlinks=False):
            dirs.sort()
            for entry in sorted(dirs + files):
                path = os.path.join(directory, entry)
                info = os.lstat(path)
                kind = stat.S_IFMT(info.st_mode)
                record = {
                    "type": oct(kind),
                    "mode": oct(stat.S_IMODE(info.st_mode)),
                    "uid": info.st_uid,
                    "gid": info.st_gid,
                    "xattr": xattrs_of(path),
                }
                if kind == stat.S_IFLNK:
                    record["link_mtime_ns"] = info.st_mtime_ns
                elif kind != stat.S_IFDIR:
                    record["mtime_ns"] = info.st_mtime_ns
                if kind == stat.S_IFREG:
                    record["size"] = info.st_size
                    record["sha256"] = sha256_of(path)
                    record["extents"] = (
                        extents_of(path, info.st_size)
                        if info.st_blocks * 512 < info.st_size
                        else []
                    )
                    key = (info.st_dev, info.st_ino)
                    record["nlink"] = info.st_nlink
                    record["group"] = groups.setdefault(key, len(groups))
                elif kind == stat.S_IFLNK:
                    record["target"] = os.readlink(path)
                elif kind in (stat.S_IFCHR, stat.S_IFBLK):
                    record["rdev"] = [os.major(info.st_rdev), os.minor(info.st_rdev)]
                state[name + ":" + os.path.relpath(path, root)] = record
    return state


def compare(expected, actual, strict=True):
    """Returns the lines that describe the differences of two snapshots.

    The lines are grouped by the kind of difference; each group shows its first
    three paths and the number of the others. The modification time of a
    symbolic link is compared only when `strict` is set: a link that a program
    or a redo creates has the time of its creation.
    """
    groups = {}
    for path in sorted(set(expected) | set(actual)):
        if path not in actual:
            groups.setdefault("missing", []).append(path)
        elif path not in expected:
            groups.setdefault("unexpected", []).append(path)
        elif expected[path] != actual[path]:
            for field in sorted(set(expected[path]) | set(actual[path])):
                if field == "link_mtime_ns" and not strict:
                    continue
                want = expected[path].get(field)
                have = actual[path].get(field)
                if want != have:
                    text = "%s: expected %.60r found %.60r" % (path, want, have)
                    groups.setdefault(field, []).append(text)
    lines = []
    for field in sorted(groups, key=lambda name: (name.endswith("mtime_ns"), name)):
        shown = groups[field][:3]
        extra = len(groups[field]) - len(shown)
        lines.append("%s (%d): %s%s" % (field, len(groups[field]), " | ".join(shown), " | ..." if extra else ""))
    return lines


class Session:
    """An isolated account directory and configuration for one scenario."""

    def __init__(self, nurt, home, volumes, name):
        self.nurt = nurt
        self.home = home
        os.makedirs(home, exist_ok=True)
        config = os.path.join(home, "nurt.toml")
        with open(config, "w", encoding="utf-8") as handle:
            for mount in volumes:
                handle.write('[nurt-trash.volume."%s"]\nenabled = true\n\n' % mount)
        self.env = dict(
            os.environ,
            HOME=home,
            NURT_CONFIG=config,
            NURT_SESSION="undo-files-%s-%d" % (name, os.getpid()),
            NURT_APPROVE="1",
        )

    def run(self, *args, timeout=600):
        started = time.monotonic()
        done = subprocess.run(
            [self.nurt, *args],
            env=self.env,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        return done.returncode, done.stdout + done.stderr, time.monotonic() - started


def quote(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def write_file(path, data=b"data", mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as handle:
        handle.write(data)
    os.chmod(path, mode)


def volume_mounts(volumes):
    mounts = set()
    for directory in volumes.values():
        path = os.path.realpath(directory)
        while not os.path.ismount(path):
            path = os.path.dirname(path)
        mounts.add(path)
    return sorted(mounts)


class Scenario:
    def __init__(self, ident, title, setup, program, needs_root=False, volumes=()):
        self.ident = ident
        self.title = title
        self.setup = setup
        self.program = program
        self.needs_root = needs_root
        self.volumes = volumes


def execute(scenario, nurt, volumes, workdir):
    roots = {}
    for name in ("tmp",) + tuple(scenario.volumes):
        roots[name] = os.path.join(volumes[name], scenario.ident)
        shutil.rmtree(roots[name], ignore_errors=True)
        os.makedirs(roots[name])
    session = Session(nurt, os.path.join(workdir, scenario.ident), volume_mounts(volumes), scenario.ident)
    scenario.setup(roots)
    before = snapshot(roots)
    code, output, took = session.run("exec", scenario.program(roots))
    if code != 0:
        return False, "program failed (%d): %s" % (code, output.strip()[:600])
    after = snapshot(roots)
    problems = []
    steps = (
        ("undo", before, "state before", True),
        ("redo", after, "state after", False),
        ("undo", before, "state before (second undo)", True),
    )
    for command, want, label, strict in steps:
        code, output, _ = session.run(command)
        if code != 0:
            problems.append("%s failed (%d): %s" % (command, code, output.strip()[:600]))
            break
        differences = compare(want, snapshot(roots), strict)
        if differences:
            problems.append("%s differs from the %s:" % (command, label))
            problems.extend("  " + line for line in differences[:12])
            break
    for root in roots.values():
        shutil.rmtree(root, ignore_errors=True)
    return not problems, "; ".join(problems) if problems else "%.1fs" % took


# Setup helpers -------------------------------------------------------------


def p(roots, name, *rest):
    return os.path.join(roots[name], *rest)


def setup_hardlinks(roots):
    base = roots["tmp"]
    write_file(os.path.join(base, "a"), b"shared content")
    os.link(os.path.join(base, "a"), os.path.join(base, "b"))
    os.link(os.path.join(base, "a"), os.path.join(base, "c"))
    write_file(os.path.join(base, "other"), b"other content")
    os.mkdir(os.path.join(base, "dir"))


def setup_metadata(roots):
    base = roots["tmp"]
    target = os.path.join(base, "f")
    write_file(target, b"metadata content", 0o640)
    set_xattr(target, "user.alpha" if hasattr(os, "setxattr") else "com.example.alpha", b"one")
    set_xattr(target, "user.beta" if hasattr(os, "setxattr") else "com.example.beta", bytes(range(32, 120)))
    if shutil.which("setfacl"):
        subprocess.run(["setfacl", "-m", "u:%d:r--,m::r--" % os.getuid(), target], check=False)
    os.utime(target, ns=(TIME_NS, TIME_NS))
    write_file(os.path.join(base, "g"), b"second", 0o600)
    os.utime(os.path.join(base, "g"), ns=(TIME_NS + 5, TIME_NS + 5))
    os.mkdir(os.path.join(base, "dir"))


def setup_special(roots):
    base = roots["tmp"]
    os.mkfifo(os.path.join(base, "fifo"), 0o640)
    sock = socket.socket(socket.AF_UNIX)
    sock.bind(os.path.join(base, "sock"))
    sock.close()
    os.mkdir(os.path.join(base, "dir"))
    write_file(os.path.join(base, "plain"), b"plain")
    os.mkfifo(os.path.join(base, "fifo2"))


def setup_tree(roots):
    base = os.path.join(roots["tmp"], "tree")
    os.makedirs(os.path.join(base, "sub", "deep"))
    write_file(os.path.join(base, "sub", "file"), b"payload")
    write_file(os.path.join(base, "top"), b"top")
    os.symlink("sub/file", os.path.join(base, "rel"))
    os.symlink("../outside", os.path.join(base, "sub", "up"))
    os.symlink(os.path.join(base, "top"), os.path.join(base, "abs"))
    os.symlink("missing-target", os.path.join(base, "dangling"))
    os.symlink("/nonexistent/absolute", os.path.join(base, "dangling-abs"))
    os.symlink("loop-b", os.path.join(base, "loop-a"))
    os.symlink("loop-a", os.path.join(base, "loop-b"))
    os.symlink(".", os.path.join(base, "sub", "deep", "self"))
    os.symlink("../..", os.path.join(base, "sub", "deep", "parent"))
    os.symlink("sub", os.path.join(base, "dirlink"))
    write_file(os.path.join(roots["tmp"], "outside"), b"outside")
    os.utime(os.path.join(base, "sub", "file"), ns=(TIME_NS, TIME_NS))
    if "alt" in roots:
        os.makedirs(os.path.join(roots["alt"], "dest"))


def sparse_file(path, size, marks):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as handle:
        handle.truncate(size)
        for offset, data in marks:
            handle.seek(offset)
            handle.write(data)


def setup_sparse(roots):
    base = roots["tmp"]
    sparse_file(os.path.join(base, "sparse"), 64 << 20, [(0, b"head"), (32 << 20, b"middle"), ((64 << 20) - 4, b"tail")])
    write_file(os.path.join(base, "dense"), b"x" * 1000)


def setup_devices(roots):
    base = roots["tmp"]
    os.mknod(os.path.join(base, "chr"), 0o660 | stat.S_IFCHR, os.makedev(1, 3))
    os.mknod(os.path.join(base, "blk"), 0o640 | stat.S_IFBLK, os.makedev(7, 5))
    os.mkdir(os.path.join(base, "dir"))
    write_file(os.path.join(base, "plain"), b"plain")


def setup_foreign(roots):
    base = roots["tmp"]
    for name, uid, gid, mode in (("owned", 1234, 2345, 0o4750), ("secret", 1234, 2345, 0o600)):
        path = os.path.join(base, name)
        write_file(path, b"private content of " + name.encode())
        os.chown(path, uid, gid)
        os.chmod(path, mode)
        for attribute in ("user.tag", "trusted.tag"):
            with contextlib.suppress(OSError):
                os.setxattr(path, attribute, b"t")
        os.utime(path, ns=(TIME_NS, TIME_NS))
    with contextlib.suppress(OSError):
        os.setxattr(os.path.join(base, "owned"), "security.capability", bytes.fromhex("010000020040000000000000"))
    os.mkdir(os.path.join(base, "dir"))
    os.chown(os.path.join(base, "dir"), 1234, 2345)


def scenarios():
    q = quote
    result = []

    def add(*args, **kwargs):
        result.append(Scenario(*args, **kwargs))

    def one(name, base="tmp"):
        return lambda r: q(p(r, base, name))

    # Point 15: hard links.
    add("H1", "remove one name of a file with three names", setup_hardlinks, lambda r: "remove " + q(p(r, "tmp", "a")))
    add("H2", "remove all names", setup_hardlinks, lambda r: "remove %s %s %s" % tuple(q(p(r, "tmp", n)) for n in "abc"))
    add("H3", "overwrite data through a name", setup_hardlinks, lambda r: "write %s \"replaced\"" % q(p(r, "tmp", "a")))
    add("H4", "edit a name", setup_hardlinks, lambda r: "replace \"shared\" \"edited\" in: " + q(p(r, "tmp", "b")))
    add("H5", "move a name into a directory", setup_hardlinks, lambda r: "move %s into: %s" % (q(p(r, "tmp", "a")), q(p(r, "tmp", "dir"))))
    add("H6", "move another file over a name", setup_hardlinks, lambda r: "move %s %s on_conflict: overwrite" % (q(p(r, "tmp", "other")), q(p(r, "tmp", "a"))))
    add("H7", "copy another file over a name", setup_hardlinks, lambda r: "copy %s %s on_conflict: overwrite" % (q(p(r, "tmp", "other")), q(p(r, "tmp", "a"))))
    add("H8", "copy a name to a new path", setup_hardlinks, lambda r: "copy %s %s" % (q(p(r, "tmp", "a")), q(p(r, "tmp", "dir", "copy"))))
    add("H9", "change the mode of a name", setup_hardlinks, lambda r: "attributes %s mode: \"0600\"" % q(p(r, "tmp", "c")))
    # Point 16: metadata.
    add("M1", "remove a file with xattr, ACL and times", setup_metadata, lambda r: "remove " + q(p(r, "tmp", "f")))
    add("M2", "overwrite a file with xattr, ACL and times", setup_metadata, lambda r: "write %s \"new\"" % q(p(r, "tmp", "f")))
    add("M3", "move a file over a file with xattr", setup_metadata, lambda r: "move %s %s on_conflict: overwrite" % (q(p(r, "tmp", "g")), q(p(r, "tmp", "f"))))
    add("M4", "change mode, times and xattrs", setup_metadata, lambda r: "attributes %s mode: \"0600\" modified: \"2030-01-01T00:00:00Z\" xattrs: {\"user.alpha\": \"two\", \"user.gamma\": \"3\"}" % q(p(r, "tmp", "f")))
    add("M5", "edit a file with xattr", setup_metadata, lambda r: "replace \"metadata\" \"edited\" in: " + q(p(r, "tmp", "f")))
    add("M6", "move a file into a directory", setup_metadata, lambda r: "move %s into: %s" % (q(p(r, "tmp", "f")), q(p(r, "tmp", "dir"))))
    add("M7", "copy a file with xattr over another", setup_metadata, lambda r: "copy %s %s on_conflict: overwrite" % (q(p(r, "tmp", "f")), q(p(r, "tmp", "g"))))
    # Point 17: special files.
    add("S1", "remove a fifo", setup_special, lambda r: "remove " + q(p(r, "tmp", "fifo")))
    add("S2", "remove a socket", setup_special, lambda r: "remove " + q(p(r, "tmp", "sock")))
    add("S3", "move a fifo into a directory", setup_special, lambda r: "move %s into: %s" % (q(p(r, "tmp", "fifo")), q(p(r, "tmp", "dir"))))
    add("S4", "move a socket into a directory", setup_special, lambda r: "move %s into: %s" % (q(p(r, "tmp", "sock")), q(p(r, "tmp", "dir"))))
    add("S5", "move a file over a fifo", setup_special, lambda r: "move %s %s on_conflict: overwrite" % (q(p(r, "tmp", "plain")), q(p(r, "tmp", "fifo"))))
    add("S6", "move a fifo over a file", setup_special, lambda r: "move %s %s on_conflict: overwrite" % (q(p(r, "tmp", "fifo")), q(p(r, "tmp", "plain"))))
    add("S8", "remove all special files", setup_special, lambda r: "remove %s %s %s" % tuple(q(p(r, "tmp", n)) for n in ("fifo", "sock", "fifo2")))
    # Point 18: sparse files.
    add("L1", "remove a sparse file", setup_sparse, lambda r: "remove " + q(p(r, "tmp", "sparse")))
    add("L2", "overwrite a sparse file", setup_sparse, lambda r: "write %s \"small\"" % q(p(r, "tmp", "sparse")))
    add("L3", "move a sparse file over a dense file", setup_sparse, lambda r: "move %s %s on_conflict: overwrite" % (q(p(r, "tmp", "sparse")), q(p(r, "tmp", "dense"))))
    add("L4", "copy a sparse file", setup_sparse, lambda r: "copy %s %s" % (q(p(r, "tmp", "sparse")), q(p(r, "tmp", "sparse-copy"))))
    # Point 23: trees with symbolic links.
    add("T1", "remove a tree with symbolic links", setup_tree, lambda r: "remove " + q(p(r, "tmp", "tree")))
    add("T2", "copy a tree with symbolic links within a volume", setup_tree, lambda r: "copy %s %s" % (q(p(r, "tmp", "tree")), q(p(r, "tmp", "tree-copy"))))
    add("T3", "move a tree with symbolic links within a volume", setup_tree, lambda r: "move %s %s" % (q(p(r, "tmp", "tree")), q(p(r, "tmp", "tree-moved"))))
    add("T4", "copy a tree with symbolic links across volumes", setup_tree, lambda r: "copy %s %s" % (q(p(r, "tmp", "tree")), q(p(r, "alt", "dest", "tree"))), volumes=("alt",))
    add("T5", "move a tree with symbolic links across volumes", setup_tree, lambda r: "move %s %s" % (q(p(r, "tmp", "tree")), q(p(r, "alt", "dest", "tree"))), volumes=("alt",))
    # Point 17 and 19: devices and foreign owners; run with --root in a disposable machine.
    add("D1", "remove device nodes", setup_devices, lambda r: "remove %s %s" % (q(p(r, "tmp", "chr")), q(p(r, "tmp", "blk"))), needs_root=True)
    add("D2", "move a device node into a directory", setup_devices, lambda r: "move %s into: %s" % (q(p(r, "tmp", "chr")), q(p(r, "tmp", "dir"))), needs_root=True)
    add("D3", "move a file over a device node", setup_devices, lambda r: "move %s %s on_conflict: overwrite" % (q(p(r, "tmp", "plain")), q(p(r, "tmp", "chr"))), needs_root=True)
    add("D4", "move a device node over a file", setup_devices, lambda r: "move %s %s on_conflict: overwrite" % (q(p(r, "tmp", "blk")), q(p(r, "tmp", "plain"))), needs_root=True)
    add("O1", "remove files of another account", setup_foreign, lambda r: "remove %s %s" % (q(p(r, "tmp", "owned")), q(p(r, "tmp", "secret"))), needs_root=True)
    add("O2", "overwrite files of another account", setup_foreign, lambda r: "write %s \"new\"" % q(p(r, "tmp", "owned")), needs_root=True)
    add("O3", "change mode and account of a foreign file", setup_foreign, lambda r: "attributes %s mode: \"0600\" owner: \"0\" group: \"0\"" % q(p(r, "tmp", "owned")), needs_root=True)
    add("O4", "move a foreign file into a directory", setup_foreign, lambda r: "move %s into: %s" % (q(p(r, "tmp", "owned")), q(p(r, "tmp", "dir"))), needs_root=True)
    add("O5", "remove a directory of another account", setup_foreign, lambda r: "remove " + q(p(r, "tmp", "dir")), needs_root=True)
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("nurt")
    parser.add_argument("--results")
    parser.add_argument("--volume", action="append", default=[])
    parser.add_argument("--only", default="")
    parser.add_argument("--root", action="store_true")
    parser.add_argument("--base", default=DEFAULT_BASE, help="directory of the volume of the scenarios")
    args = parser.parse_args()
    volumes = {"tmp": args.base}
    for item in args.volume:
        name, _, directory = item.partition("=")
        volumes[name] = directory
    for directory in volumes.values():
        os.makedirs(directory, exist_ok=True)
    workdir = tempfile.mkdtemp(prefix="nurt-undo-files-", dir=volumes["tmp"])
    wanted = {item for item in args.only.split(",") if item}
    lines = []
    failed = 0
    for scenario in scenarios():
        if wanted and scenario.ident not in wanted:
            continue
        if scenario.needs_root and not args.root:
            status, detail = "SKIP", "needs --root"
        elif any(name not in volumes for name in scenario.volumes):
            status, detail = "SKIP", "needs volume " + ",".join(scenario.volumes)
        else:
            try:
                ok, detail = execute(scenario, args.nurt, volumes, workdir)
            except Exception as error:  # report every failure of a scenario
                ok, detail = False, "exception: %r" % (error,)
            status = "PASS" if ok else "FAIL"
            failed += 0 if ok else 1
        line = "%s\t%s\t%s: %s" % (scenario.ident, status, scenario.title, detail)
        print(line, flush=True)
        lines.append(line)
    shutil.rmtree(workdir, ignore_errors=True)
    if args.results:
        os.makedirs(args.results, exist_ok=True)
        with open(os.path.join(args.results, "undo_files.tsv"), "w", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
