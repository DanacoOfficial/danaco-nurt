#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/verify/verify.py
# Responsibility:   Entry point of the project verification in a repository: passes the call to the danaco_verify package (command danaco-project-verify).
# Dependencies:     python3 (standard library), danaco_verify package (this repository or the command danaco-project-verify on PATH)
# Author:           Danaco Official
# Version:          0.1.9, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Weryfikacja projektu Danaco w repozytorium: skrypt przekazuje wywołanie pakietowi danaco_verify (polecenie danaco-project-verify) i nie zawiera własnych kontroli.

Pakiet jest szukany w kolejności: katalog `services/verify/src` tego repozytorium (repozytorium, które rozwija pakiet), potem polecenie
`danaco-project-verify` na PATH (na serwerze Danaco wskazuje wydanie produkcyjne serwera MCP). Bez pakietu skrypt kończy się kodem 2 z instrukcją.
Bez opcji `--root` i `--path` korzeniem jest repozytorium, w którym leży skrypt. Opcje i kody wyjścia: `python3 -I tools/verify/verify.py --help`."""
from __future__ import annotations

import os
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.realpath(__file__))
REPOSITORY = os.path.dirname(os.path.dirname(HERE))
PACKAGE = "danaco_verify"
COMMAND = "danaco-project-verify"
REPOSITORY_PACKAGE = os.path.join(REPOSITORY, "services", "verify", "src")
ROOT_OPTIONS = ("--root", "--path")


def holds_package(directory: str) -> bool:
    """Zwraca prawdę, gdy katalog zawiera pakiet danaco_verify z poleceniem."""
    return os.path.isfile(os.path.join(directory, PACKAGE, "cli.py"))


def with_root(argv: list[str]) -> list[str]:
    """Dopisuje `--root` z korzeniem repozytorium skryptu, gdy wywołanie nie wskazuje katalogu."""
    if any(item in ROOT_OPTIONS or item.startswith(tuple(option + "=" for option in ROOT_OPTIONS)) for item in argv):
        return argv
    return ["--root", REPOSITORY, *argv]


def run_package(directory: str, argv: list[str]) -> int:
    """Uruchamia polecenie pakietu z katalogu `directory` w tym procesie i zwraca jego kod wyjścia."""
    sys.path.insert(0, directory)
    from danaco_verify.cli import main as verify

    return verify(argv)


def main(argv: list[str] | None = None) -> int:
    """Funkcja main przekazuje argumenty pakietowi i zwraca jego kod wyjścia; brak pakietu daje kod 2."""
    arguments = with_root(list(sys.argv[1:] if argv is None else argv))
    if holds_package(REPOSITORY_PACKAGE):
        return run_package(REPOSITORY_PACKAGE, arguments)
    command = shutil.which(COMMAND)
    if command is not None:
        return subprocess.run([command, *arguments], check=False).returncode
    print(f"verify: brak pakietu {PACKAGE}: nie ma go w {REPOSITORY_PACKAGE} ani polecenia {COMMAND} na PATH; "
          f"dodaj do PATH uruchamiacz services/verify/bin/{COMMAND} z wydania serwera danaco-code-mcp", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
