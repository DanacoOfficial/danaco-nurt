# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_check_text_only.py
# Responsibility:   Tests of tools/ci/check-text-only.py, the check of a hotfix into main.
# Dependencies:     git
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/ci/check-text-only.py."""

import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

import packaging_support as support

CHECK = support.PACKAGING.parent / "tools" / "ci" / "check-text-only.py"
AUTHOR = "tester@example.com"

RUST = '''// Module:           crates/demo/src/lib.rs
// Version:          0.1.12, 2026-12-01

/// Returns the answer.
pub fn answer() -> &'static str {
    let text = r#"
// a line of a raw string
"#;
    /* a block
       comment */
    text // the text
}
'''
PYTHON = '''#!/usr/bin/env python3
# Version:          0.1.12, 2026-12-01
"""The module.

# a line of the docstring
"""

VALUE = 1  # the value
'''
SHELL = '''#!/usr/bin/env bash
# Version:          0.1.12, 2026-12-01
cat <<'EOF'
# a line of the heredoc
EOF
echo done # the end
'''
YAML = '''# Version:          0.1.12, 2026-12-01
steps:
  - run: |
      # a line of the script
      echo run
'''
MARKDOWN = '''<!-- Version:          0.1.12, 2026-12-01 -->

# Title

The text of release 0.1.12 with a [link](other.md).

```sh
# a command
```
'''
FILES = {
    "crates/demo/src/lib.rs": RUST,
    "tools/demo.py": PYTHON,
    "tools/demo.sh": SHELL,
    "tools/demo.yml": YAML,
    "docs/guide/README.md": MARKDOWN,
    "CHANGELOG.md": "# Changelog\n",
    "tools/notes.txt": "notes\n",
}


@unittest.skipIf(shutil.which("git") is None, "git is not installed")
class CheckTextOnlyTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repository = Path(self.temp.name) / "repository"
        self.repository.mkdir()
        self.environment = support.clean_environment(
            HOME=self.temp.name,
            GIT_CONFIG_NOSYSTEM="1",
            GIT_CONFIG_GLOBAL=os.devnull,
            GIT_AUTHOR_NAME="Tester",
            GIT_AUTHOR_EMAIL=AUTHOR,
            GIT_COMMITTER_NAME="Tester",
            GIT_COMMITTER_EMAIL=AUTHOR,
        )
        self.git("init", "-q", "-b", "main")
        for name, text in FILES.items():
            self.write(name, text)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "chore: initial commit")
        self.git("checkout", "-q", "-b", "hotfix/topic")

    def git(self, *arguments):
        return subprocess.run(
            ["git", *arguments],
            cwd=self.repository,
            capture_output=True,
            text=True,
            env=self.environment,
            check=True,
        )

    def write(self, name, text):
        path = self.repository / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def commit_on_main(self, name, text):
        self.git("checkout", "-q", "main")
        self.write(name, text)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "chore: add a file")
        self.git("checkout", "-q", "-B", "hotfix/topic")

    def change(self, name, old, new):
        text = (self.repository / name).read_text(encoding="utf-8")
        self.assertIn(old, text)
        self.write(name, text.replace(old, new, 1))

    def check(self):
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "docs: correct the text")
        return subprocess.run(
            [sys.executable, str(CHECK), "main", "hotfix/topic"],
            cwd=self.repository,
            capture_output=True,
            text=True,
            env=self.environment,
            check=False,
        )

    def assert_passes(self):
        result = self.check()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("only comments, headers and prose change", result.stdout)

    def assert_fails(self, reason):
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn(reason, result.stderr)

    def test_requires_two_revisions(self):
        result = subprocess.run(
            [sys.executable, str(CHECK)], capture_output=True, text=True, env=self.environment, check=False
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("usage", result.stderr)

    def test_rejects_an_empty_change(self):
        self.assert_fails("the change is empty")

    def test_accepts_the_header_of_a_code_file(self):
        self.change("crates/demo/src/lib.rs", "0.1.12, 2026-12-01", "0.1.13, 2026-12-02")
        self.change("tools/demo.py", "0.1.12, 2026-12-01", "0.1.13, 2026-12-02")
        self.assert_passes()

    def test_accepts_comments_trailing_comments_and_blank_lines(self):
        self.change("crates/demo/src/lib.rs", "comment */", "comment, corrected */\n\n// a new comment")
        self.change("tools/demo.py", "# the value", "# the corrected value")
        self.change("tools/demo.sh", "# the end", "# the corrected end")
        self.change("tools/demo.yml", "# Version", "# Comment\n# Version")
        self.assert_passes()

    def test_accepts_prose_of_markdown(self):
        self.change("docs/guide/README.md", "The text of release 0.1.12", "The text of release 0.1.13")
        self.assert_passes()

    def test_rejects_a_change_of_code(self):
        self.change("tools/demo.py", "VALUE = 1", "VALUE = 2")
        self.assert_fails("changes code")

    def test_rejects_a_rust_doc_comment(self):
        self.change("crates/demo/src/lib.rs", "/// Returns the answer.", "/// Returns the right answer.")
        self.assert_fails("changes code")

    def test_rejects_a_line_of_a_rust_raw_string(self):
        self.change("crates/demo/src/lib.rs", "// a line of a raw string", "// a changed line")
        self.assert_fails("changes code")

    def test_rejects_a_comment_that_ends_a_block_comment_early(self):
        self.change("crates/demo/src/lib.rs", "/* a block", "/* a block */ fn extra() {}")
        self.assert_fails("changes code")

    def test_rejects_a_line_of_a_python_docstring(self):
        self.change("tools/demo.py", "# a line of the docstring", "# a changed line")
        self.assert_fails("changes code")

    def test_rejects_a_shebang(self):
        self.change("tools/demo.py", "#!/usr/bin/env python3", "#!/usr/bin/python3")
        self.assert_fails("changes code")

    def test_rejects_a_lint_directive(self):
        self.change("tools/demo.py", "# the value", "# noqa: E501")
        self.assert_fails("changes code")

    def test_rejects_a_line_of_a_heredoc(self):
        self.change("tools/demo.sh", "# a line of the heredoc", "# a changed line")
        self.assert_fails("changes code")

    def test_rejects_a_line_of_a_yaml_block_scalar(self):
        self.change("tools/demo.yml", "# a line of the script", "# a changed line")
        self.assert_fails("changes code")

    def test_rejects_a_heading_and_a_code_block_of_markdown(self):
        self.change("docs/guide/README.md", "# Title", "# New title")
        self.change("docs/guide/README.md", "# a command", "# another command")
        result = self.check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("heading", result.stderr)
        self.assertIn("code block", result.stderr)

    def test_rejects_a_changed_link(self):
        self.change("docs/guide/README.md", "[link](other.md)", "[link](another.md)")
        self.assert_fails("target of a link")

    def test_rejects_a_markdown_file_that_a_source_file_names(self):
        self.commit_on_main("tools/reader.py", 'GUIDE = "docs/guide/README.md"\n')
        self.change("docs/guide/README.md", "The text", "The corrected text")
        self.assert_fails("names this file")

    def test_accepts_a_markdown_file_that_a_comment_mentions(self):
        self.commit_on_main("tools/reader.py", "# The rules of docs/guide/README.md apply.\n")
        self.change("docs/guide/README.md", "The text", "The corrected text")
        self.assert_passes()

    def test_rejects_a_protected_path(self):
        self.write("CHANGELOG.md", "# Changelog\n\nA note.\n")
        self.assert_fails("protected")

    def test_rejects_an_added_file_and_a_mode_change(self):
        self.write("docs/guide/NEW.md", "New.\n")
        (self.repository / "tools" / "demo.sh").chmod(0o755)
        result = self.check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("status is A", result.stderr)
        self.assertIn("mode of a regular file", result.stderr)

    def test_rejects_a_kind_of_file_without_a_rule(self):
        self.write("tools/notes.txt", "corrected notes\n")
        self.assert_fails("no hotfix rule")

    def test_runs_in_well_under_a_second(self):
        self.change("tools/demo.py", "# the value", "# the corrected value")
        started = time.monotonic()
        self.assert_passes()
        self.assertLess(time.monotonic() - started, 1.0)


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
