#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/measure_cycle.py
# Responsibility:   Measures the time and the disk use of the compile, test and release build steps of the development cycle.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Measure the time and the disk use of the steps of the development cycle.

The script runs the steps below in this order, one after another, and writes one
tab-separated line per measurement to the result file: the step, the seconds,
the size of the shared build directory in MiB after the step, the free space of
the file system of that directory in MiB after the step, and a note.

  compile            cargo build --workspace --all-targets --locked; the note is
                     "cold" when the build directory did not exist or was empty
                     at the start of the script, otherwise "warm"
  compile-unchanged  the same command again, with no change in the sources
  compile-one-file   the same command after the modification time of one source
                     file (--touch) was set to now
  tests              cargo nextest run --workspace --locked --no-fail-fast
  doctests           cargo test --workspace --doc --locked
  release-build      tools/release/build-release.sh without signing; one line
                     per target (build and pack of that target) and one line
                     for the whole run; the note of a target line lists the
                     size of the archives of that target

The release build writes to a temporary directory under $TMPDIR, which the
script removes before it exits, also after an error or an interrupt. The build
directory is the one that the cargo configuration of the project names; the
script does not set CARGO_TARGET_DIR.

Usage:

  measure_cycle.py [--out FILE] [--steps LIST] [--touch FILE] [--version V]

  --out      result file; default: standard output only
  --steps    comma-separated steps; default: all
  --touch    source file of the step compile-one-file;
             default crates/nurt-cli/src/main.rs
  --version  version that the release build is given; default: the version of Cargo.toml

The exit code is 0 when every step succeeded, 1 when a step failed and 2 on a
usage error.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

STEPS = ("compile", "compile-unchanged", "compile-one-file", "tests", "doctests", "release-build")
ROOT = Path(__file__).resolve().parents[2]
MIB = 1024 * 1024


class UsageError(Exception):
    """An invalid command line."""


def workspace_version():
    """Return the version of the workspace from Cargo.toml."""
    match = re.search(r'(?ms)^\[workspace\.package\].*?^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    return match.group(1) if match else "0.0.0"


def parse_arguments(argv):
    """Return (out, steps, touch, version) of the command line."""
    out = None
    steps = list(STEPS)
    touch = "crates/nurt-cli/src/main.rs"
    version = workspace_version()
    index = 0
    while index < len(argv):
        name = argv[index]
        if name in ("-h", "--help"):
            raise UsageError("")
        if name not in ("--out", "--steps", "--touch", "--version") or index + 1 >= len(argv):
            raise UsageError(f"unknown or incomplete option: {name}")
        value = argv[index + 1]
        index += 2
        if name == "--out":
            out = Path(value)
        elif name == "--steps":
            steps = [step for step in value.split(",") if step]
            unknown = [step for step in steps if step not in STEPS]
            if unknown:
                raise UsageError(f"unknown step: {', '.join(unknown)}")
        elif name == "--touch":
            touch = value
        else:
            version = value
    return out, steps, touch, version


def target_directory():
    """Return the build directory that the cargo configuration names."""
    result = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    return Path(json.loads(result.stdout)["target_directory"])


def directory_mebibytes(path):
    """Return the size of a directory in MiB, 0 when it does not exist."""
    if not path.exists():
        return 0
    result = subprocess.run(["du", "-sb", str(path)], capture_output=True, text=True, check=False)
    return int(result.stdout.split()[0]) // MIB if result.stdout else 0


def free_mebibytes(path):
    """Return the free space of the file system of a path in MiB."""
    existing = path
    while not existing.exists():
        existing = existing.parent
    return shutil.disk_usage(existing).free // MIB


class Recorder:
    """Writes the measurements to the result file and to standard output."""

    def __init__(self, out, build_dir):
        """Remember the result file and the build directory, and write the header line of the result file."""
        self.out = out
        self.build_dir = build_dir
        if out is not None:
            out.write_text("step\tseconds\tbuild_dir_mib\tfree_mib\tnote\n", encoding="utf-8")

    def add(self, step, seconds, note=""):
        """Record one measurement: print it and append it to the result file when there is one."""
        line = "\t".join([
            step, f"{seconds:.1f}",
            str(directory_mebibytes(self.build_dir)), str(free_mebibytes(self.build_dir)), note,
        ])
        print(line, flush=True)
        if self.out is not None:
            with self.out.open("a", encoding="utf-8") as handle:
                handle.write(line + "\n")


def run_timed(command, log_path):
    """Run a command with its output in a file; return (seconds, exit code)."""
    started = time.monotonic()
    with log_path.open("w", encoding="utf-8") as log:
        code = subprocess.run(command, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, check=False).returncode
    return time.monotonic() - started, code


def failure_tail(log_path, lines=15):
    """Return the last lines of a log."""
    text = log_path.read_text(encoding="utf-8", errors="replace").splitlines()
    return "\n".join(text[-lines:])


def timed_step(recorder, step, command, workdir, note=""):
    """Run one cargo step, record it and return True when it succeeded."""
    log_path = workdir / f"{step}.log"
    seconds, code = run_timed(command, log_path)
    waited = "Blocking waiting for file lock" in log_path.read_text(encoding="utf-8", errors="replace")
    suffix = "; waited for the build directory lock" if waited else ""
    if code != 0:
        recorder.add(step, seconds, f"FAIL exit {code}{suffix}")
        print(failure_tail(log_path), file=sys.stderr)
        return False
    recorder.add(step, seconds, note + suffix)
    return True


def release_build(recorder, workdir, version):
    """Run the release build and record the time of every target."""
    output = workdir / "release-output"
    log_path = workdir / "release-build.log"
    started = time.monotonic()
    marks = []
    command = ["bash", "tools/release/build-release.sh", version, str(output), "--no-setup"]
    with log_path.open("w", encoding="utf-8") as log, subprocess.Popen(
        command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    ) as process:
        for line in process.stdout:
            log.write(line)
            marks.append((time.monotonic(), line.rstrip("\n")))
        code = process.wait()
    total = time.monotonic() - started
    pattern = re.compile(r"^\[build-release\] (build|pack) (\S+)$")
    begun = {}
    for moment, line in marks:
        match = pattern.match(line)
        if not match:
            continue
        kind, target = match.groups()
        if kind == "build":
            begun[target] = moment
        elif target in begun:
            sizes = sorted(output.glob(f"*{target}*"))
            note = ", ".join(f"{item.name} {item.stat().st_size // MIB} MiB" for item in sizes)
            recorder.add(f"release-build:{target}", moment - begun[target], note)
    if code != 0:
        recorder.add("release-build", total, f"FAIL exit {code}")
        print(failure_tail(log_path), file=sys.stderr)
        return False
    recorder.add("release-build", total, "all targets, checksums, no setup wizard, unsigned")
    return True


def main(argv):
    """Run the selected steps and return the exit code of the script."""
    try:
        out, steps, touch, version = parse_arguments(argv[1:])
    except UsageError as error:
        if str(error):
            print(f"measure_cycle.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The exit code")[0].rstrip(), file=sys.stderr)
        return 2
    build_dir = target_directory()
    cold = not build_dir.exists() or not any(build_dir.iterdir())
    base = os.environ.get("TMPDIR") or tempfile.gettempdir()
    workdir = Path(tempfile.mkdtemp(prefix="nurt-measure-cycle-", dir=base))
    recorder = Recorder(out, build_dir)
    compile_command = ["cargo", "build", "--workspace", "--all-targets", "--locked"]
    ok = True
    try:
        recorder.add("start", 0.0, "build directory empty" if cold else "build directory warm")
        for step in steps:
            if not ok:
                break
            if step == "compile":
                ok = timed_step(recorder, step, compile_command, workdir, "cold" if cold else "warm")
            elif step == "compile-unchanged":
                ok = timed_step(recorder, step, compile_command, workdir)
            elif step == "compile-one-file":
                path = ROOT / touch
                path.touch()
                ok = timed_step(recorder, step, compile_command, workdir, f"touched {touch}")
            elif step == "tests":
                ok = timed_step(recorder, step, ["cargo", "nextest", "run", "--workspace", "--locked", "--no-fail-fast"], workdir)
            elif step == "doctests":
                ok = timed_step(recorder, step, ["cargo", "test", "--workspace", "--doc", "--locked"], workdir)
            else:
                ok = release_build(recorder, workdir, version)
    finally:
        shutil.rmtree(workdir, ignore_errors=True)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
