#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/conformance.py
# Responsibility:   Builds the conformance corpus of nurt-shcompat from real bash and dash and compares the Nurt interpreter with it.
# Dependencies:     python3 (standard library only), /usr/bin/bash, /usr/bin/dash (optional)
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Builds and checks the conformance corpus of the bash and sh interpreter.

The cases are written once, in bundle files ``tools/shcompat/cases/<module>.cases``::

    === case_name dialect=bash mode=file stderr=check
    script line 1
    script line 2
    --- stdin
    text fed to the standard input

A header line starts with ``===`` and holds the case name and the options:

* ``dialect``  ``bash`` (reference: /usr/bin/bash) or ``sh`` (reference: dash,
  or ``bash --posix`` when dash is missing); default ``bash``
* ``mode``     ``file`` runs ``<shell> case.sh`` in a fresh directory, ``c`` runs
  ``<shell> -c <text>``; default ``file``
* ``stderr``   ``check`` compares the standard error, ``ignore`` does not;
  default ``check`` for bash and ``ignore`` for sh
* ``args``     arguments after the script name, separated by ``,``
* ``flags``    options of the shell before the script, separated by ``,``
  (for example ``-e,-u``); ``mode=stdin`` feeds the script on the standard
  input of ``<shell> -s``

Sub-commands:

* ``generate``  runs every case with the reference shell (twice, to reject
  nondeterministic cases) and writes ``tests/corpus/<module>/<name>.*``
  (``.sh``, ``.opts``, ``.stdout``, ``.stderr``, ``.status``)
* ``compare``   runs the stored cases with a built ``shell`` example program
  and prints the differences (the integration test does the same check)

Exit status: 0 success, 1 differences or nondeterministic cases, 2 usage error.
"""

import argparse
import concurrent.futures
import os
import shutil
import signal
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUNDLES = os.path.join(ROOT, "tools", "shcompat", "cases")
CORPUS = os.path.join(ROOT, "crates", "nurt-shcompat", "tests", "corpus")
TIMEOUT = 20.0
PATH_VALUE = "/usr/local/bin:/usr/bin:/bin"
PLACEHOLDER = "/TMP"


@dataclass
class Case:
    """One conformance case: a script and the options of its run."""

    module: str
    name: str
    script: str
    stdin: str = ""
    options: dict = field(default_factory=dict)

    @property
    def dialect(self):
        """Dialect of the case: ``bash`` or ``sh``."""
        return self.options.get("dialect", "bash")

    @property
    def mode(self):
        """Run mode of the case: ``file`` or ``c``."""
        return self.options.get("mode", "file")

    @property
    def stderr_checked(self):
        """Whether the standard error takes part in the comparison."""
        default = "check" if self.dialect == "bash" else "ignore"
        return self.options.get("stderr", default) == "check"

    @property
    def flags(self):
        """Options of the shell that come before the script."""
        text = self.options.get("flags", "")
        return [part for part in text.split(",") if part] if text else []

    @property
    def arguments(self):
        """Arguments passed after the script name."""
        text = self.options.get("args", "")
        return [part for part in text.split(",") if part] if text else []


def parse_bundle(module, text):
    """Splits the text of a bundle into cases."""
    cases = []
    current = None
    body = []
    stdin = None

    def finish():
        """Completes the current case with the collected script and standard input and appends it to the list."""
        if current is None:
            return
        script = "\n".join(body) + "\n" if body else ""
        current.script = script
        current.stdin = "\n".join(stdin) + "\n" if stdin else ""
        cases.append(current)

    for line in text.split("\n"):
        if line.startswith("=== "):
            finish()
            fields = line[4:].split()
            options = {}
            for item in fields[1:]:
                if "=" in item:
                    key, value = item.split("=", 1)
                    options[key] = value
            current = Case(module, fields[0], "", "", options)
            body = []
            stdin = None
        elif line == "--- stdin" and current is not None:
            stdin = []
        elif current is not None:
            (stdin if stdin is not None else body).append(line)
    finish()
    for case in cases:
        while case.script.endswith("\n\n"):
            case.script = case.script[:-1]
    return cases


def load_bundles(only_module=None):
    """Reads every bundle of the cases directory."""
    cases = []
    for name in sorted(os.listdir(BUNDLES)):
        if not name.endswith(".cases"):
            continue
        module = name[: -len(".cases")]
        if only_module and module != only_module:
            continue
        with open(os.path.join(BUNDLES, name), encoding="utf-8") as handle:
            cases.extend(parse_bundle(module, handle.read()))
    return cases


def read_option_file(path):
    """Reads a ``key=value`` options file."""
    options = {}
    if os.path.exists(path):
        with open(path, encoding="utf-8") as handle:
            for line in handle.read().split("\n"):
                if "=" in line:
                    key, value = line.split("=", 1)
                    options[key] = value
    return options


def load_corpus(only_module=None):
    """Reads the stored corpus: scripts, options and expected results."""
    cases = []
    if not os.path.isdir(CORPUS):
        return cases
    for module in sorted(os.listdir(CORPUS)):
        directory = os.path.join(CORPUS, module)
        if not os.path.isdir(directory) or (only_module and module != only_module):
            continue
        for entry in sorted(os.listdir(directory)):
            if not entry.endswith(".sh"):
                continue
            stem = entry[:-3]
            with open(os.path.join(directory, entry), encoding="utf-8") as handle:
                script = handle.read()
            case = Case(module, stem, script)
            case.options = read_option_file(os.path.join(directory, stem + ".opts"))
            stdin_path = os.path.join(directory, stem + ".stdin")
            if os.path.exists(stdin_path):
                with open(stdin_path, encoding="utf-8") as handle:
                    case.stdin = handle.read()
            cases.append(case)
    return cases


def reference_command(case):
    """Command line of the reference shell for a case."""
    if case.dialect == "sh":
        if os.path.exists("/usr/bin/dash"):
            return ["/usr/bin/dash"]
        return ["/usr/bin/bash", "--posix"]
    return ["/usr/bin/bash"]


def run_case(case, command, candidate=None):
    """Runs a case in a fresh directory; returns (stdout, stderr, status).

    ``candidate`` is the path of the example program of the interpreter under
    test; it is given for the interpreter and not for the reference shells.
    """
    directory = tempfile.mkdtemp(prefix="nurt-conf-")
    try:
        script_path = os.path.join(directory, "case.sh")
        with open(script_path, "w", encoding="utf-8") as handle:
            handle.write(case.script)
        stdin_text = case.stdin
        if case.mode == "c":
            arguments = command + case.flags + ["-c", case.script, "shell"] + case.arguments
        elif case.mode == "stdin":
            # The script comes on the standard input, before the text of the case.
            arguments = command + case.flags + ["-s"] + case.arguments
            stdin_text = case.script + case.stdin
        else:
            arguments = command + case.flags + ["case.sh"] + case.arguments
        path_value = PATH_VALUE
        if case.options.get("sut"):
            # The case starts shells by name: `bash`, `sh` and `rbash` found in
            # the directory `bin` are the reference shells here, and the
            # interpreter under test there.
            bin_directory = os.path.join(directory, "bin")
            os.makedirs(bin_directory)
            for name in ("bash", "rbash", "sh"):
                target = os.path.join(bin_directory, name)
                if candidate:
                    # The example program picks its shell from the name of the link.
                    os.symlink(candidate, target)
                elif name == "sh" and os.path.exists("/usr/bin/dash"):
                    os.symlink("/usr/bin/dash", target)
                else:
                    os.symlink("/usr/bin/bash", target)
            path_value = bin_directory + ":" + PATH_VALUE

        environment = {
            "PATH": path_value,
            "HOME": directory,
            "LC_ALL": "C",
            "TMPDIR": directory,
            # The key bindings do not depend on the init file of the machine.
            "INPUTRC": "/dev/null",
        }
        # The shell is started under its short name, as the interpreter under
        # test is, so that its messages and `$0` do not hold the path.
        executable = arguments[0]
        arguments = [os.path.basename(executable)] + arguments[1:]
        with subprocess.Popen(
            arguments,
            executable=executable,
            cwd=directory,
            env=environment,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        ) as process:
            try:
                out, err = process.communicate(stdin_text.encode("utf-8"), timeout=TIMEOUT)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                out, err = process.communicate()
                return out.decode("utf-8", "replace"), "TIMEOUT\n", 124
            status = process.returncode
        if status < 0:
            status = 128 - status
        return normalize(out, directory), normalize(err, directory), status
    finally:
        shutil.rmtree(directory, ignore_errors=True)


def normalize(data, directory):
    """Replaces the volatile temporary directory name in the output."""
    text = data.decode("utf-8", "replace")
    for name in {directory, os.path.realpath(directory)}:
        text = text.replace(name, PLACEHOLDER)
    return text


def write_text(path, text):
    """Writes a file only when its content changes."""
    if os.path.exists(path):
        with open(path, encoding="utf-8", newline="") as handle:
            if handle.read() == text:
                return
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write(text)


def generate(arguments):
    """Builds the corpus from the bundles with the reference shells."""
    cases = load_bundles(arguments.module)
    seen = set()
    for case in cases:
        key = (case.module, case.name)
        if key in seen:
            print(f"duplicate case {case.module}/{case.name}", file=sys.stderr)
            return 2
        seen.add(key)

    def reference(case):
        """Runs the case twice with the reference shell and returns both results."""
        command = reference_command(case)
        first = run_case(case, command)
        second = run_case(case, command)
        return case, first, second

    unstable = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(reference, cases))
    for case, first, second in results:
        if first != second:
            unstable.append(f"{case.module}/{case.name}")
            continue
        directory = os.path.join(CORPUS, case.module)
        os.makedirs(directory, exist_ok=True)
        stem = os.path.join(directory, case.name)
        write_text(stem + ".sh", case.script)
        options = "".join(f"{key}={value}\n" for key, value in sorted(case.options.items()))
        if options:
            write_text(stem + ".opts", options)
        elif os.path.exists(stem + ".opts"):
            os.remove(stem + ".opts")
        if case.stdin:
            write_text(stem + ".stdin", case.stdin)
        elif os.path.exists(stem + ".stdin"):
            os.remove(stem + ".stdin")
        write_text(stem + ".stdout", first[0])
        write_text(stem + ".stderr", first[1])
        write_text(stem + ".status", f"{first[2]}\n")
    if arguments.module:
        stale_scope = [arguments.module]
    else:
        stale_scope = [m for m in os.listdir(CORPUS) if os.path.isdir(os.path.join(CORPUS, m))]
    for module in stale_scope:
        directory = os.path.join(CORPUS, module)
        if not os.path.isdir(directory):
            continue
        wanted = {c.name for c in cases if c.module == module}
        for entry in os.listdir(directory):
            stem = entry.rsplit(".", 1)[0]
            if stem not in wanted:
                os.remove(os.path.join(directory, entry))
    print(f"generated {len(results) - len(unstable)} cases, {len(unstable)} nondeterministic")
    for name in unstable:
        print(f"  nondeterministic: {name}")
    return 1 if unstable else 0


def expected(case):
    """Reads the stored expectation of a case."""
    stem = os.path.join(CORPUS, case.module, case.name)
    values = []
    for suffix in (".stdout", ".stderr", ".status"):
        # `newline=""` keeps the carriage returns that the reference shell wrote.
        with open(stem + suffix, encoding="utf-8", newline="") as handle:
            values.append(handle.read())
    return values[0], values[1], int(values[2].strip())


def compare(arguments):
    """Runs the stored corpus with a Nurt shell example and reports differences."""
    cases = load_corpus(arguments.module)
    if arguments.case:
        wanted = set(arguments.case.split(","))
        cases = [c for c in cases if c.name in wanted]
    shell = os.path.abspath(arguments.shell)

    def candidate(case):
        return case, run_case(case, [shell, case.dialect], shell)

    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(candidate, cases))
    failures = 0
    by_module = {}
    for case, actual in results:
        want = expected(case)
        problems = []
        if actual[0] != want[0]:
            problems.append("stdout")
        if actual[2] != want[2]:
            problems.append("status")
        if case.stderr_checked and actual[1] != want[1]:
            problems.append("stderr")
        total, good = by_module.get(case.module, (0, 0))
        by_module[case.module] = (total + 1, good + (0 if problems else 1))
        if not problems:
            continue
        failures += 1
        print(f"FAIL {case.module}/{case.name}: {', '.join(problems)}")
        if arguments.brief:
            print("  script: " + case.script.rstrip("\n").replace("\n", " ⏎ "))
            if "status" in problems:
                print(f"  status: want {want[2]} got {actual[2]}")
            for index, name in ((0, "stdout"), (1, "stderr")):
                if name in problems:
                    print(f"  want {name}: " + visible(want[index].rstrip("\n")).replace("\n", " ⏎ "))
                    print(f"  got  {name}: " + visible(actual[index].rstrip("\n")).replace("\n", " ⏎ "))
        elif arguments.verbose:
            print(f"  --- script\n{indent(case.script)}")
            print(f"  --- want status {want[2]}, got {actual[2]}")
            if "stdout" in problems:
                print(f"  --- want stdout\n{indent(want[0])}\n  --- got stdout\n{indent(actual[0])}")
            if "stderr" in problems:
                print(f"  --- want stderr\n{indent(want[1])}\n  --- got stderr\n{indent(actual[1])}")
    for module, (total, good) in sorted(by_module.items()):
        print(f"{module}: {good}/{total}")
    print(f"total: {len(results) - failures}/{len(results)}")
    return 1 if failures else 0


def show(arguments):
    """Prints the stored scripts and expectations of the selected cases."""
    wanted = set(arguments.case.split(",")) if arguments.case else None
    for case in load_corpus(arguments.module):
        if wanted is not None and case.name not in wanted:
            continue
        want = expected(case)
        print(f"=== {case.module}/{case.name} {case.options}")
        print(indent(case.script))
        print(f"  --- status {want[2]}")
        print(f"  --- stdout\n{indent(want[0])}")
        print(f"  --- stderr\n{indent(want[1])}")
    return 0


def visible(text):
    """Makes control characters other than line breaks visible."""
    return "".join(
        f"\\x{ord(c):02x}" if ord(c) < 32 and c not in "\n\t" else c for c in text
    )


def indent(text):
    """Indents a block of output for the report."""
    return "\n".join("    " + line for line in text.split("\n"))


def main():
    """Entry point."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    gen = sub.add_parser("generate")
    gen.add_argument("--module")
    show_parser = sub.add_parser("show")
    show_parser.add_argument("--module")
    show_parser.add_argument("--case")
    cmp_parser = sub.add_parser("compare")
    cmp_parser.add_argument("--shell", required=True)
    cmp_parser.add_argument("--module")
    cmp_parser.add_argument("--case")
    cmp_parser.add_argument("--verbose", action="store_true")
    cmp_parser.add_argument("--brief", action="store_true")
    arguments = parser.parse_args()
    if arguments.command == "generate":
        return generate(arguments)
    if arguments.command == "show":
        return show(arguments)
    return compare(arguments)


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
