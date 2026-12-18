# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_release_ready.py
# Responsibility:   Tests of tools/release/release_ready.py: a release branch whose work is complete passes, and every missing update of the release stops the full check.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-14
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/release_ready.py on a tree of its own.

The check of the components (bump_version.py --components) is replaced, so the tree holds
only the files that release_ready.py reads itself.
"""

import importlib.util
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "release" / "release_ready.py"

PAGE = """<Timeline
  items={[
    {
      label: '2026-11-30',
      title: 'Version 0.1.13',
      text: 'The release.',
      href: 'https://github.com/DanacoOfficial/danaco-nurt/blob/v0.1.13/CHANGELOG.md',
      current: true,
    },
    {
      label: '2026-12-16',
      title: 'Version 0.1.12',
      text: 'The earlier release.',
    },
  ]}
/>
"""

FILES = {
    "Cargo.toml": '[workspace.package]\nversion = "0.1.13"\nedition = "2024"\n',
    "CHANGELOG.md": "# Changelog\n\n## [Unreleased]\n\n## [0.1.13] - 2026-11-30\n\n### Fixed\n\n- a fix\n\n## [0.1.12] - 2026-12-16\n\n- an older change\n",
    "website/config/site.ts": "export const product = {\n  version: '0.1.13',\n  releaseDate: '2026-11-30',\n} as const;\nconst sourceRef = 'v0.1.13';\n",
    "website/src/content/pages/en/project/releases.mdx": PAGE,
    "website/src/content/pages/pl/project/releases.mdx": PAGE.replace("Version", "Wersja"),
}


def load():
    specification = importlib.util.spec_from_file_location("release_ready", SCRIPT)
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


ready = load()


def passed(*arguments, **options):
    return subprocess.CompletedProcess(arguments, 0, "", "")


class ReleaseReadyTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for name, text in FILES.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        patcher = mock.patch.object(ready.subprocess, "run", side_effect=passed)
        self.run_mock = patcher.start()
        self.addCleanup(patcher.stop)

    def edit(self, name, old, new):
        path = self.root / name
        path.write_text(path.read_text(encoding="utf-8").replace(old, new), encoding="utf-8")

    def problems(self):
        return ready.problems_of(self.root, "0.1.13")

    def test_a_complete_release_has_no_problem(self):
        self.assertEqual(self.problems(), [])
        command = self.run_mock.call_args.args[0]
        self.assertIn("--components", command)
        self.assertEqual(command[command.index("--expect") + 1], "0.1.13")

    def test_an_older_workspace_version_stops_the_check(self):
        self.edit("Cargo.toml", '"0.1.13"', '"0.1.12"')
        self.assertTrue(any("Cargo.toml has the version 0.1.12" in problem for problem in self.problems()))

    def test_disagreeing_components_stop_the_check(self):
        self.run_mock.side_effect = lambda *a, **o: subprocess.CompletedProcess(a, 1, "bindings/go/nurt.go: 0.1.12\n", "")
        self.assertTrue(any("bindings/go/nurt.go: 0.1.12" in problem for problem in self.problems()))

    def test_a_missing_or_empty_section_of_the_changelog_stops_the_check(self):
        self.edit("CHANGELOG.md", "- a fix\n", "")
        self.assertIn("the section [0.1.13] of CHANGELOG.md has no entry", self.problems())
        self.edit("CHANGELOG.md", "## [0.1.13] - 2026-11-30", "## [0.1.13]")
        self.assertIn("CHANGELOG.md has no section ## [0.1.13] - YYYY-MM-DD", self.problems())

    def test_a_website_of_the_earlier_release_stops_the_check(self):
        self.edit("website/config/site.ts", "0.1.13", "0.1.12")
        problems = self.problems()
        self.assertIn("website/config/site.ts names the version 0.1.12, not 0.1.13", problems)
        self.assertIn("website/config/site.ts names the revision v0.1.12, not v0.1.13", problems)

    def test_a_release_date_other_than_the_changelog_stops_the_check(self):
        self.edit("website/config/site.ts", "2026-11-30", "2026-12-16")
        self.assertIn("website/config/site.ts names the release date 2026-12-16, not 2026-11-30 of CHANGELOG.md", self.problems())

    def test_a_release_page_without_the_version_stops_the_check(self):
        name = "website/src/content/pages/pl/project/releases.mdx"
        self.edit(name, "Wersja 0.1.13", "Wersja 0.1.130")
        self.assertIn(f"the first entry of {name} is not the version 0.1.13", self.problems())

    def test_a_release_page_whose_entry_is_not_current_stops_the_check(self):
        name = "website/src/content/pages/en/project/releases.mdx"
        self.edit(name, "      current: true,\n", "")
        self.assertIn(f"the entry of the version 0.1.13 in {name} is not marked as current", self.problems())

    def test_the_exit_code_is_1_with_a_problem_and_2_for_a_wrong_version(self):
        self.assertEqual(ready.main(["0.1.13", "--root", str(self.root)]), 0)
        self.edit("Cargo.toml", '"0.1.13"', '"0.1.12"')
        self.assertEqual(ready.main(["0.1.13", "--root", str(self.root)]), 1)
        self.assertEqual(ready.main(["v0.1.13", "--root", str(self.root)]), 2)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
