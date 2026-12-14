#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/standard/check-project-standard.py
# Responsibility:   Layer 1 of the project standard checks: layout, names, phase documents, one-off scripts, untracked files, host paths.
# Dependencies:     git, python3 (standard library only)
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Kontrola zgodności repozytorium ze standardem projektu Danaco (warstwa 1).

Kontrola czyta wyłącznie wykaz plików git i drzewo robocze, nie używa sieci i nie zawiera ścieżek serwera. Konfiguracja leży w
`.github/project-standard.json`, wyjątki z uzasadnieniem w `.github/standard-exceptions.tsv`. Kody wyjścia: 0 brak naruszeń albo
tryb `report`, 1 naruszenia w trybie `block`, 2 błąd wywołania albo konfiguracji.
"""
from __future__ import annotations

import argparse
import fnmatch
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from typing import Callable, Iterable

STANDARD_VERSION = "1.3.0"
CONFIG_FILE = ".github/project-standard.json"
EXCEPTIONS_FILE = ".github/standard-exceptions.tsv"
MEMBERS_FILE = os.path.join(os.path.dirname(os.path.realpath(__file__)), "polish-members.txt")
MODES = ("report", "block")
MAX_TEXT_BYTES = 1_000_000
MAX_LISTED_UNTRACKED = 50

#: Składnia komentarza według rozszerzenia (początek, koniec); pliki bez komentarzy (na przykład JSON) nie podlegają regule nagłówka.
HASH_EXTENSIONS = {".py", ".sh", ".bash", ".toml", ".yaml", ".yml", ".ini", ".cfg", ".conf", ".ps1", ".rb", ".tf"}
MARKUP_EXTENSIONS = {".md", ".html", ".htm", ".xml", ".svg"}
SLASH_EXTENSIONS = {".js", ".mjs", ".cjs", ".ts", ".mts", ".cts", ".jsx", ".tsx", ".scss", ".go", ".rs", ".c", ".h", ".cpp", ".java", ".kt", ".swift", ".php"}
DASH_EXTENSIONS = {".sql", ".lua"}
HASH_FILE_NAMES = {".gitignore", ".gitattributes", ".editorconfig"}
HEADER_COPYRIGHT = re.compile(r"^Copyright \(c\) \d{4} Danaco Official \| Danaco Holding Group Sp\. z o\.o\. All rights reserved\.$")
HEADER_LICENSE = "Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl"
HEADER_CONTACT = "https://github.com/DanacoOfficial | support@danaco-group.pl"
FOOTER_CONTACT = "Support: support@danaco-group.pl"
#: Wzorce migracji bazy danych (Drizzle, Alembic, Flyway, Prisma, Rails, własne katalogi migrations): zastosowana migracja ma sumę kontrolną, więc nagłówka się do niej nie dodaje, a jej treści się nie zmienia.
MIGRATION_PATTERNS = ("migrations/**", "**/migrations/**", "drizzle/**", "**/drizzle/**", "alembic/**", "**/alembic/**", "flyway/**", "**/flyway/**", "db/migrate/**", "**/db/migrate/**")
#: Wzorce domyślnie wyłączone z reguły nagłówków: migracje, fixtures, dane testowe i pliki danych; wpisy `header_exempt` konfiguracji są dopisywane do tej listy.
DEFAULT_HEADER_EXEMPT = MIGRATION_PATTERNS + ("fixtures/**", "**/fixtures/**", "testdata/**", "**/testdata/**", "test-data/**", "**/test-data/**", "seed/**", "**/seed/**", "seeds/**", "**/seeds/**",
                                              "__snapshots__/**", "**/__snapshots__/**", "*.csv", "**/*.csv", "*.tsv", "**/*.tsv", "*.ndjson", "**/*.ndjson", "*.jsonl", "**/*.jsonl")
HEADER_FIELDS = ("Module", "Responsibility", "Dependencies", "Author", "Version", "License")
GENERATED_MARKER = re.compile(r"@generated\b|Code generated .* DO NOT EDIT|Plik wygenerowany|Wygenerowano automatycznie|Nie edytuj ręcznie", re.IGNORECASE)
GENERATED_SCAN_LINES = 12
MINIFIED_LINE_LENGTH = 3000
CODING_LINE = re.compile(r"^[ \t\f]*#.*?coding[:=][ \t]*[-\w.]+")

#: Katalogi wymagane przez profil (standard projektów, rozdział 2.3); alternatywa w krotce oznacza „jeden z”. Wartości profili są nazwami ustalonymi przez Danaco Official jako dane (właściwość `profil` repozytorium), więc znacznik nazwy-ok nie oznacza nazwy do zmiany.
ARCHIVE_PROFILE = "archiwum"  # nazwy-ok
PROFILES: dict[str, tuple] = {
    "aplikacja": ("apps", "deploy", "docs", "tests"),
    "usluga": ("services", "deploy", "docs", "tests"),
    "wieloskladnikowy": ("apps", "services", "packages", "contracts", "deploy", "docs", "tests"),
    "biblioteka": (("packages", "crates"), "docs", "tests"),
    "konfiguracja": ("docs", "tests"),
    ARCHIVE_PROFILE: (),
}
REQUIRED_FILES = ("README.md", "CONTRIBUTING.md", "SECURITY.md", "CHANGELOG.md", "LICENSE", ".gitignore", ".github/CODEOWNERS")
ROOT_DIRECTORIES = {"apps", "services", "packages", "crates", "contracts", "databases", "tests", "docs", "design", "deploy", "tools",
                    ".github", ".githooks"}
ROOT_FILES = {"README.md", "CONTRIBUTING.md", "SECURITY.md", "CHANGELOG.md", "LICENSE", "NOTICE", "CODE_OF_CONDUCT.md", "SUPPORT.md",
              ".gitignore", ".gitattributes", ".editorconfig", ".env.example"}
ROOT_TOOLCHAIN = re.compile(
    r"^(?:package\.json|package-lock\.json|pnpm-lock\.yaml|pnpm-workspace\.yaml|yarn\.lock|bun\.lockb?|tsconfig[\w.-]*\.json|"
    r"Cargo\.(?:toml|lock)|rust-toolchain(?:\.toml)?|rustfmt\.toml|go\.(?:mod|sum|work|work\.sum)|pyproject\.toml|uv\.lock|"
    r"requirements[\w.-]*\.txt|Makefile|justfile|Dockerfile|compose\.ya?ml|\.dockerignore|\.cargo|"
    r"\.(?:gitleaks\.toml|gitleaksignore|shellcheckrc|nvmrc|node-version|tool-versions|npmrc|prettierrc[\w.]*|prettierignore|"
    r"eslintrc[\w.]*|eslintignore)|"
    r"(?:eslint|prettier|vite|vitest|next|tailwind|postcss|playwright|jest)\.config\.(?:js|mjs|cjs|ts))$")
WELL_KNOWN_NAMES = re.compile(
    r"^(?:README|LICENSE|LICENCE|NOTICE|CHANGELOG|CONTRIBUTING|SECURITY|SUPPORT|CODE_OF_CONDUCT|CODEOWNERS|COPYING|AUTHORS|"
    r"Makefile|Dockerfile|Jenkinsfile|Cargo|ISSUE_TEMPLATE|PULL_REQUEST_TEMPLATE|DISCUSSION_TEMPLATE)(?:[.\w-]*)$")
SCRIPT_EXTENSIONS = {"sh", "bash", "zsh", "ps1", "bat", "cmd"}
SHEBANG_EXTENSIONS = {"py", "js", "mjs", "cjs", "rb", "pl", ""}
SCRIPT_LOCATIONS = re.compile(r"^(?:tools/|\.githooks/|deploy/steps/|(?:.*/)?scripts/|(?:.*/)?tests?/|(?:.*/)?test-suite/)")
DOCUMENT_EXTENSIONS = {".md", ".txt", ".rst"}
TRANSIENT_EXTENSIONS = {".bak", ".old", ".orig", ".tmp", ".log", ".out", ".swp", ".rej"}
TRANSIENT_TOKENS = {"tmp", "temp", "scratch", "draft", "drafts", "notes", "copy", "kopia"}
TRANSIENT_ALLOWED = {"release-notes"}
#: Ścieżka hosta to segment ścieżki bezwzględnej: ukośnik stoi na początku wiersza albo po białym znaku, cudzysłowie, `=`, `:`, nawiasie lub przecinku, ale nie po znaku nazwy
#: (część adresu URL albo nazwy domeny) ani po innym ukośniku (`//domena`).
PATH_START = r"(?:^|(?<=[\s\"'`=:(\[,{<]))"
HOST_PATTERNS = (
    re.compile(PATH_START + r"/danaco-nexus(?![\w-])"), re.compile(PATH_START + r"/etc/danaco(?![\w-])"), re.compile(PATH_START + r"/srv/"),
    re.compile(PATH_START + r"/danaco-users(?![\w-])"),
    re.compile(PATH_START + r"/home/[a-z][\w.-]*/[\w.~-]"), re.compile(PATH_START + r"/root/"),
    re.compile(r"(?<![\w/.-])danaco-(?:nexus|server|kvm-gra2)(?![\w.-])"))
HOST_GREP = r"/danaco-nexus|/etc/danaco|/srv/|/danaco-users|/home/[a-z]|/root/|danaco-(nexus|server|kvm-gra2)"
IGNORE_MARKER = "standard-ok"

PHASE_NAME_PATTERNS = (
    ("raport, stan, plan, protokół albo kontrola na początku nazwy", re.compile(r"^(?:raport|stan|plan|protokol|kontrola)(?:[-_.]|$)")),
    ("brief albo zlecenie na początku nazwy", re.compile(r"^(?:brief|zlecenie)")),
    ("człon etap w nazwie", re.compile(r"(?:^|[-_.])etap(?![a-z])")),
    ("data w nazwie", re.compile(r"(?<!\d)20\d{2}[-_.]?(?:0[1-9]|1[0-2])[-_.]?(?:0[1-9]|[12]\d|3[01])(?!\d)(?![-_]\d+(?:[-_.]|$))")),
)
PHASE_LOG_LINE = re.compile(
    r"^\s*(?:[-*+>|]\s*)*\[?(?:\d{4}-\d{2}-\d{2}[ T])?(?:[01]?\d|2[0-3]):[0-5]\d(?::[0-5]\d)?\]?(?=[\s|\]-]|$)")
PHASE_WORDS = re.compile(r"\bw toku\b", re.IGNORECASE)
PHASE_MIN_LINES = 3
ASCII_FOLD = str.maketrans("ąćęłńóśźż", "acelnoszz")
#: Rozszerzenia, w których język wiąże nazwę pliku z nazwą klasy (wielkie litery są wymogiem języka, nie wyborem nazwy).
CASE_LANGUAGE_EXTENSIONS = {".kt", ".kts", ".java", ".swift", ".cs", ".m", ".mm"}
#: Nazwy narzucone przez narzędzia i frameworki są zwolnione z reguły wielkości liter.
CASE_FRAMEWORK_NAMES = {"androidTest", "AndroidManifest.xml", "CMakeLists.txt", "Package.swift", "Podfile", "Gemfile", "Rakefile", "Pipfile",
                        "Procfile", "Vagrantfile", "WORKSPACE", "BUILD", "OWNERS"}
CASE_ROUTE_SEGMENT = re.compile(r"^[\[(@].*[\])]$")
HISTORY_STEMS = {"changelog", "history", "release-notes", "releases"}
NAME_FORM = re.compile(r"^[._]{0,2}[a-z0-9][a-z0-9._-]*$")


@dataclass(frozen=True)
class Violation:
    rule: str
    path: str
    line: int
    message: str
    fix: str


@dataclass(frozen=True)
class Entry:
    path: str
    mode: str


@dataclass
class Config:
    profile: str
    mode: str = "block"
    host_independent: bool = False
    root_allow: list[str] = field(default_factory=list)
    case_exempt: list[str] = field(default_factory=list)
    header_exempt: list[str] = field(default_factory=list)


@dataclass
class Context:
    root: str
    config: Config
    all_entries: list[Entry]
    entries: list[Entry]
    members: set[str]
    staged: bool

    def run_git(self, *arguments: str) -> bytes:
        done = subprocess.run(["git", *arguments], cwd=self.root, capture_output=True, check=False,
                              env=git_environment(self.root))
        if done.returncode not in (0, 1):
            raise ConfigError(f"git {arguments[0]}: {done.stderr.decode('utf-8', 'replace').strip()}")
        return done.stdout


class ConfigError(Exception):
    """Błąd konfiguracji albo wywołania; kończy kontrolę kodem 2."""


def git_environment(root: str) -> dict[str, str]:
    """Środowisko git bez blokad indeksu i z zaufanym katalogiem repozytorium (kontrola może działać z konta innego niż konto pliku katalogu repozytorium)."""
    return {**environment_without_git_location(), "GIT_OPTIONAL_LOCKS": "0", "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "safe.directory", "GIT_CONFIG_VALUE_0": root}


def fold(text: str) -> str:
    return text.lower().translate(ASCII_FOLD)


def tokens(name: str) -> list[str]:
    return [item for item in re.split(r"[^a-z0-9]+", fold(name)) if item]


def load_members(path: str = MEMBERS_FILE) -> set[str]:
    with open(path, encoding="utf-8") as stream:
        return {line.strip() for line in stream if line.strip() and not line.startswith("#")}


def load_config(path: str) -> Config:
    try:
        with open(path, encoding="utf-8") as stream:
            data = json.load(stream)
    except (OSError, json.JSONDecodeError) as error:
        raise ConfigError(f"konfiguracja {path}: {error}") from error
    if data.get("profile") not in PROFILES:
        raise ConfigError(f"konfiguracja {path}: profil musi być jednym z {', '.join(PROFILES)}")
    if data.get("mode", "block") not in MODES:
        raise ConfigError(f"konfiguracja {path}: tryb musi być jednym z {', '.join(MODES)}")
    return Config(profile=data["profile"], mode=data.get("mode", "block"), host_independent=bool(data.get("host_independent", False)),
                  root_allow=list(data.get("root_allow", [])), case_exempt=list(data.get("case_exempt", [])),
                  header_exempt=list(DEFAULT_HEADER_EXEMPT) + list(data.get("header_exempt", [])))


def load_exceptions(path: str) -> list[tuple[str, str]]:
    """Czyta wyjątki: reguła, wzorzec ścieżki, uzasadnienie; wiersz bez uzasadnienia jest błędem konfiguracji."""
    result: list[tuple[str, str]] = []
    if not os.path.isfile(path):
        return result
    with open(path, encoding="utf-8") as stream:
        for number, raw in enumerate(stream, start=1):
            line = raw.rstrip("\n")
            if not line.strip() or line.startswith("#"):
                continue
            columns = line.split("\t")
            if len(columns) != 3 or not all(column.strip() for column in columns):
                raise ConfigError(f"{path}, wiersz {number}: wymagane trzy kolumny: reguła, wzorzec ścieżki, uzasadnienie")
            result.append((columns[0].strip(), columns[1].strip()))
    return result


def excepted(exceptions: list[tuple[str, str]], violation: Violation) -> bool:
    for rule, pattern in exceptions:
        if rule not in (violation.rule, violation.rule.split(".")[0] + ".*", "*"):
            continue
        if fnmatch.fnmatch(violation.path, pattern):
            return True
        if pattern.endswith("/**") and violation.path.startswith(pattern[:-2]):
            return True
    return False


def matches_any(path: str, patterns: Iterable[str]) -> bool:
    return any(fnmatch.fnmatch(path, pattern) or (pattern.endswith("/**") and path.startswith(pattern[:-2])) for pattern in patterns)


def read_entries(root: str) -> list[Entry]:
    done = subprocess.run(["git", "ls-files", "-s", "-z"], cwd=root, capture_output=True, check=False,
                          env=git_environment(root))
    if done.returncode != 0:
        raise ConfigError("git ls-files: " + done.stderr.decode("utf-8", "replace").strip())
    entries: list[Entry] = []
    for record in done.stdout.split(b"\0"):
        if not record:
            continue
        meta, _, path = record.partition(b"\t")
        mode = meta.split(b" ")[0].decode("ascii")
        if mode != "120000" and mode != "160000":
            entries.append(Entry(path.decode("utf-8", "surrogateescape"), mode))
    return entries


def staged_paths(root: str) -> set[str]:
    done = subprocess.run(["git", "diff", "--cached", "--name-only", "--diff-filter=ACMR", "-z"], cwd=root, capture_output=True,
                          check=False, env=git_environment(root))
    return {item.decode("utf-8", "surrogateescape") for item in done.stdout.split(b"\0") if item}


def rule_required(ctx: Context) -> list[Violation]:
    """Reguła layout.required sprawdza katalogi i pliki wymagane przez profil."""
    paths = {entry.path for entry in ctx.all_entries}
    directories = {path.split("/")[0] for path in paths if "/" in path}
    found: list[Violation] = []
    for requirement in PROFILES[ctx.config.profile]:
        alternatives = requirement if isinstance(requirement, tuple) else (requirement,)
        if not any(item in directories for item in alternatives):
            found.append(Violation("layout.required", "/".join(alternatives), 0,
                                   f"brak katalogu wymaganego przez profil {ctx.config.profile}: {' albo '.join(alternatives)}",
                                   "Dodaj katalog z plikiem README.md opisującym jego rolę."))
    files = REQUIRED_FILES if ctx.config.profile != ARCHIVE_PROFILE else ("README.md",)
    for name in files:
        if name not in paths:
            found.append(Violation("layout.required", name, 0, f"brak pliku wymaganego przez standard projektu: {name}",
                                   "Dodaj plik według szablonu repozytorium Danaco."))
    return found


def rule_root_entries(ctx: Context) -> list[Violation]:
    """Reguła layout.root-entries dopuszcza w korzeniu wyłącznie wpisy ze wzorca profilu, narzędzi i listy root_allow."""
    seen: dict[str, bool] = {}
    for entry in ctx.all_entries:
        first, separator, _ = entry.path.partition("/")
        seen[first] = seen.get(first, False) or bool(separator)
    found: list[Violation] = []
    for name, is_directory in sorted(seen.items()):
        allowed = (name in ROOT_DIRECTORIES) if is_directory else (name in ROOT_FILES)
        if allowed or ROOT_TOOLCHAIN.match(name) or matches_any(name, ctx.config.root_allow):
            continue
        kind = "katalog" if is_directory else "plik"
        found.append(Violation("layout.root-entries", name, 0, f"{kind} {name} w korzeniu repozytorium nie należy do wzorca profilu",
                               "Przenieś zawartość do katalogu ze wzorca (docs, tools, deploy, apps, services, packages) albo usuń; "
                               "wyjątek wpisz do root_allow z uzasadnieniem w standard-exceptions.tsv."))
    return found


NESTING = (
    (re.compile(r"^docs/(?:.*/)?docs/"), "zagnieżdżony katalog docs wewnątrz docs"),
    (re.compile(r"^deploy/(?:.*/)?deploy/"), "zagnieżdżony katalog deploy wewnątrz deploy"),
    (re.compile(r"^deploy/systemd/"), "katalog deploy/systemd (jednostki systemd należą do repozytorium konfiguracji serwera)"),
)


def rule_nesting(ctx: Context) -> list[Violation]:
    """Reguła layout.nesting zakazuje zagnieżdżeń docs/**/docs, deploy/**/deploy i deploy/systemd."""
    found: list[Violation] = []
    reported: set[str] = set()
    for entry in ctx.entries:
        for pattern, description in NESTING:
            match = pattern.match(entry.path)
            if match and match.group(0) not in reported:
                reported.add(match.group(0))
                found.append(Violation("layout.nesting", match.group(0).rstrip("/"), 0, f"{description}: {entry.path}",
                                       "Spłaszcz układ: dokumenty w docs/<temat>/, przepis wydania w deploy/."))
    return found


def rule_language(ctx: Context) -> list[Violation]:
    """Reguła naming.language wymaga angielskich członów nazw plików i katalogów (osadzony wykaz członów polskich)."""
    found: list[Violation] = []
    reported: set[str] = set()
    for entry in ctx.entries:
        parts = entry.path.split("/")
        for index, part in enumerate(parts):
            prefix = "/".join(parts[: index + 1])
            if prefix in reported:
                continue
            stem = part if index < len(parts) - 1 else os.path.splitext(part)[0]
            polish = [item for item in tokens(stem) if item in ctx.members]
            if polish:
                reported.add(prefix)
                found.append(Violation("naming.language", prefix, 0, f"nazwa {prefix} zawiera człon polski: {', '.join(polish)}",
                                       "Nadaj nazwę po angielsku według funkcji elementu (nazwy plików i katalogów są angielskie)."))
    return found


def rule_case(ctx: Context) -> list[Violation]:
    """Reguła naming.case dopuszcza w nazwach małe litery, cyfry, myślniki i kropki, bez spacji i znaków spoza ASCII."""
    found: list[Violation] = []
    reported: set[str] = set()
    for entry in ctx.entries:
        parts = entry.path.split("/")
        for index, part in enumerate(parts):
            prefix = "/".join(parts[: index + 1])
            if (prefix in reported or NAME_FORM.match(part) or WELL_KNOWN_NAMES.match(part) or part in CASE_FRAMEWORK_NAMES
                    or CASE_ROUTE_SEGMENT.match(part) or matches_any(prefix, ctx.config.case_exempt)
                    or (index == len(parts) - 1 and os.path.splitext(part)[1].lower() in CASE_LANGUAGE_EXTENSIONS)):
                continue
            reported.add(prefix)
            found.append(Violation("naming.case", prefix, 0, f"nazwa {part} nie ma postaci małych liter, cyfr, myślników i kropek",
                                   "Zapisz nazwę małymi literami ASCII ze słowami rozdzielonymi myślnikiem."))
    return found


def rule_transient_extension(ctx: Context) -> list[Violation]:
    """Reguła transient.extension zgłasza pliki *.bak, *.old, *.orig, *.tmp, *.log i *.out, które nie należą do repozytorium."""
    return [Violation("transient.extension", entry.path, 0, f"plik {entry.path} ma rozszerzenie pliku tymczasowego albo kopii",
                      "Usuń plik; kopię zastępuje historia git, wynik działania programu leży poza repozytorium.")
            for entry in ctx.entries if os.path.splitext(entry.path)[1].lower() in TRANSIENT_EXTENSIONS or entry.path.endswith("~")]


def rule_transient_name(ctx: Context) -> list[Violation]:
    """Reguła transient.name zgłasza nazwy robocze: tmp, scratch, draft, notes, test1, copy i kopia."""
    found: list[Violation] = []
    reported: set[str] = set()
    for entry in ctx.entries:
        parts = entry.path.split("/")
        for index, part in enumerate(parts):
            prefix = "/".join(parts[: index + 1])
            stem = part if index < len(parts) - 1 else os.path.splitext(part)[0]
            if prefix in reported or fold(stem) in TRANSIENT_ALLOWED:
                continue
            words = tokens(stem)
            working = [item for item in words if item in TRANSIENT_TOKENS or re.fullmatch(r"test\d+", item)]
            if working or re.search(r"\(\d+\)", part):
                reported.add(prefix)
                found.append(Violation("transient.name", prefix, 0, f"nazwa {prefix} jest nazwą roboczą ({', '.join(working) or '(1)'})",
                                       "Nadaj nazwę według funkcji pliku albo usuń plik."))
    return found


def read_text(root: str, path: str) -> str | None:
    full = os.path.join(root, path)
    try:
        if os.path.getsize(full) > MAX_TEXT_BYTES:
            return None
        with open(full, encoding="utf-8", errors="replace") as stream:
            return stream.read()
    except OSError:
        return None


def prose_lines(text: str) -> list[tuple[int, str]]:
    """Funkcja zwraca wiersze prozy bez bloków kodu i bez wierszy z oznaczeniem standard-ok."""
    result: list[tuple[int, str]] = []
    fence = ""
    for number, line in enumerate(text.splitlines(), start=1):
        opening = re.match(r"^\s*(`{3,}|~{3,})", line)
        if fence:
            if line.strip().startswith(fence):
                fence = ""
            continue
        if opening:
            fence = opening.group(1)
            continue
        if IGNORE_MARKER not in line:
            result.append((number, line))
    return result


def rule_phase_document(ctx: Context) -> list[Violation]:
    """Reguła docs.phase-document zgłasza dokumenty fazowe: raport, stan, plan, brief, zlecenie, protokół, nazwy z datą i dziennik z godzinami."""
    found: list[Violation] = []
    for entry in ctx.entries:
        extension = os.path.splitext(entry.path)[1].lower()
        if extension not in DOCUMENT_EXTENSIONS:
            continue
        stem = fold(os.path.splitext(os.path.basename(entry.path))[0])
        reasons = [description for description, pattern in PHASE_NAME_PATTERNS if pattern.search(stem)]
        line_number = 1
        text = read_text(ctx.root, entry.path)
        if text is not None:
            if any(IGNORE_MARKER in line for line in text.splitlines()[:5]):
                reasons = []
            prose = [] if stem in HISTORY_STEMS else prose_lines(text)
            hours = [number for number, line in prose if PHASE_LOG_LINE.match(line)]
            phases = [number for number, line in prose if PHASE_WORDS.search(line)]
            if len(hours) >= PHASE_MIN_LINES:
                reasons.append(f"dziennik z godzinami ({len(hours)} wierszy zaczynających się od godziny)")
                line_number = hours[0]
            if len(phases) >= PHASE_MIN_LINES:
                reasons.append(f"opis przebiegu prac ({len(phases)} wierszy ze zwrotem „w toku”)")
        if reasons:
            found.append(Violation("docs.phase-document", entry.path, line_number, f"plik {entry.path} ma cechy dokumentu fazowego: " + "; ".join(reasons),
                                   "Dokumenty fazowe powstają poza repozytorium; dokument stały opisuje stan bieżący."))
    return found


def is_script(ctx: Context, entry: Entry) -> bool:
    extension = os.path.splitext(entry.path)[1].lower().lstrip(".")
    if extension in SCRIPT_EXTENSIONS or entry.mode == "100755":
        return True
    if extension in SHEBANG_EXTENSIONS:
        try:
            with open(os.path.join(ctx.root, entry.path), "rb") as stream:
                return stream.read(2) == b"#!"
        except OSError:
            return False
    return False


def rule_unreferenced_script(ctx: Context) -> list[Violation]:
    """Reguła scripts.unreferenced zgłasza skrypt poza tools/, scripts/, deploy/steps/, .githooks/ i tests/, do którego nic się nie odwołuje."""
    candidates = [entry for entry in ctx.entries if not SCRIPT_LOCATIONS.match(entry.path) and is_script(ctx, entry)]
    if not candidates:
        return []
    names = sorted({entry.path for entry in candidates} | {os.path.basename(entry.path) for entry in candidates})
    referenced: set[str] = set()
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".txt") as patterns:
        patterns.write("\n".join(names) + "\n")
        patterns.flush()
        output = ctx.run_git("grep", "-I", "-o", "-F", "-f", patterns.name, "--", ".")
    for record in output.decode("utf-8", "surrogateescape").splitlines():
        source, _, hit = record.partition(":")
        for entry in candidates:
            if source != entry.path and hit in (entry.path, os.path.basename(entry.path)):
                referenced.add(entry.path)
    return [Violation("scripts.unreferenced", entry.path, 0, f"skrypt {entry.path} leży poza tools/, scripts/, deploy/steps/ i .githooks/, a nic się do niego nie odwołuje",
                      "Usuń skrypt jednorazowy albo przenieś go do tools/ i wskaż w README, workflow lub przepisie wydania.")
            for entry in candidates if entry.path not in referenced]


def rule_untracked(ctx: Context) -> list[Violation]:
    """Reguła worktree.untracked zgłasza pliki nieśledzone i niezignorowane w drzewie roboczym."""
    output = ctx.run_git("status", "--porcelain=v1", "--untracked-files=all", "-z")
    paths = [record[3:].decode("utf-8", "surrogateescape") for record in output.split(b"\0") if record.startswith(b"?? ")]
    found = [Violation("worktree.untracked", path, 0, f"plik {path} jest nieśledzony i niezignorowany",
                       "Dodaj plik do repozytorium, wpisz go do .gitignore albo usuń.") for path in paths[:MAX_LISTED_UNTRACKED]]
    if len(paths) > MAX_LISTED_UNTRACKED:
        found.append(Violation("worktree.untracked", ".", 0, f"łącznie {len(paths)} plików nieśledzonych (wypisano {MAX_LISTED_UNTRACKED})",
                               "Usuń pliki robocze z drzewa roboczego."))
    return found


def rule_host_paths(ctx: Context) -> list[Violation]:
    """Reguła host.paths zakazuje w repozytoriach globalnych ścieżek hosta, nazw serwerów i katalogów kont."""
    if not ctx.config.host_independent:
        return []
    arguments = ["grep", "-I", "-n", "-E", HOST_GREP, "--"]
    scope = [entry.path for entry in ctx.entries] if ctx.staged else ["."]
    output = ctx.run_git(*arguments, *scope) if scope else b""
    found: list[Violation] = []
    for record in output.decode("utf-8", "surrogateescape").splitlines():
        path, _, rest = record.partition(":")
        number, _, text = rest.partition(":")
        if IGNORE_MARKER in text or path.startswith("tools/standard/"):
            continue
        for pattern in HOST_PATTERNS:
            if pattern.search(text):
                found.append(Violation("host.paths", path, int(number) if number.isdigit() else 0,
                                       f"plik {path} zawiera ścieżkę lub nazwę hosta serwera: {pattern.search(text).group(0)}",
                                       "Repozytorium globalne nie zawiera ścieżek serwera; przenieś wartość do konfiguracji środowiska."))
                break
    return found


def comment_syntax(path: str) -> tuple[str, str] | None:
    """Funkcja zwraca składnię komentarza jednowierszowego (początek, koniec) według typu pliku albo None dla formatu bez komentarzy."""
    name = os.path.basename(path)
    extension = os.path.splitext(name)[1].lower()
    if extension in HASH_EXTENSIONS or name in HASH_FILE_NAMES:
        return "# ", ""
    if extension in MARKUP_EXTENSIONS:
        return "<!-- ", " -->"
    if extension in SLASH_EXTENSIONS:
        return "// ", ""
    if extension == ".css":
        return "/* ", " */"
    if extension in DASH_EXTENSIONS:
        return "-- ", ""
    return None


def comment_body(line: str, syntax: tuple[str, str]) -> str | None:
    """Funkcja zwraca treść wiersza będącego komentarzem w danej składni (bez znaczników) albo None dla innego wiersza."""
    opening, closing = syntax[0].strip(), syntax[1].strip()
    text = line.strip()
    if not text.startswith(opening) or (closing and not text.endswith(closing)):
        return None
    return text[len(opening):len(text) - len(closing)].strip()


def header_start(path: str, lines: list[str]) -> int:
    """Funkcja zwraca indeks wiersza, od którego ma być nagłówek: po shebangu, wierszu kodowania, bloku front matter, DOCTYPE i deklaracji XML."""
    extension = os.path.splitext(path)[1].lower()
    first = lines[0] if lines else ""
    index = 1 if first.startswith("#!") and extension not in MARKUP_EXTENSIONS and extension != ".css" else 0
    line = lines[index] if index < len(lines) else ""
    if extension == ".py" and CODING_LINE.match(line):
        return index + 1
    if extension == ".php" and line.lstrip().startswith("<?php"):
        return index + 1
    if extension == ".md" and first.strip() == "---":
        for position in range(1, len(lines)):
            if lines[position].strip() in ("---", "..."):
                return position + 1
        return 0
    if extension in (".html", ".htm") and first.lstrip().lower().startswith("<!doctype"):
        return 1
    if extension in (".xml", ".svg") and first.lstrip().startswith("<?xml"):
        return 1
    return index


def is_generated_text(lines: list[str]) -> bool:
    """Funkcja rozpoznaje plik wygenerowany (znacznik w pierwszych wierszach) albo zminimalizowany (wiersz dłuższy niż limit)."""
    if any(GENERATED_MARKER.search(line) for line in lines[:GENERATED_SCAN_LINES]):
        return True
    return any(len(line) > MINIFIED_LINE_LENGTH for line in lines)


def header_problems(path: str, text: str) -> list[str]:
    """Funkcja zwraca wady nagłówka i stopki pliku: pusta lista oznacza zgodność, a plik pusty, wygenerowany albo bez komentarzy jest pomijany."""
    syntax = comment_syntax(path)
    lines = text.splitlines()
    if syntax is None or not text.strip() or is_generated_text(lines):
        return []
    start = header_start(path, lines)
    block: list[str] = []
    for line in lines[start:]:
        body = comment_body(line, syntax)
        if body is None:
            break
        block.append(body)
    problems: list[str] = []
    notice = (block + ["", "", ""])[:3]
    if not HEADER_COPYRIGHT.match(notice[0]) or notice[1] != HEADER_LICENSE or notice[2] != HEADER_CONTACT:
        problems.append("brak nagłówka producenta (trzy wiersze noty prawnej na początku pliku)")
    else:
        names = {item.split(":", 1)[0].strip() for item in block[3:] if ":" in item}
        missing = [name for name in HEADER_FIELDS if name not in names]
        if missing:
            problems.append("w nagłówku brak pól: " + ", ".join(missing))
    last = [comment_body(line, syntax) or "" for line in [item for item in lines if item.strip()][-3:]]
    if len(last) < 3 or not HEADER_COPYRIGHT.match(last[0]) or last[1] != HEADER_LICENSE or last[2] != FOOTER_CONTACT:
        problems.append("brak stopki producenta (trzy wiersze komentarza na końcu pliku)")
    return problems


def rule_headers(ctx: Context) -> list[Violation]:
    """Reguła headers.required wymaga nagłówka i stopki producenta w plikach źródłowych, skryptach, konfiguracjach z komentarzami i dokumentach."""
    found: list[Violation] = []
    for entry in ctx.entries:
        if comment_syntax(entry.path) is None or matches_any(entry.path, ctx.config.header_exempt):
            continue
        text = read_text(ctx.root, entry.path)
        if text is None:
            continue
        for problem in header_problems(entry.path, text):
            found.append(Violation("headers.required", entry.path, 1, f"plik {entry.path}: {problem}",
                                   "Uzupełnij nagłówek i stopkę poleceniem tools/standard/add-headers.py --write albo wpisz plik do header_exempt w konfiguracji."))
    return found


def is_migration(path: str) -> bool:
    """Rozpoznaje plik migracji bazy danych po katalogu (migrations, drizzle, alembic, flyway, db/migrate); dokumenty Markdown nie są migracjami."""
    return not path.endswith(".md") and matches_any(path, MIGRATION_PATTERNS)


def migration_references(ctx: Context) -> list[str]:
    """Zwraca punkty odniesienia zastosowanych migracji: origin/main i najnowszy tag wydania scalony z HEAD (brak commitów albo tagów daje pustą listę)."""
    if not ctx.run_git("rev-parse", "--verify", "--quiet", "HEAD").strip():
        return []
    references = []
    if ctx.run_git("rev-parse", "--verify", "--quiet", "origin/main^{commit}").strip():
        references.append("origin/main")
    tags = ctx.run_git("tag", "--merged", "HEAD", "--sort=-creatordate").decode("utf-8", "replace").split()
    if tags:
        references.append(tags[0])
    return references


def first_changed_line(diff: str) -> int:
    """Zwraca numer pierwszego zmienionego wiersza nowej wersji pliku z różnicy w formacie unified (1, gdy zmiana tylko usuwa wiersze)."""
    match = re.search(r"^@{2} -\S+ \+(\d+)", diff, re.MULTILINE)
    return max(1, int(match.group(1))) if match else 1


def rule_applied_migrations(ctx: Context) -> list[Violation]:
    """Reguła migrations.applied-changed: treść migracji istniejącej w poprzednim tagu wydania albo w origin/main nie może się zmienić (zastosowana migracja ma sumę kontrolną), a plik nie może zniknąć."""
    candidates = [entry.path for entry in ctx.entries if is_migration(entry.path)]
    references = migration_references(ctx) if candidates or not ctx.staged else []
    found: list[Violation] = []
    for reference in references:
        for path in candidates:
            if not ctx.run_git("ls-tree", "--name-only", reference, "--", path).strip():
                continue
            diff = ctx.run_git("diff", "--unified=0", "--no-color", reference, "--", path).decode("utf-8", "replace")
            if diff.strip():
                found.append(Violation("migrations.applied-changed", path, first_changed_line(diff), f"migracja {path} istnieje w {reference} i została zmieniona; zastosowana migracja ma sumę kontrolną, więc zmiana jej treści blokuje wdrożenie",
                                       f"Przywróć treść poleceniem git checkout {reference} -- {path} i dodaj nową migrację z potrzebną zmianą; migracji nie zmienia się po zastosowaniu."))
        if ctx.staged:
            continue
        listed = ctx.run_git("ls-tree", "-r", "--name-only", reference).decode("utf-8", "replace").splitlines()
        for path in sorted(item for item in listed if is_migration(item) and not os.path.exists(os.path.join(ctx.root, item))):
            found.append(Violation("migrations.applied-changed", path, 1, f"migracja {path} istnieje w {reference}, a w drzewie roboczym jej nie ma",
                                   f"Przywróć plik poleceniem git checkout {reference} -- {path}; zastosowanej migracji się nie usuwa."))
    return found


#: Reguły w kolejności wykonania; „staged” oznacza udział w kontroli przed commitem (szybki podzbiór).
RULES: tuple[tuple[str, bool, Callable[[Context], list[Violation]]], ...] = (
    ("layout.required", False, rule_required),
    ("layout.root-entries", False, rule_root_entries),
    ("layout.nesting", True, rule_nesting),
    ("naming.language", True, rule_language),
    ("naming.case", True, rule_case),
    ("transient.extension", True, rule_transient_extension),
    ("transient.name", True, rule_transient_name),
    ("docs.phase-document", True, rule_phase_document),
    ("scripts.unreferenced", True, rule_unreferenced_script),
    ("worktree.untracked", False, rule_untracked),
    ("host.paths", True, rule_host_paths),
    ("headers.required", True, rule_headers),
    ("migrations.applied-changed", True, rule_applied_migrations),
)


def run(root: str, config: Config, exceptions: list[tuple[str, str]], staged: bool, members: set[str]) -> tuple[list[Violation], dict[str, float]]:
    all_entries = read_entries(root)
    entries = all_entries
    if staged:
        names = staged_paths(root)
        entries = [entry for entry in all_entries if entry.path in names]
    ctx = Context(root, config, all_entries, entries, members, staged)
    violations: list[Violation] = []
    timing: dict[str, float] = {}
    for rule_id, in_staged, function in RULES:
        if staged and not in_staged:
            continue
        started = time.perf_counter()
        violations.extend(item for item in function(ctx) if not excepted(exceptions, item))
        timing[rule_id] = (time.perf_counter() - started) * 1000
    return violations, timing


GIT_LOCATION_VARIABLES = ("GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_PREFIX", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES")


def environment_without_git_location() -> dict[str, str]:
    """Funkcja zwraca środowisko bez zmiennych, którymi hook git wskazuje katalog repozytorium (GIT_DIR i podobne), aby korzeń wyznaczało położenie plików."""
    return {name: value for name, value in os.environ.items() if name not in GIT_LOCATION_VARIABLES}


def default_root() -> str:
    """Funkcja wyznacza korzeń repozytorium: katalog zawierający `tools/standard` ze skryptem (z plikiem konfiguracji), potem `git rev-parse` w środowisku bez GIT_DIR."""
    script_root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.realpath(__file__))))
    if os.path.isfile(os.path.join(script_root, CONFIG_FILE)):
        return script_root
    for directory in (os.path.dirname(os.path.realpath(__file__)), os.getcwd()):
        done = subprocess.run(["git", "-C", directory, "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=False,
                              env=environment_without_git_location())
        if done.returncode == 0 and done.stdout.strip():
            return done.stdout.strip()
    return os.getcwd()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Kontrola zgodności repozytorium ze standardem projektu Danaco (warstwa 1).")
    parser.add_argument("--root", default="", help="katalog repozytorium (domyślnie korzeń repozytorium, w którym leży skrypt)")
    parser.add_argument("--staged", action="store_true", help="szybki podzbiór reguł dla zmian w indeksie (hak pre-commit)")
    parser.add_argument("--full", action="store_true", help="wszystkie reguły (hak pre-push, CI, wydanie); domyślny tryb")
    parser.add_argument("--config", default="", help="plik konfiguracji (domyślnie .github/project-standard.json)")
    parser.add_argument("--exceptions", default="", help="plik wyjątków (domyślnie .github/standard-exceptions.tsv)")
    parser.add_argument("--mode", choices=MODES, default="", help="nadpisuje tryb z konfiguracji")
    parser.add_argument("--timing", action="store_true", help="wypisuje czas wykonania każdej reguły")
    parser.add_argument("--format", choices=("text", "tsv"), default="text", help="postać wyniku")
    parser.add_argument("--version", action="version", version=f"check-project-standard {STANDARD_VERSION}")
    arguments = parser.parse_args(argv)
    root = os.path.realpath(arguments.root or default_root())
    started = time.perf_counter()
    try:
        config = load_config(arguments.config or os.path.join(root, CONFIG_FILE))
        exceptions = load_exceptions(arguments.exceptions or os.path.join(root, EXCEPTIONS_FILE))
        violations, timing = run(root, config, exceptions, arguments.staged and not arguments.full, load_members())
    except ConfigError as error:
        print(f"standard projektu: błąd: {error}", file=sys.stderr)
        return 2
    mode = arguments.mode or config.mode
    for item in violations:
        if arguments.format == "tsv":
            print("\t".join((item.rule, item.path, str(item.line), item.message, item.fix)))
        else:
            location = f"{item.path}:{item.line}" if item.line else item.path
            print(f"[{item.rule}] {location}: {item.message} Poprawka: {item.fix}")
    elapsed = (time.perf_counter() - started) * 1000
    if arguments.timing:
        for rule_id, milliseconds in timing.items():
            print(f"czas {rule_id}: {milliseconds:.0f} ms", file=sys.stderr)
    print(f"standard projektu {STANDARD_VERSION}: naruszeń {len(violations)}, tryb {mode}, profil {config.profile}, czas {elapsed:.0f} ms",
          file=sys.stderr)
    return 1 if violations and mode == "block" else 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
