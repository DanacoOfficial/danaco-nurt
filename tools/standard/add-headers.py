#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/standard/add-headers.py
# Responsibility:   Adds the producer header and footer to tracked files that lack them (preview and write modes).
# Dependencies:     git, python3 (standard library only), tools/standard/check-project-standard.py
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Uzupełnianie nagłówków i stopek producenta w plikach repozytorium.

Narzędzie używa tych samych reguł co kontrola `headers.required` z `check-project-standard.py`. Bez opcji `--write` tylko wypisuje plan zmian
(podgląd). Z opcją `--write` dopisuje brakujący nagłówek (trzy wiersze noty prawnej i pola Module, Responsibility, Dependencies, Author,
Version, License) oraz stopkę (trzy wiersze komentarza) w składni komentarza typu pliku. Plików z cudzą notą prawną nie zmienia i zgłasza je
do ręcznej poprawy. Pole Responsibility dostaje opis ogólny, który autor zmiany powinien doprecyzować. Kody wyjścia: 0 brak plików do
uzupełnienia, 1 są pliki do uzupełnienia (podgląd) albo pliki do ręcznej poprawy, 2 błąd wywołania.
"""
from __future__ import annotations

import argparse
import importlib.util
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.realpath(__file__))
sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location("check_project_standard", os.path.join(HERE, "check-project-standard.py"))
standard = importlib.util.module_from_spec(SPEC)
sys.modules["check_project_standard"] = standard
SPEC.loader.exec_module(standard)

CODE_EXTENSIONS = {".py", ".sh", ".bash", ".js", ".mjs", ".cjs", ".ts", ".mts", ".cts", ".jsx", ".tsx", ".go", ".rs", ".c", ".h", ".cpp", ".java", ".kt", ".swift", ".php", ".sql", ".lua", ".ps1", ".rb"}
YEAR_PLACEHOLDER = "@" * 2 + "YEAR" + "@" * 2


def responsibility(path: str) -> str:
    """Zwraca ogólny opis odpowiedzialności pliku według jego typu; autor zmiany powinien go doprecyzować."""
    name = os.path.basename(path)
    extension = os.path.splitext(name)[1].lower()
    if extension == ".md":
        return f"Documents {name}."
    if extension in CODE_EXTENSIONS:
        return f"Implements {os.path.splitext(name)[0]}."
    return f"Configures {name}."


def notice_lines(year: str) -> list[str]:
    """Zwraca trzy wiersze noty prawnej nagłówka."""
    return [f"Copyright (c) {year} Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.", standard.HEADER_LICENSE, standard.HEADER_CONTACT]


def field_lines(path: str, version: str) -> list[str]:
    """Zwraca wiersze pól nagłówka: pusty komentarz i sześć pól."""
    values = [("Module", path), ("Responsibility", responsibility(path)), ("Dependencies", "none"), ("Author", "Danaco Official"), ("Version", version),
              ("License", "see the LICENSE file or https://www.danaco-group.pl")]
    return [""] + [f"{name + ':':<18}{value}" for name, value in values]


def wrap(lines: list[str], syntax: tuple[str, str]) -> list[str]:
    """Owija treść w komentarze jednowierszowe składni typu pliku; pusty wiersz treści daje pusty komentarz."""
    empty = syntax[0].rstrip() + (" " + syntax[1].lstrip() if syntax[1] else "")
    return [f"{syntax[0]}{text}{syntax[1]}" if text else empty for text in lines]


def plan(path: str, text: str, year: str, version: str, allow_placeholder: bool) -> tuple[str | None, list[str]]:
    """Zwraca nową treść pliku (None, gdy zmiana nie jest możliwa albo niepotrzebna) oraz opis zmian; opis `ręcznie` oznacza plik do poprawy."""
    syntax = standard.comment_syntax(path)
    lines = text.splitlines()
    if syntax is None or not text.strip() or standard.is_generated_text(lines):
        return None, []
    problems = header_problems_for(path, text, allow_placeholder)
    if not problems:
        return None, []
    newline = "\r\n" if "\r\n" in text else "\n"
    start = standard.header_start(path, lines)
    notice_ok = not any(item.startswith("brak nagłówka") for item in problems)
    changes: list[str] = []
    if not notice_ok:
        first = standard.comment_body(lines[start], syntax) if start < len(lines) else None
        if first is not None and first.startswith("Copyright"):
            return None, ["ręcznie: plik ma cudzą albo niepełną notę prawną"]
        header = wrap(notice_lines(year) + field_lines(path, version), syntax)
        lines[start:start] = header + [""]
        changes.append("nagłówek")
    elif any(item.startswith("w nagłówku brak pól") for item in problems):
        lines[start + 3:start + 3] = wrap(field_lines(path, version), syntax)
        changes.append("pola nagłówka")
    if any(item.startswith("brak stopki") for item in problems):
        footer = wrap([notice_lines(year)[0], standard.HEADER_LICENSE, standard.FOOTER_CONTACT], syntax)
        while lines and not lines[-1].strip():
            lines.pop()
        lines += [""] + footer
        changes.append("stopka")
    return newline.join(lines) + newline, changes


def header_problems_for(path: str, text: str, allow_placeholder: bool) -> list[str]:
    """Zwraca wady nagłówka i stopki; w trybie szablonu rok może być znacznikiem miejsca na rok."""
    if not allow_placeholder:
        return standard.header_problems(path, text)
    return standard.header_problems(path, text.replace(YEAR_PLACEHOLDER, "2000"))


def read_raw(root: str, name: str) -> str | None:
    """Czyta plik bez tłumaczenia końców wierszy (zachowuje CRLF); zwraca None dla plików nieczytelnych, binarnych albo zbyt dużych."""
    full = os.path.join(root, name)
    try:
        if os.path.getsize(full) > standard.MAX_TEXT_BYTES:
            return None
        with open(full, encoding="utf-8", newline="") as stream:
            return stream.read()
    except (OSError, UnicodeDecodeError):
        return None


def tracked(root: str) -> list[str]:
    """Zwraca pliki śledzone przez git."""
    done = subprocess.run(["git", "-C", root, "ls-files", "-z"], capture_output=True, check=True)
    return [item.decode("utf-8", "surrogateescape") for item in done.stdout.split(b"\0") if item]


def main(argv: list[str] | None = None) -> int:
    """Funkcja main jest punktem wejścia narzędzia."""
    parser = argparse.ArgumentParser(description="Uzupełnia nagłówki i stopki producenta w plikach repozytorium (domyślnie tylko podgląd).")
    parser.add_argument("paths", nargs="*", help="pliki do uzupełnienia (domyślnie wszystkie śledzone)")
    parser.add_argument("--root", default="", help="katalog repozytorium (domyślnie korzeń repozytorium ze skryptem)")
    parser.add_argument("--write", action="store_true", help="zapisuje zmiany (bez tej opcji tylko podgląd)")
    parser.add_argument("--year", default=str(time.gmtime().tm_year), help="rok w nocie prawnej nowych nagłówków")
    parser.add_argument("--version", default="1.0.0", help="wersja w polu Version nowych nagłówków")
    parser.add_argument("--date", default=time.strftime("%Y-%m-%d", time.gmtime()), help="data w polu Version")
    parser.add_argument("--template", action="store_true", help="tryb szablonu: rok może być znacznikiem miejsca na rok")
    arguments = parser.parse_args(argv)
    root = os.path.realpath(arguments.root or standard.default_root())
    config = standard.load_config(os.path.join(root, standard.CONFIG_FILE))
    version = f"{arguments.version}, {arguments.date}"
    names = arguments.paths or tracked(root)
    planned = manual = 0
    for name in sorted(names):
        if standard.matches_any(name, config.header_exempt):
            continue
        text = read_raw(root, name)
        if text is None:
            continue
        updated, changes = plan(name, text, arguments.year, version, arguments.template)
        if not changes:
            continue
        if updated is None:
            manual += 1
            print(f"{name}: {', '.join(changes)}")
            continue
        planned += 1
        print(f"{name}: {', '.join(changes)}")
        if arguments.write:
            with open(os.path.join(root, name), "w", encoding="utf-8", newline="") as stream:
                stream.write(updated)
    verb = "uzupełniono" if arguments.write else "do uzupełnienia"
    print(f"nagłówki: {verb} {planned}, do ręcznej poprawy {manual}", file=sys.stderr)
    complete = manual == 0 and (planned == 0 or arguments.write)
    return 0 if complete else 1


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
