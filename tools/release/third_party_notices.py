#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/third_party_notices.py
# Responsibility:   Writes the file THIRD-PARTY-NOTICES of a release archive: every third-party crate compiled into the program of a target, with its version, its license expression and the license texts that the crate distributes.
# Dependencies:     cargo (cargo metadata), the sources of the crates in the Cargo registry (present after the build of the target)
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Write the third-party notices of the program of one target.

The crates are those that `cargo metadata --filter-platform TARGET` resolves
as normal dependencies of the packages given with --package (nurt-cli for the
program, nurt-ffi for the library): build and development dependencies are not
part of the binary and are left out. The members of the workspace are left out,
except the copies of third-party sources under crates/third_party/.

For every crate the file lists the name, the version, the license expression of
its manifest and the address of its repository, then the texts of its license
files (LICENSE*, LICENCE*, COPYING*, COPYRIGHT*, NOTICE* and the file named by
`license-file`). A text shared by several crates is written once and named by
every crate that carries it. A crate of the registry without a license file
gets the standard text of the license of its expression that comes first in
the order MIT, Apache-2.0, BSD-3-Clause, Zlib, Apache-2.0 WITH LLVM-exception
(the templates are in packaging/release/license-texts/; Apache-2.0 is the file
LICENSE of the repository), with the authors of its manifest as the holders of the
copyright. A copy under crates/third_party/ without a license file is covered
by the file NOTICE of the repository.

Usage:

  third_party_notices.py --root REPO --target TARGET --output FILE
                         [--package NAME]...

Exit codes: 0 the file was written, 1 cargo metadata failed or a crate has no
license expression and no license file.
"""

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

LICENSE_PREFIXES = ("license", "licence", "copying", "copyright", "notice")
RULE = "=" * 79
THIRD_PARTY_DIR = "crates/third_party/"
TEMPLATES = Path("packaging") / "release" / "license-texts"
# Licenses in the order of preference when the expression offers a choice.
PREFERRED = ("MIT", "Apache-2.0", "BSD-3-Clause", "Zlib", "Apache-2.0 WITH LLVM-exception")


class NoticeError(Exception):
    """A reason the notices cannot be written."""


def parse_arguments(argv):
    """Parses the arguments of the command line."""
    parser = argparse.ArgumentParser(description="Write the third-party notices of one target.")
    parser.add_argument("--root", required=True, type=Path, help="repository directory")
    parser.add_argument("--target", required=True)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--package", action="append", default=None, help="package whose dependencies are listed (default nurt-cli)")
    return parser.parse_args(argv)


def metadata(root, target):
    """Returns the output of cargo metadata for the target."""
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
    result = subprocess.run(command, cwd=root, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise NoticeError(f"cargo metadata failed: {result.stderr.strip()[-400:]}")
    return json.loads(result.stdout)


def is_third_party(package, root):
    """Tells whether a package is a third-party crate: a crate from outside the repository, or a copy under crates/third_party/."""
    if is_registry(package, root):
        return True
    return Path(package["manifest_path"]).resolve().relative_to(root.resolve()).as_posix().startswith(THIRD_PARTY_DIR)


def is_registry(package, root):
    """Tells whether a package comes from outside the repository (a registry or a git source)."""
    try:
        Path(package["manifest_path"]).resolve().relative_to(root.resolve())
    except ValueError:
        return True
    return False


def is_proc_macro(package):
    """Tells whether a package is a procedural macro: it runs in the compiler and is not part of the binary."""
    return any("proc-macro" in target.get("kind", []) for target in package.get("targets", []))


def shipped(data, roots):
    """Returns the identifiers of the packages that the normal dependencies of the roots reach."""
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    macros = {package["id"] for package in data["packages"] if is_proc_macro(package)}
    by_name = {package["name"]: package["id"] for package in data["packages"] if package["id"] in data["workspace_members"]}
    missing = [name for name in roots if name not in by_name]
    if missing:
        raise NoticeError(f"not a package of the workspace: {', '.join(missing)}")
    reached = set()
    queue = [by_name[name] for name in roots]
    while queue:
        current = queue.pop()
        if current in reached or current in macros:
            continue
        reached.add(current)
        for dependency in nodes.get(current, {}).get("deps", []):
            if any(kind.get("kind") is None for kind in dependency["dep_kinds"]):
                queue.append(dependency["pkg"])
    return reached


def license_files(package):
    """Returns the license files of a package, sorted by name."""
    directory = Path(package["manifest_path"]).parent
    found = {}
    if package.get("license_file"):
        named = directory / package["license_file"]
        if named.is_file():
            found[named.name] = named
    for path in directory.iterdir():
        if path.is_file() and path.name.lower().startswith(LICENSE_PREFIXES):
            found[path.name] = path
    return [found[name] for name in sorted(found)]


def alternatives(expression):
    """Returns the licenses that an expression offers as a choice, without parentheses."""
    return [part.strip().strip("()").strip() for part in expression.replace("/", " OR ").split(" OR ") if part.strip()]


def standard_texts(package, root):
    """Returns the standard license texts for a crate without a license file: [(name, text)], empty when none applies."""
    offered = alternatives(package.get("license") or "")
    chosen = next((license for license in PREFERRED if license in offered), None)
    if chosen is None:
        return []
    holders = ", ".join(author.split("<")[0].strip() for author in package.get("authors") or []) or f"the authors of {package['name']}"
    apache = (root / "LICENSE").read_text(encoding="utf-8").strip("\n") + "\n"
    if chosen == "Apache-2.0":
        return [("Apache-2.0 (standard text)", apache)]
    if chosen == "Apache-2.0 WITH LLVM-exception":
        exception = (root / TEMPLATES / "LLVM-exception.txt").read_text(encoding="utf-8")
        return [("Apache-2.0 (standard text)", apache), ("LLVM-exception (standard text)", exception)]
    template = (root / TEMPLATES / f"{chosen}.txt").read_text(encoding="utf-8")
    return [(f"{chosen} (standard text)", template.replace("{holders}", holders))]


def add_text(texts, name, text, crate):
    """Adds a text to the shared texts and returns its digest."""
    text = text.replace("\r\n", "\n").strip() + "\n"
    digest = hashlib.sha256(text.encode("utf-8")).hexdigest()
    entry = texts.setdefault(digest, {"text": text, "file": name, "crates": []})
    entry["crates"].append(crate)
    return digest


def collect(data, roots, root):
    """Returns the crates in name order and the texts by digest with the crates that carry them."""
    reached = shipped(data, roots)
    packages = sorted(
        (package for package in data["packages"] if package["id"] in reached and is_third_party(package, root)),
        key=lambda package: (package["name"], package["version"]),
    )
    crates, texts = [], {}
    for package in packages:
        expression = package.get("license") or ""
        crate = f"{package['name']} {package['version']}"
        digests = [add_text(texts, path.name, path.read_text(encoding="utf-8", errors="replace"), crate) for path in license_files(package)]
        in_notice = not digests and not is_registry(package, root)
        if not digests and not in_notice:
            digests = [add_text(texts, name, text, crate) for name, text in standard_texts(package, root)]
        if not expression and not digests and not in_notice:
            raise NoticeError(f"{crate} has no license expression and no license file")
        crates.append({
            "name": package["name"],
            "version": package["version"],
            "license": expression or "see the license file",
            "repository": package.get("repository") or "",
            "digests": digests,
            "in_notice": in_notice,
        })
    return crates, texts


def render(crates, texts, target):
    """Returns the content of the file THIRD-PARTY-NOTICES."""
    numbers = {digest: index for index, digest in enumerate(texts, start=1)}
    lines = [
        "Danaco Nurt — third-party notices",
        "",
        f"The program for {target} contains the {len(crates)} third-party crates listed below.",
        "Each is distributed under its own license; the texts follow the list, each",
        "written once with the crates that carry it.",
        "",
        RULE,
        "Crates",
        RULE,
        "",
    ]
    for crate in crates:
        lines.append(f"{crate['name']} {crate['version']}")
        lines.append(f"  License: {crate['license']}")
        if crate["repository"]:
            lines.append(f"  Source:  {crate['repository']}")
        if crate["digests"]:
            lines.append("  Texts:   " + ", ".join(f"[{numbers[digest]}]" for digest in crate["digests"]))
        elif crate["in_notice"]:
            lines.append("  Texts:   in the file NOTICE")
        else:
            spdx = crate["license"].split()[0].strip("()")
            lines.append(f"  Texts:   the crate distributes no license file; the text of {spdx} is at https://spdx.org/licenses/{spdx}.html")
        lines.append("")
    for digest, entry in texts.items():
        lines += [RULE, f"[{numbers[digest]}] {entry['file']} of {', '.join(entry['crates'])}", RULE, "", entry["text"]]
    return "\n".join(lines).rstrip("\n") + "\n"


def main(argv=None):
    """Writes the notices and returns the exit code."""
    arguments = parse_arguments(sys.argv[1:] if argv is None else argv)
    try:
        crates, texts = collect(metadata(arguments.root, arguments.target), arguments.package or ["nurt-cli"], arguments.root)
    except NoticeError as error:
        print(f"third_party_notices: {error}", file=sys.stderr)
        return 1
    arguments.output.parent.mkdir(parents=True, exist_ok=True)
    arguments.output.write_text(render(crates, texts, arguments.target), encoding="utf-8", newline="\n")
    print(f"third_party_notices: {len(crates)} crates, {len(texts)} texts -> {arguments.output}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
