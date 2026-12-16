#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/spec_runner.py
# Responsibility:   Runs the Oils spec tests against bash, dash and the Nurt interpreters and writes the conformance report.
# Dependencies:     python3 (standard library only)
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Runs the Oils spec tests against bash, dash and the Nurt interpreters.

The spec files of the Oils project (``spec/*.test.sh``, license Apache-2.0) hold
test cases of the form::

    #### description
    shell code
    ## stdout: expected text
    ## OK dash status: 2

Every case is fed to the standard input of a shell, the way the Oils runner does
it. The expectations of a case apply to the shell by its label: ``bash`` for
bash and ``nurt bash``, ``dash`` for dash and ``nurt sh``. A qualified line
(``OK``, ``BUG``, ``N-I``) replaces the general expectation for the shells it
names.

For each Nurt dialect the report states

* the share of cases whose stdout, stderr and status match the expectation,
* the same share restricted to the cases that the reference shell (bash for
  ``nurt bash``, dash for ``nurt sh``) passes,
* the share of cases whose stdout and status equal those of the reference shell.

Exit status: 0 when the run completed and the pass rates reach ``--fail-under``,
1 when a rate is below it, 2 on a usage or setup error.
"""

import argparse
import concurrent.futures
import contextlib
import json
import os
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field

KEY_VALUE = re.compile(
    r"""
    \#\#\s+
    (?:(OK(?:-\d)?|BUG(?:-\d)?|N-I)\s+([\w+/]+)\s+)?
    ([\w\-]+)
    :
    \s*(.*)
    """,
    re.VERBOSE,
)
END_MULTILINE = re.compile(r"\#\#\s+END")
MULTILINE_KEYS = ("STDOUT", "STDERR")
FILE_METADATA = (
    "our_shell",
    "compare_shells",
    "suite",
    "tags",
    "oils_failures_allowed",
    "oils_cpp_failures_allowed",
    "legacy_tmp_dir",
)
SKIPPED_PREFIXES = ("ysh-", "tea-", "hay", "oil-", "oils-", "nix-")
DEFAULT_TIMEOUT = 10.0
OUTPUT_LIMIT = 1 << 20


@dataclass
class Case:
    """One test case of a spec file."""

    file: str
    line: int
    description: str
    code: str
    general: dict = field(default_factory=dict)
    by_shell: dict = field(default_factory=dict)


@dataclass
class Shell:
    """A shell under test: the label of its expectations and its command line."""

    name: str
    label: str
    argv: list
    wrapper: str = ""


@dataclass
class Outcome:
    """The observed behaviour of one shell on one case."""

    stdout: bytes
    stderr: bytes
    status: int
    timed_out: bool = False


class SpecError(Exception):
    """A spec file that this runner cannot parse."""


def classify(line, raw):
    """Returns the kind and the payload of a line of a spec file.

    ``raw`` keeps blank lines, which are significant inside expected output.
    """
    if not line:
        return "eof", None
    if not raw and not line.strip():
        return "skip", None
    if line.startswith("####"):
        return "case", line[4:].strip()
    match = KEY_VALUE.match(line)
    if match:
        qualifier, shells, name, value = match.groups()
        if name in ("stdout", "stderr"):
            value += "\n"
        kind = "multiline" if name in MULTILINE_KEYS else "key"
        return kind, (qualifier, shells, name, value)
    if END_MULTILINE.match(line):
        return "end", None
    if line.startswith("##"):
        raise SpecError("invalid metadata line %r" % line)
    if line.lstrip().startswith("#"):
        return "skip", None
    return "plain", line


class Tokens:
    """A cursor over the lines of a spec file."""

    def __init__(self, lines):
        """Creates the cursor positioned on the first line of the spec."""
        self.lines = lines
        self.index = 0
        self.number = 0
        self.current = None
        self.advance(False)

    def advance(self, raw):
        """Moves to the next significant line; ``raw`` keeps blank lines."""
        while True:
            line = self.lines[self.index] if self.index < len(self.lines) else ""
            self.index += 1
            self.number += 1
            token = classify(line, raw)
            if token[0] != "skip":
                self.current = (self.number,) + token
                return


def add_metadata(case, qualifier, shells, name, value):
    """Stores a key of a case, general or for the listed shells."""
    if not qualifier:
        case.general[name] = value
        return
    for shell in shells.split("/"):
        entry = case.by_shell.setdefault(shell, {})
        entry[name] = value


def parse_key_values(tokens, case):
    """Reads the contiguous metadata lines that follow or precede the code."""
    while True:
        _, kind, payload = tokens.current
        if kind == "multiline":
            qualifier, shells, name, _ = payload
            lines = []
            while True:
                tokens.advance(True)
                _, inner, text = tokens.current
                if inner != "plain":
                    break
                lines.append(text)
            add_metadata(case, qualifier, shells, name.lower(), "".join(lines))
            if tokens.current[1] == "end":
                tokens.advance(False)
        elif kind == "key":
            qualifier, shells, name, value = payload
            add_metadata(case, qualifier, shells, name, value)
            tokens.advance(False)
        else:
            return


def parse_case(tokens, path):
    """Reads one case; returns ``None`` at the end of the file."""
    number, kind, payload = tokens.current
    if kind == "eof":
        return None
    if kind != "case":
        raise SpecError("%s:%d: expected a case, got %r" % (path, number, payload))
    case = Case(os.path.basename(path), number, payload, "")
    tokens.advance(False)
    parse_key_values(tokens, case)
    if "code" in case.general:
        case.code = case.general.pop("code")
        return case
    code = []
    while tokens.current[1] == "plain":
        code.append(tokens.current[2])
        tokens.advance(True)
    case.code = "".join(code)
    parse_key_values(tokens, case)
    return case


def parse_file(path):
    """Parses a spec file; returns its metadata and its cases."""
    with open(path, encoding="utf-8", errors="surrogateescape", newline="") as handle:
        lines = handle.read().splitlines(keepends=True)
    tokens = Tokens(lines)
    metadata = {}
    while tokens.current[1] == "key":
        _, _, name, value = tokens.current[2]
        if name in FILE_METADATA:
            metadata[name] = value
        tokens.advance(False)
    cases = []
    while True:
        case = parse_case(tokens, path)
        if case is None:
            break
        cases.append(case)
    return metadata, cases


def expected_value(entry, key):
    """Returns the expected value of ``key`` (``stdout``, ``stderr`` or ``status``)."""
    if key + "-json" in entry:
        return json.loads(entry[key + "-json"])
    if key in entry:
        return int(entry[key]) if key == "status" else entry[key]
    return None


def check(case, label, outcome):
    """Returns the list of mismatches of the outcome against the expectations."""
    problems = []
    specific = case.by_shell.get(label, {})
    for key, actual in (
        ("stdout", outcome.stdout.decode("utf-8", "surrogateescape")),
        ("stderr", outcome.stderr.decode("utf-8", "surrogateescape")),
        ("status", outcome.status),
    ):
        expected = expected_value(specific, key)
        if expected is None:
            expected = expected_value(case.general, key)
        if expected is None and key == "status":
            expected = 0
        if expected is not None and expected != actual:
            problems.append(key)
    if b"Traceback (most recent" in outcome.stderr:
        problems.append("traceback")
    return problems


def prepare_helpers(oils, work):
    """Copies spec/bin with python3 shebangs; returns the directory."""
    source = os.path.join(oils, "spec", "bin")
    target = os.path.join(work, "bin")
    os.makedirs(target)
    for name in os.listdir(source):
        with open(os.path.join(source, name), "rb") as source_file:
            data = source_file.read()
        data = data.replace(b"#!/usr/bin/env python2", b"#!/usr/bin/env python3")
        path = os.path.join(target, name)
        with open(path, "wb") as handle:
            handle.write(data)
        os.chmod(path, os.stat(path).st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return target


def write_wrapper(work, name, argv):
    """Writes an executable wrapper that starts ``argv``; returns its path."""
    directory = os.path.join(work, "wrap")
    os.makedirs(directory, exist_ok=True)
    path = os.path.join(directory, name)
    quoted = " ".join("'%s'" % part.replace("'", "'\\''") for part in argv)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("#!/bin/sh\nexec %s \"$@\"\n" % quoted)
    os.chmod(path, 0o755)
    return path


def run_case(shell, case, oils, helpers, work, index, timeout):
    """Runs one case in a fresh directory and returns its outcome."""
    directory = os.path.join(work, "cases", "%s-%05d" % (shell.name, index))
    os.makedirs(directory)
    env = {
        "PATH": helpers + ":/usr/local/bin:/usr/bin:/bin",
        "TMP": directory,
        "SH": shell.wrapper,
        "REPO_ROOT": oils,
        "HOME": directory,
    }
    with subprocess.Popen(
        shell.argv,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        cwd=directory,
        env=env,
        start_new_session=True,
    ) as process:
        try:
            stdout, stderr = process.communicate(case.code.encode("utf-8", "surrogateescape"), timeout)
            outcome = Outcome(stdout[:OUTPUT_LIMIT], stderr[:OUTPUT_LIMIT], process.returncode)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            stdout, stderr = process.communicate()
            outcome = Outcome(stdout[:OUTPUT_LIMIT], stderr[:OUTPUT_LIMIT], -9, True)
        except BrokenPipeError:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait()
            outcome = Outcome(b"", b"", process.returncode)
        with contextlib.suppress(OSError):
            os.killpg(process.pid, signal.SIGKILL)
    shutil.rmtree(directory, ignore_errors=True)
    return outcome


def selected_files(oils, patterns):
    """Returns the spec files to run: all of the shell suite, or those that match."""
    directory = os.path.join(oils, "spec")
    names = sorted(name for name in os.listdir(directory) if name.endswith(".test.sh"))
    if patterns:
        names = [name for name in names if any(re.search(pattern, name) for pattern in patterns)]
    else:
        names = [name for name in names if not name.startswith(SKIPPED_PREFIXES)]
    return [os.path.join(directory, name) for name in names]


def percent(part, whole):
    """Returns ``part`` as a percentage of ``whole``, with one decimal."""
    return 0.0 if whole == 0 else round(100.0 * part / whole, 1)


def run_all(args):
    """Runs the selected files; returns the per-shell, per-file results."""
    work = tempfile.mkdtemp(prefix="nurt-spec-")
    helpers = prepare_helpers(args.oils, work)
    shells = []
    for name, label, argv in (
        ("bash", "bash", [args.bash]),
        ("dash", "dash", [args.dash]),
        ("nurt-bash", "bash", [args.nurt, "bash"]),
        ("nurt-sh", "dash", [args.nurt, "sh"]),
    ):
        wrapper = argv[0] if len(argv) == 1 else write_wrapper(work, name, argv)
        shells.append(Shell(name, label, argv, wrapper))
    results = {}
    try:
        for path in selected_files(args.oils, args.files):
            metadata, cases = parse_file(path)
            compared = metadata.get("compare_shells", "").split()
            applicable = [shell for shell in shells if not compared or shell.label in compared]
            results[os.path.basename(path)] = run_file(args, applicable, cases, helpers, work)
            sys.stderr.write("%s: %d cases\n" % (os.path.basename(path), len(cases)))
    finally:
        shutil.rmtree(work, ignore_errors=True)
    return results


def run_file(args, shells, cases, helpers, work):
    """Runs the cases of one file in every shell; returns the case records."""
    records = [{"line": case.line, "description": case.description, "shells": {}} for case in cases]
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        jobs = {}
        for position, case in enumerate(cases):
            for shell in shells:
                unique = case.line * 8 + shells.index(shell)
                future = pool.submit(
                    run_case, shell, case, args.oils, helpers, work, unique, args.timeout
                )
                jobs[future] = (position, shell)
        for future in concurrent.futures.as_completed(jobs):
            position, shell = jobs[future]
            outcome = future.result()
            case = cases[position]
            records[position]["shells"][shell.name] = {
                "problems": check(case, shell.label, outcome),
                "timed_out": outcome.timed_out,
                "stdout": outcome.stdout.decode("utf-8", "replace")[:4000],
                "status": outcome.status,
            }
    return records


def summarize(results):
    """Computes the totals of each Nurt dialect over all files."""
    summary = {}
    for name, reference in (("nurt-bash", "bash"), ("nurt-sh", "dash")):
        total = passed = ref_passed = both = parity = timeouts = 0
        per_file = {}
        for file, records in results.items():
            counts = [0, 0, 0, 0]
            for record in records:
                if name not in record["shells"] or reference not in record["shells"]:
                    continue
                mine = record["shells"][name]
                ref = record["shells"][reference]
                counts[0] += 1
                ok = not mine["problems"]
                ref_ok = not ref["problems"]
                same = mine["stdout"] == ref["stdout"] and mine["status"] == ref["status"]
                counts[1] += ok
                counts[2] += ok and ref_ok
                counts[3] += ref_ok
                total += 1
                passed += ok
                ref_passed += ref_ok
                both += ok and ref_ok
                parity += same
                timeouts += mine["timed_out"]
            if counts[0]:
                per_file[file] = counts
        summary[name] = {
            "reference": reference,
            "cases": total,
            "passed": passed,
            "reference_passed": ref_passed,
            "passed_where_reference_passes": both,
            "same_as_reference": parity,
            "timeouts": timeouts,
            "per_file": per_file,
        }
    return summary


REPORT_HEADER = """<!--
Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
https://github.com/DanacoOfficial | support@danaco-group.pl

Module:           tests/shcompat/REPORT.md
Responsibility:   Conformance report of the sh and bash interpreter against the Oils spec tests.
Dependencies:     tools/shcompat/spec_runner.py
Author:           Danaco Official
Version:          0.1.11, 2026-12-03
License:          see the LICENSE file or https://www.danaco-group.pl
-->
"""


def package_version(name):
    """Returns the installed version of a Debian package, or ``unknown``."""
    try:
        done = subprocess.run(
            ["dpkg-query", "-W", "-f=${Version}", name],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired):
        return "unknown"
    return done.stdout.strip() or "unknown"


def write_report(path, summary, args):
    """Writes the conformance report as Markdown."""
    lines = [
        REPORT_HEADER,
        "# Conformance of nurt-shcompat",
        "",
        "The report compares the interpreter with the spec tests of the Oils project "
        "(Apache-2.0), revision `%s`, and with the shells of the system." % args.revision,
        "A case passes when stdout, stderr and the exit status equal the expectation of the spec file "
        "for the shell label: `bash` for `nurt bash`, `dash` for `nurt sh`. "
        "A file counts for a shell only when its `compare_shells` line names the label of that shell.",
        "",
        "## Reference shells",
        "",
        "| Shell | Version | Cases | Pass | Pass rate |",
        "| --- | --- | ---: | ---: | ---: |",
    ]
    for _name, data in summary.items():
        reference = data["reference"]
        lines.append(
            "| `%s` | %s | %d | %d | %s%% |"
            % (
                reference,
                package_version(reference),
                data["cases"],
                data["reference_passed"],
                percent(data["reference_passed"], data["cases"]),
            )
        )
    lines += [
        "",
        "## Interpreter",
        "",
        "| Interpreter | Cases | Pass | Pass rate | Pass rate where the reference passes | Same output as the reference | Timeouts |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, data in summary.items():
        lines.append(
            "| `%s` | %d | %d | %s%% | %s%% | %s%% | %d |"
            % (
                name.replace("-", " "),
                data["cases"],
                data["passed"],
                percent(data["passed"], data["cases"]),
                percent(data["passed_where_reference_passes"], data["reference_passed"]),
                percent(data["same_as_reference"], data["cases"]),
                data["timeouts"],
            )
        )
    lines.append("")
    for name, data in summary.items():
        lines += [
            "## Files, `%s`" % name.replace("-", " "),
            "",
            "| File | Cases | Pass | Pass rate | Reference passes |",
            "| --- | ---: | ---: | ---: | ---: |",
        ]
        for file, counts in data["per_file"].items():
            lines.append(
                "| `%s` | %d | %d | %s%% | %d |"
                % (file, counts[0], counts[1], percent(counts[1], counts[0]), counts[3])
            )
        lines.append("")
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines))

def main(argv):
    """Entry point."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--oils", required=True, help="tree unpacked by fetch-oils.sh")
    parser.add_argument("--revision", default="d114978ca467143f171a835cbcbe8ab6ccc009a7")
    parser.add_argument("--nurt", required=True, help="path of the nurt binary")
    parser.add_argument("--bash", default=shutil.which("bash") or "/bin/bash")
    parser.add_argument("--dash", default=shutil.which("dash") or "/bin/dash")
    parser.add_argument("--report", required=True, help="Markdown report to write")
    parser.add_argument("--json", help="file for the per-case results")
    parser.add_argument("--files", action="append", help="regular expression for spec file names")
    parser.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 1))
    parser.add_argument("--timeout", type=float, default=DEFAULT_TIMEOUT)
    parser.add_argument("--fail-under", type=float, default=0.0, help="lowest accepted pass rate")
    args = parser.parse_args(argv)
    if not os.path.isdir(os.path.join(args.oils, "spec")):
        sys.stderr.write("spec_runner: %s has no spec directory\n" % args.oils)
        return 2
    results = run_all(args)
    summary = summarize(results)
    write_report(args.report, summary, args)
    if args.json:
        with open(args.json, "w", encoding="utf-8") as handle:
            json.dump(results, handle)
    worst = min(percent(d["passed"], d["cases"]) for d in summary.values())
    return 0 if worst >= args.fail_under else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
