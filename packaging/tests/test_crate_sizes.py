# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_crate_sizes.py
# Responsibility:   Tests of tools/release/crate_sizes.py with a stand-in for cargo: the tables, the missing program and the failed build.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/crate_sizes.py."""

import json
import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "release" / "crate_sizes.py"
REPORT = {"text-section-size": 10240, "crates": [{"name": "std", "size": 4096}, {"name": "wasmtime", "size": 5120}, {"name": "nurt_core", "size": 1024}]}


class CrateSizesTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.bin = Path(self.temp.name) / "bin"
        self.bin.mkdir()

    def stand_in(self, version_code=0, build_code=0):
        """Install a cargo that answers `bloat --version` and the measurement."""
        script = self.bin / "cargo"
        script.write_text(
            "#!/bin/sh\n"
            f'if [ "$2" = "--version" ]; then exit {version_code}; fi\n'
            f"if [ {build_code} -ne 0 ]; then echo 'error: could not compile' >&2; exit {build_code}; fi\n"
            f"printf '%s' '{json.dumps(REPORT)}'\n",
            encoding="utf-8",
        )
        script.chmod(script.stat().st_mode | stat.S_IEXEC)

    def run_tool(self, *arguments):
        environment = dict(os.environ, PATH=f"{self.bin}{os.pathsep}/usr/bin{os.pathsep}/bin")
        return subprocess.run(["python3", "-I", str(SCRIPT), *arguments], capture_output=True, text=True, check=False, env=environment)

    def test_tables_list_the_largest_crates_and_the_rest(self):
        self.stand_in()
        done = self.run_tool("--top", "2")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("### nurt-ffi (library)", done.stdout)
        self.assertIn("| wasmtime | 5 | 50.0 |", done.stdout)
        self.assertIn("| 1 others | 1 | 10.0 |", done.stdout)

    def test_out_file_receives_the_tables(self):
        self.stand_in()
        target = Path(self.temp.name) / "sizes.md"
        self.assertEqual(self.run_tool("--out", str(target)).returncode, 0)
        self.assertIn("nurt-cli (executable nurt)", target.read_text(encoding="utf-8"))

    def test_missing_program_exits_with_2_and_says_so(self):
        self.stand_in(version_code=1)
        done = self.run_tool()
        self.assertEqual(done.returncode, 2)
        self.assertIn("cargo-bloat is not installed", done.stderr)

    def test_failed_build_exits_with_2(self):
        self.stand_in(build_code=101)
        done = self.run_tool()
        self.assertEqual(done.returncode, 2)
        self.assertIn("could not compile", done.stderr)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
