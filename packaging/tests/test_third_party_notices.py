# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_third_party_notices.py
# Responsibility:   Tests of tools/release/third_party_notices.py: which crates the notices list and which license texts they carry.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of tools/release/third_party_notices.py."""

import importlib.util
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "release" / "third_party_notices.py"
specification = importlib.util.spec_from_file_location("third_party_notices", SCRIPT)
notices = importlib.util.module_from_spec(specification)
specification.loader.exec_module(notices)

NORMAL = [{"kind": None, "target": None}]


class NoticesTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        base = Path(self.temp.name)
        self.root = base / "repository"
        self.registry = base / "registry"
        (self.root / "packaging" / "release" / "license-texts").mkdir(parents=True)
        (self.root / "LICENSE").write_text("Apache License text\n")
        for name in ("MIT", "BSD-3-Clause", "Zlib", "LLVM-exception"):
            source = support.PACKAGING / "release" / "license-texts" / f"{name}.txt"
            (self.root / "packaging" / "release" / "license-texts" / f"{name}.txt").write_text(source.read_text())
        self.packages = []
        self.nodes = {}

    def package(self, name, license="MIT", files=None, inside=None, macro=False, authors=None):
        """Adds a package; `inside` puts it in the repository at that relative directory."""
        directory = self.root / inside if inside else self.registry / name
        directory.mkdir(parents=True, exist_ok=True)
        (directory / "Cargo.toml").write_text("[package]\n")
        for file_name, text in (files or {}).items():
            (directory / file_name).write_text(text)
        self.packages.append({
            "id": name, "name": name, "version": "1.0.0", "license": license, "license_file": None,
            "manifest_path": str(directory / "Cargo.toml"), "repository": f"https://example.org/{name}",
            "authors": authors or [], "targets": [{"kind": ["proc-macro"] if macro else ["lib"]}],
        })
        self.nodes[name] = []

    def depend(self, parent, child, kinds=None):
        self.nodes[parent].append({"pkg": child, "dep_kinds": kinds or NORMAL})

    def collect(self):
        data = {
            "packages": self.packages,
            "workspace_members": ["nurt-cli"],
            "resolve": {"nodes": [{"id": name, "deps": deps} for name, deps in self.nodes.items()]},
        }
        crates, texts = notices.collect(data, ["nurt-cli"], self.root)
        return {crate["name"]: crate for crate in crates}, texts

    def test_only_the_normal_dependencies_outside_the_repository_are_listed(self):
        self.package("nurt-cli", inside="crates/nurt")
        self.package("nurt-core", inside="crates/nurt-core")
        for name in ("serde", "serde_derive", "syn", "cc", "proptest", "itoa"):
            self.package(name, files={"LICENSE-MIT": f"MIT of {name}\n"}, macro=name == "serde_derive")
        self.depend("nurt-cli", "nurt-core")
        self.depend("nurt-core", "serde")
        self.depend("serde", "serde_derive")
        self.depend("serde_derive", "syn")
        self.depend("nurt-cli", "cc", [{"kind": "build", "target": None}])
        self.depend("nurt-cli", "proptest", [{"kind": "dev", "target": None}])
        self.depend("serde", "itoa")
        crates, _ = self.collect()
        self.assertEqual(sorted(crates), ["itoa", "serde"])

    def test_a_text_shared_by_crates_is_written_once(self):
        self.package("nurt-cli", inside="crates/nurt")
        for name in ("first", "second"):
            self.package(name, files={"LICENSE-APACHE": "Apache License\r\nVersion 2.0\n"})
            self.depend("nurt-cli", name)
        crates, texts = self.collect()
        self.assertEqual(len(texts), 1)
        self.assertEqual(crates["first"]["digests"], crates["second"]["digests"])
        entry = next(iter(texts.values()))
        self.assertEqual(entry["crates"], ["first 1.0.0", "second 1.0.0"])
        self.assertEqual(entry["text"], "Apache License\nVersion 2.0\n")

    def test_a_crate_without_a_license_file_gets_the_standard_text_with_its_authors(self):
        self.package("nurt-cli", inside="crates/nurt")
        self.package("bare", license="GPL-2.0-only OR BSD-3-Clause", authors=["Ada Lovelace <ada@example.org>"])
        self.package("plain", license="MIT/Apache-2.0")
        self.package("llvm", license="Apache-2.0 WITH LLVM-exception")
        for name in ("bare", "plain", "llvm"):
            self.depend("nurt-cli", name)
        crates, texts = self.collect()
        bare = texts[crates["bare"]["digests"][0]]
        self.assertEqual(bare["file"], "BSD-3-Clause (standard text)")
        self.assertIn("Copyright (c) Ada Lovelace\n", bare["text"])
        plain = texts[crates["plain"]["digests"][0]]
        self.assertIn("Copyright (c) the authors of plain\n", plain["text"])
        self.assertEqual([texts[digest]["file"] for digest in crates["llvm"]["digests"]],
                         ["Apache-2.0 (standard text)", "LLVM-exception (standard text)"])

    def test_a_copy_under_third_party_without_a_license_file_points_to_notice(self):
        self.package("nurt-cli", inside="crates/nurt")
        self.package("nurt-node-lib", license="Apache-2.0", inside="crates/third_party/nurt-node-lib")
        self.package("jaq-json", inside="crates/third_party/jaq-json", files={"LICENSE": "MIT of jaq\n"})
        self.depend("nurt-cli", "nurt-node-lib")
        self.depend("nurt-cli", "jaq-json")
        crates, _ = self.collect()
        self.assertTrue(crates["nurt-node-lib"]["in_notice"])
        self.assertEqual(crates["nurt-node-lib"]["digests"], [])
        self.assertEqual(len(crates["jaq-json"]["digests"]), 1)
        text = notices.render(list(crates.values()), self.collect()[1], "x86_64-pc-windows-msvc")
        self.assertIn("nurt-node-lib 1.0.0\n  License: Apache-2.0\n  Source:  https://example.org/nurt-node-lib\n  Texts:   in the file NOTICE\n", text)

    def test_a_crate_without_expression_and_file_stops_the_notices(self):
        self.package("nurt-cli", inside="crates/nurt")
        self.package("unknown", license=None)
        self.depend("nurt-cli", "unknown")
        with self.assertRaises(notices.NoticeError):
            self.collect()


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
