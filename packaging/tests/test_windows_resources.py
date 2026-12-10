# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_windows_resources.py
# Responsibility:   Checks the version information of every Windows resource template of the repository: FileDescription, ProductName and CompanyName.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of the Windows resource templates.

Windows shows the version information of an executable in the file properties,
in the dialog of the user account control and in the task manager. The release
0.1.5 shipped "Danaco Nurt setup" and "Danaco Nurt command shell" as the file
description of the setup wizard and of nurt.exe. The tests find every resource
template of the repository (files that end in .rc.in or .rc, and every other
file that holds a VERSIONINFO statement) and require, in every string block of
every template:

- FileDescription equal to "Danaco Nurt";
- ProductName equal to "Danaco Nurt";
- CompanyName equal to "Danaco Holding Group Sp. z o.o.".

A new template is found by the search and checked without a change of this
file; a template that moves is found at its new path.
"""

import os
import re
import subprocess
import unittest
from pathlib import Path

import packaging_support as support

ROOT = support.PACKAGING.parent

FILE_DESCRIPTION = "Danaco Nurt"
PRODUCT_NAME = "Danaco Nurt"
COMPANY_NAME = "Danaco Holding Group Sp. z o.o."

# The templates that must exist: a test that finds none of them has lost its
# search, not passed.
EXPECTED_TEMPLATES = (
    "crates/nurt-cli/windows/nurt.rc.in",
    "packaging/windows-installer/setup.rc.in",
)

SKIPPED_DIRECTORIES = {".git", "target", "node_modules", ".venv", "__pycache__"}
RESOURCE_SUFFIXES = (".rc.in", ".rc")
MAXIMUM_SEARCHED_BYTES = 512 * 1024
# The statement that opens the version information of a resource script: the
# resource identifier, VERSIONINFO and, on the next line, FILEVERSION.
VERSIONINFO_STATEMENT = re.compile(r"^[ \t]*\w+[ \t]+VERSIONINFO[ \t]*\r?\n[ \t]*FILEVERSION\b", re.MULTILINE)
STRING_BLOCK = re.compile(r'BLOCK\s+"StringFileInfo"\s*BEGIN(.*?)\bEND\s+BLOCK\s+"VarFileInfo"', re.DOTALL)
LANGUAGE_BLOCK = re.compile(r'BLOCK\s+"[0-9A-Fa-f]{8}"\s*BEGIN(.*?)\bEND\b', re.DOTALL)
VALUE = re.compile(r'VALUE\s+"([^"]+)"\s*,\s*"((?:[^"\\]|\\.)*)"')


def walk_files():
    """Yield the files of the repository: the tracked files, or every file outside the build and tool directories."""
    try:
        listing = subprocess.run(
            ["git", "-C", str(ROOT), "ls-files", "-z"], capture_output=True, check=True
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        listing = b""
    if listing:
        for name in listing.decode("utf-8").split("\0"):
            if name and (ROOT / name).is_file():
                yield ROOT / name
        return
    for directory, names, files in os.walk(ROOT):
        names[:] = [name for name in names if name not in SKIPPED_DIRECTORIES]
        for file in files:
            yield Path(directory) / file


def relative(path):
    return path.relative_to(ROOT).as_posix()


def find_templates():
    """Return the sorted relative paths of every file that holds Windows version information."""
    found = set()
    for path in walk_files():
        if path.name.endswith(RESOURCE_SUFFIXES):
            found.add(relative(path))
            continue
        try:
            if path.stat().st_size > MAXIMUM_SEARCHED_BYTES:
                continue
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            text = None
        if text is None:
            continue
        if VERSIONINFO_STATEMENT.search(text):
            found.add(relative(path))
    return sorted(found)


def string_values(text):
    """Return a list with one dictionary of the VALUE entries for every language block of the text."""
    blocks = []
    for section in STRING_BLOCK.finditer(text):
        for language in LANGUAGE_BLOCK.finditer(section.group(1)):
            blocks.append(dict(VALUE.findall(language.group(1))))
    return blocks


class WindowsResourceTemplateTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.templates = find_templates()

    def test_the_search_finds_the_known_templates(self):
        for expected in EXPECTED_TEMPLATES:
            self.assertIn(expected, self.templates)

    def test_every_template_has_a_string_block(self):
        for template in self.templates:
            with self.subTest(template=template):
                text = (ROOT / template).read_text(encoding="utf-8")
                self.assertTrue(string_values(text), f"{template} has no StringFileInfo block with VALUE entries")

    def test_the_file_description_is_the_product_name(self):
        self.check_value("FileDescription", FILE_DESCRIPTION)

    def test_the_product_name_is_danaco_nurt(self):
        self.check_value("ProductName", PRODUCT_NAME)

    def test_the_company_name_is_the_company(self):
        self.check_value("CompanyName", COMPANY_NAME)

    def test_the_file_description_equals_the_product_name(self):
        for template in self.templates:
            for index, values in enumerate(string_values((ROOT / template).read_text(encoding="utf-8"))):
                with self.subTest(template=template, block=index):
                    self.assertEqual(values.get("FileDescription"), values.get("ProductName"))

    def check_value(self, key, expected):
        for template in self.templates:
            blocks = string_values((ROOT / template).read_text(encoding="utf-8"))
            for index, values in enumerate(blocks):
                with self.subTest(template=template, block=index, key=key):
                    self.assertIn(key, values, f"{template} has no {key}")
                    self.assertEqual(values[key], expected, f"{template}: {key} is {values[key]!r}, not {expected!r}")


class ResourceParserTest(unittest.TestCase):
    """The parser sees a wrong value; a check that cannot fail would pass the faults of 0.1.5."""

    TEMPLATE = """1 VERSIONINFO
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "Danaco Holding Group Sp. z o.o."
            VALUE "FileDescription", "{description}"
            VALUE "ProductName", "Danaco Nurt"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 0x04B0
    END
END
"""

    def values(self, description):
        blocks = string_values(self.TEMPLATE.format(description=description))
        self.assertEqual(len(blocks), 1)
        return blocks[0]

    def test_a_correct_template_is_read(self):
        values = self.values("Danaco Nurt")
        self.assertEqual(values["FileDescription"], FILE_DESCRIPTION)
        self.assertEqual(values["ProductName"], PRODUCT_NAME)
        self.assertEqual(values["CompanyName"], COMPANY_NAME)

    def test_the_descriptions_of_the_release_0_1_5_are_read_as_wrong(self):
        for description in ("Danaco Nurt setup", "Danaco Nurt command shell"):
            with self.subTest(description=description):
                self.assertNotEqual(self.values(description)["FileDescription"], FILE_DESCRIPTION)

    def test_a_statement_is_found_in_a_file_that_is_not_named_as_a_template(self):
        statement = "1 VERSIONINFO\nFILEVERSION 0,1,6,0\n"
        self.assertTrue(VERSIONINFO_STATEMENT.search(statement))
        self.assertIsNone(VERSIONINFO_STATEMENT.search("let info: OSVERSIONINFOEXW = unsafe { mem::zeroed() };"))
        self.assertIsNone(VERSIONINFO_STATEMENT.search("the VERSIONINFO statement\nholds the strings\n"))


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
