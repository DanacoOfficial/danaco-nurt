#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/node-tests/run_node_tests.py
# Responsibility:   Runs the selected tests of nodejs/node (target T2) with nurt node and writes tests/node/status.toml.
# Dependencies:     python3 (standard library only)
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Runs the upstream tests of Node.js with the ``node`` personality of Nurt.

Usage::

    run_node_tests.py --node-src DIR --nurt PATH [--status FILE] [--jobs N]
                      [--timeout SECONDS] [--filter TEXT]

``--node-src`` is a checkout of ``nodejs/node`` at the tag that matches
``crates/third_party/nurt-node-lib/NODE_VERSION``. The subset of target T2 is the files
``test/parallel/test-<module>-*.js`` and ``test/es-module/test-*.js`` for the
modules below, without the tests that the rules of the specification exclude:
tests whose ``// Flags:`` line asks for ``--expose-internals``, ``--inspect``,
``--expose-gc`` with ``v8`` or other options the host does not have, tests of
``http2``, ``cluster``, ``dgram``, ``repl``, ``inspector`` and ``worker``, and
tests that read ``internalBinding`` or ``process.binding``. A test passes when
``nurt node <file>`` ends with exit code 0 within the time limit; it runs in the
``test/parallel`` folder so that ``../common`` resolves.

The result is written to ``--status`` (default ``tests/node/status.toml``): the
counts, the percentage, and every failed or skipped test with its reason. The
exit code is 0, or 1 when fewer than 60 percent of the run tests pass (gate G2).
"""

import argparse
import concurrent.futures
import os
import pathlib
import re
import subprocess
import sys

MODULES = [
    "path", "events", "buffer", "util", "url", "querystring", "string-decoder",
    "assert", "fs", "os", "process", "child-process", "timers", "stream",
    "zlib", "crypto", "module", "http", "net", "typescript", "console",
    "dns", "readline", "punycode", "tty", "abortcontroller", "blob", "webstream",
]
EXCLUDED_PREFIXES = [
    "test-http2-", "test-cluster-", "test-dgram-", "test-repl-", "test-inspector-",
    "test-worker-", "test-tls-", "test-https-", "test-crypto-x509", "test-crypto-keygen",
    "test-crypto-sign", "test-crypto-cipher", "test-crypto-dh", "test-crypto-ecdh",
    "test-crypto-rsa", "test-crypto-scrypt", "test-crypto-hkdf",
]
EXCLUDED_FLAGS = ["--expose-internals", "--inspect", "--expose_internals", "--experimental-permission",
                  "--permission", "--cpu-prof", "--heap-prof", "--trace-", "--expose-gc"]


def selected(node_src):
    """Yields (path, skip reason or None) for the files of the subset."""
    folders = [node_src / "test" / "parallel", node_src / "test" / "es-module"]
    for folder in folders:
        if not folder.is_dir():
            continue
        for path in sorted(folder.glob("test-*.js")) + sorted(folder.glob("test-*.mjs")):
            name = path.name
            if folder.name == "parallel" and not any(name.startswith(f"test-{module}") for module in MODULES):
                continue
            prefix = next((item for item in EXCLUDED_PREFIXES if name.startswith(item)), None)
            if prefix:
                yield path, f"excluded group {prefix}"
                continue
            try:
                text = path.read_text(encoding="utf-8", errors="replace")
            except OSError as error:
                yield path, f"unreadable: {error}"
                continue
            flags = re.findall(r"^// Flags:(.*)$", text, re.MULTILINE)
            flag_text = " ".join(flags)
            bad = next((flag for flag in EXCLUDED_FLAGS if flag in flag_text), None)
            if bad:
                yield path, f"needs {bad}"
                continue
            if "internalBinding(" in text or "process.binding(" in text:
                yield path, "uses internal bindings"
                continue
            yield path, None


def run_one(nurt, path, timeout):
    """Runs one test; returns None on success or the reason of the failure."""
    flags = re.findall(r"^// Flags:(.*)$", path.read_text(encoding="utf-8", errors="replace"), re.MULTILINE)
    options = " ".join(flags).split()
    command = [nurt, "node", *options, path.name]
    try:
        completed = subprocess.run(command, cwd=path.parent, capture_output=True, timeout=timeout, check=False,
                                   env={**os.environ, "NODE_TEST_DIR": str(path.parent.parent)})
    except subprocess.TimeoutExpired:
        return "timeout"
    except OSError as error:
        return f"cannot start: {error}"
    if completed.returncode == 0:
        return None
    tail = completed.stderr.decode("utf-8", errors="replace").strip().splitlines()[-1:] or [""]
    return f"exit code {completed.returncode}: {tail[0][:200]}"


def quote(text):
    """A TOML basic string."""
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main():
    """Runs the selected tests of nodejs/node with nurt node and writes the status file."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--node-src", required=True, type=pathlib.Path)
    parser.add_argument("--nurt", required=True)
    parser.add_argument("--status", type=pathlib.Path, default=pathlib.Path("tests/node/status.toml"))
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    parser.add_argument("--timeout", type=float, default=60.0)
    parser.add_argument("--filter", action="append", default=[])
    arguments = parser.parse_args()

    entries = [(path, reason) for path, reason in selected(arguments.node_src)
               if not arguments.filter or any(item in path.name for item in arguments.filter)]
    skipped = [(path, reason) for path, reason in entries if reason]
    to_run = [path for path, reason in entries if not reason]
    failures = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, arguments.jobs)) as pool:
        futures = {pool.submit(run_one, arguments.nurt, path, arguments.timeout): path for path in to_run}
        for future in concurrent.futures.as_completed(futures):
            reason = future.result()
            if reason is not None:
                failures[futures[future]] = reason
    passed = len(to_run) - len(failures)
    percent = 100.0 * passed / len(to_run) if to_run else 0.0

    def relative(path):
        return path.relative_to(arguments.node_src).as_posix()

    lines = [
        "# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.",
        "# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl",
        "# https://github.com/DanacoOfficial | support@danaco-group.pl",
        "",
        "# Status of the upstream tests of Node.js (target T2), written by",
        "# tools/node-tests/run_node_tests.py.",
        "",
        'format = "nurt-node-status/1"',
        f"run = {len(to_run)}",
        f"passed = {passed}",
        f"percent = {percent:.1f}",
        "",
    ]
    for path in sorted(failures):
        lines += ["[[failed]]", f"path = {quote(relative(path))}", f"reason = {quote(failures[path])}", ""]
    for path, reason in skipped:
        lines += ["[[skipped]]", f"path = {quote(relative(path))}", f"reason = {quote(reason)}", ""]
    lines += [
        "# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.",
        "# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl",
        "# Support: support@danaco-group.pl",
    ]
    arguments.status.parent.mkdir(parents=True, exist_ok=True)
    arguments.status.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"run {len(to_run)}, passed {passed} ({percent:.1f} percent), skipped {len(skipped)}")
    return 0 if percent >= 60.0 or not to_run else 1


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
