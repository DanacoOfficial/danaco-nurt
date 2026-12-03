# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/corpus/prepare/fetch_external_scripts.py
# Responsibility:   Download of the public installation scripts of the script corpus with their licenses.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.6, 2026-12-03
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Downloads the public installation scripts of the script corpus.

Usage:
    python3 -I fetch_external_scripts.py OUTPUT_DIR

For every entry of `SCRIPTS` the program resolves the reference to a commit,
downloads the script and the license file of the repository at that commit, and
records the source in `OUTPUT_DIR/SOURCES.tsv` (columns: directory, repository,
commit, path, SPDX license). Only repositories under a permissive license are
listed. Each script is stored as `OUTPUT_DIR/<directory>/<file name>` next to
the file `LICENSE`.
"""
import json
import os
import sys
import urllib.error
import urllib.request

AGENT = {"User-Agent": "danaco-nurt-corpus"}

SCRIPTS = [
    ("rustup", "rust-lang/rustup", "1.28.2", ["rustup-init.sh"]),
    ("nvm", "nvm-sh/nvm", "v0.40.3", ["install.sh"]),
    ("deno", "denoland/deno_install", None, ["install.sh", "install.ps1"]),
    ("bun", "oven-sh/bun", None, ["src/cli/install.sh", "src/cli/install.ps1"]),
    ("starship", "starship/starship", None, ["install/install.sh"]),
    ("homebrew", "Homebrew/install", None, ["install.sh"]),
    ("scoop", "ScoopInstaller/Install", None, ["install.ps1"]),
    ("powershell", "PowerShell/PowerShell", None, ["tools/install-powershell.ps1"]),
    ("dotnet", "dotnet/install-scripts", None, ["src/dotnet-install.sh", "src/dotnet-install.ps1"]),
    ("docker", "docker/docker-install", None, ["install.sh"]),
    ("tailscale", "tailscale/tailscale", None, ["scripts/installer.sh"]),
    ("helm", "helm/helm", None, ["scripts/get-helm-3"]),
    ("ohmyzsh", "ohmyzsh/ohmyzsh", None, ["tools/install.sh"]),
    ("pyenv", "pyenv/pyenv-installer", None, ["bin/pyenv-installer"]),
    ("volta", "volta-cli/volta", None, ["dev/unix/volta-install.sh"]),
    ("fzf", "junegunn/fzf", None, ["install", "install.ps1"]),
]
PERMISSIVE = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Unlicense", "0BSD", "CC0-1.0"}
LICENSE_NAMES = ["LICENSE", "LICENSE.md", "LICENSE.txt", "LICENSE.TXT", "COPYING", "LICENSE-MIT"]


def get(url):
    request = urllib.request.Request(url, headers=AGENT)
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read()


def resolve(repository, reference):
    ref = reference or "HEAD"
    data = json.loads(get(f"https://api.github.com/repos/{repository}/commits/{ref}"))
    return data["sha"]


def spdx(repository):
    data = json.loads(get(f"https://api.github.com/repos/{repository}/license"))
    return (data.get("license") or {}).get("spdx_id") or "NOASSERTION"


def main():
    output = sys.argv[1]
    rows = []
    for directory, repository, reference, paths in SCRIPTS:
        try:
            license_id = spdx(repository)
            if license_id not in PERMISSIVE:
                print(f"skip {repository}: license {license_id}", file=sys.stderr)
                continue
            commit = resolve(repository, reference)
        except (urllib.error.URLError, KeyError, ValueError) as error:
            print(f"skip {repository}: {error}", file=sys.stderr)
            continue
        target = os.path.join(output, directory)
        os.makedirs(target, exist_ok=True)
        stored = 0
        for path in paths:
            try:
                body = get(f"https://raw.githubusercontent.com/{repository}/{commit}/{path}")
            except urllib.error.URLError as error:
                print(f"skip {repository}/{path}: {error}", file=sys.stderr)
                continue
            with open(os.path.join(target, os.path.basename(path)), "wb") as handle:
                handle.write(body.replace(b"\r\n", b"\n"))
            rows.append((directory, repository, commit, path, license_id))
            stored += 1
        if stored == 0:
            continue
        for name in LICENSE_NAMES:
            try:
                body = get(f"https://raw.githubusercontent.com/{repository}/{commit}/{name}")
            except urllib.error.URLError:
                continue
            with open(os.path.join(target, "LICENSE"), "wb") as handle:
                handle.write(body)
            break
    with open(os.path.join(output, "SOURCES.tsv"), "w", encoding="utf-8", newline="\n") as handle:
        handle.write("directory\trepository\tcommit\tpath\tlicense\n")
        for row in sorted(rows):
            handle.write("\t".join(row) + "\n")
    print(len(rows), "scripts")


if __name__ == "__main__":
    main()


# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
