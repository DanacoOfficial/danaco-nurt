# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_compat.py
# Responsibility:   Tests of packaging/common/nurt-compat and of the registration of the interpreter names in the package definitions.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of the registration of the names sh, bash, pwsh, node, npm and npx."""

import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING / "common" / "nurt-compat"
NAMES = ("sh", "bash", "pwsh", "powershell", "node", "npm", "npx")


class CompatScriptTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.libdir = self.root / "lib" / "nurt"
        self.bindir = self.root / "bin"
        self.tools = self.root / "tools"
        (self.libdir / "compat" / "bin").mkdir(parents=True)
        self.bindir.mkdir()
        self.tools.mkdir()
        for name in NAMES:
            (self.libdir / "compat" / "bin" / name).symlink_to(self.bindir / "nurt")
        self.log = self.root / "alternatives.log"

    def fake_alternatives(self):
        """A tool that records its arguments and, on --install, makes the link."""
        tool = self.tools / "update-alternatives"
        tool.write_text(
            "#!/bin/sh\n"
            f'echo "$@" >> "{self.log}"\n'
            'if [ "$1" = --install ]; then ln -sfn "$4" "$2.alt"; fi\n',
            encoding="utf-8",
        )
        tool.chmod(tool.stat().st_mode | stat.S_IXUSR)
        return tool

    def run_script(self, action, alternatives="none"):
        environment = support.clean_environment(
            NURT_COMPAT_LIBDIR=str(self.libdir),
            NURT_COMPAT_BINDIR=str(self.bindir),
            NURT_COMPAT_ALTERNATIVES=alternatives,
        )
        return subprocess.run(
            ["sh", str(SCRIPT), action], capture_output=True, text=True, env=environment, check=False
        )

    def test_absent_names_become_links_where_the_system_has_no_alternatives(self):
        result = self.run_script("register")
        self.assertEqual(result.returncode, 0, result.stderr)
        for name in NAMES:
            link = self.bindir / name
            self.assertTrue(link.is_symlink(), name)
            self.assertEqual(os.readlink(link), str(self.libdir / "compat" / "bin" / name))

    def test_a_real_program_is_never_replaced(self):
        (self.bindir / "node").write_text("#!/bin/sh\necho real\n", encoding="utf-8")
        (self.bindir / "sh").symlink_to("dash")
        result = self.run_script("register")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse((self.bindir / "node").is_symlink())
        self.assertEqual(os.readlink(self.bindir / "sh"), "dash")
        self.assertTrue((self.bindir / "npm").is_symlink())

    def test_unregister_removes_only_the_links_of_the_package(self):
        (self.bindir / "node").write_text("real\n", encoding="utf-8")
        self.assertEqual(self.run_script("register").returncode, 0)
        self.assertEqual(self.run_script("unregister").returncode, 0)
        for name in NAMES:
            if name != "node":
                self.assertFalse((self.bindir / name).exists() or (self.bindir / name).is_symlink(), name)
        self.assertEqual((self.bindir / "node").read_text(encoding="utf-8"), "real\n")

    def test_a_second_register_changes_nothing(self):
        self.assertEqual(self.run_script("register").returncode, 0)
        before = {name: os.readlink(self.bindir / name) for name in NAMES}
        self.assertEqual(self.run_script("register").returncode, 0)
        self.assertEqual(before, {name: os.readlink(self.bindir / name) for name in NAMES})

    def test_the_name_is_taken_after_the_real_program_is_removed(self):
        (self.bindir / "node").write_text("real\n", encoding="utf-8")
        self.assertEqual(self.run_script("register").returncode, 0)
        (self.bindir / "node").unlink()
        self.assertEqual(self.run_script("register").returncode, 0)
        self.assertTrue((self.bindir / "node").is_symlink())

    def test_names_are_registered_as_alternatives_with_priority_ten(self):
        tool = self.fake_alternatives()
        result = self.run_script("register", alternatives=str(tool))
        self.assertEqual(result.returncode, 0, result.stderr)
        lines = self.log.read_text(encoding="utf-8").splitlines()
        self.assertEqual(len(lines), len(NAMES))
        for name, line in zip(NAMES, lines, strict=False):
            self.assertEqual(
                line, f"--install {self.bindir / name} {name} {self.libdir / 'compat' / 'bin' / name} 10"
            )

    def test_a_real_program_is_not_registered_as_an_alternative(self):
        tool = self.fake_alternatives()
        (self.bindir / "bash").write_text("real\n", encoding="utf-8")
        self.assertEqual(self.run_script("register", alternatives=str(tool)).returncode, 0)
        self.assertNotIn(f"{self.bindir / 'bash'} bash", self.log.read_text(encoding="utf-8"))

    def test_unregister_removes_the_alternatives(self):
        tool = self.fake_alternatives()
        self.assertEqual(self.run_script("unregister", alternatives=str(tool)).returncode, 0)
        lines = self.log.read_text(encoding="utf-8").splitlines()
        self.assertEqual(lines[0], f"--remove sh {self.libdir / 'compat' / 'bin' / 'sh'}")
        self.assertEqual(len(lines), len(NAMES))

    def test_an_unknown_action_is_a_usage_error(self):
        self.assertEqual(self.run_script("frobnicate").returncode, 2)


class PackageDefinitionsTest(unittest.TestCase):
    def read(self, relative):
        return (support.PACKAGING / relative).read_text(encoding="utf-8")

    def test_rpm_registers_in_post_and_unregisters_in_preun(self):
        text = self.read("rpm/nurt.spec.in")
        self.assertIn("%{_prefix}/lib/nurt/nurt-compat register", text)
        self.assertIn("%{_prefix}/lib/nurt/nurt-compat unregister", text)
        self.assertIn("%preun", text)
        self.assertIn("install -D -m 0755 nurt-compat", text)

    def test_scoop_runs_the_script_after_install_and_before_uninstall(self):
        text = self.read("scoop/nurt.json.in")
        self.assertIn("nurt-compat.ps1\\\" register", text)
        self.assertIn("nurt-compat.ps1\\\" unregister", text)

    def test_chocolatey_registers_and_unregisters(self):
        self.assertIn("nurt-compat.ps1') register", self.read("chocolatey/tools/chocolateyinstall.ps1.in"))
        self.assertIn("nurt-compat.ps1') unregister", self.read("chocolatey/tools/chocolateyuninstall.ps1.in"))

    def test_homebrew_formula_links_the_names_in_libexec(self):
        text = self.read("homebrew/nurt.rb.in")
        self.assertIn('(libexec/"compat")', text)
        self.assertIn("def caveats", text)

    def test_install_script_of_windows_can_skip_the_names(self):
        text = self.read("install/install.ps1")
        self.assertIn("NURT_NO_COMPAT", text)
        self.assertIn("nurt-compat.ps1", text)

    def test_the_windows_script_puts_the_folder_at_the_end_of_path(self):
        text = self.read("common/nurt-compat.ps1")
        self.assertIn("$entries += $Entry", text)
        self.assertNotIn("$Entry;", text)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
