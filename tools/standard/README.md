<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tools/standard/README.md -->
<!-- Responsibility:   Describes the layer 1 checks of the project standard. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          1.0.0, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Kontrola standardu projektu (warstwa 1)

Katalog zawiera kopię wzorcową kontroli zgodności repozytorium ze standardem projektu Danaco. Pliki `check-project-standard.py` i
`polish-members.txt` są identyczne w każdym repozytorium Danaco: nie zmienia się ich lokalnie. Zmiana reguły idzie do wzorca w programie `git/`
repozytorium `danaco-code-mcp` (`git/danaco_git/templates/repository/tools/standard`), a kontrola serwerowa (warstwa 2) wykrywa kopię różną od wzorca.

## Wywołanie

```text
python3 -I tools/standard/check-project-standard.py --full      # wszystkie reguły (pre-push, CI, wydanie)
python3 -I tools/standard/check-project-standard.py --staged    # szybki podzbiór dla zmian w indeksie (pre-commit)
python3 -I tools/standard/check-project-standard.py --timing    # czas każdej reguły
```

Kody wyjścia: 0 brak naruszeń albo tryb `report`; 1 naruszenia w trybie `block`; 2 błąd wywołania lub konfiguracji.

## Konfiguracja

| Plik | Zawartość |
|---|---|
| `.github/project-standard.json` | `profile` (zgodny z właściwością `profil` repozytorium GitHub), `mode` (`report` albo `block`), `host_independent` (repozytorium globalne: zakaz ścieżek serwera), `root_allow` i `case_exempt` (wzorce wpisów dozwolonych) |
| `.github/standard-exceptions.tsv` | wyjątki: reguła, wzorzec ścieżki, uzasadnienie (wiersz bez uzasadnienia jest błędem) |

## Reguły

| Identyfikator | Sprawdza | Pre-commit |
|---|---|---|
| `layout.required` | katalogi i pliki wymagane przez profil | nie |
| `layout.root-entries` | w korzeniu tylko wpisy ze wzorca profilu i narzędzi | nie |
| `layout.nesting` | brak `docs/**/docs`, `deploy/**/deploy`, `deploy/systemd` | tak |
| `naming.language` | człony nazw po angielsku (wykaz `polish-members.txt`) | tak |
| `naming.case` | małe litery, cyfry, myślniki, kropki i podkreślenia | tak |
| `transient.extension` | brak plików `*.bak`, `*.old`, `*.orig`, `*.tmp`, `*.log`, `*.out` | tak |
| `transient.name` | brak nazw roboczych (`tmp`, `scratch`, `draft`, `notes`, `test1`, `copy`, `kopia`) | tak |
| `docs.phase-document` | brak dokumentów fazowych (raport, stan, plan, brief, zlecenie, protokół, daty w nazwie, dziennik z godzinami) | tak |
| `scripts.unreferenced` | skrypt poza `tools/`, `scripts/`, `deploy/steps/`, `.githooks/`, `tests/`, do którego nic się nie odwołuje | tak |
| `worktree.untracked` | brak plików nieśledzonych i niezignorowanych | nie |
| `host.paths` | w repozytorium globalnym brak ścieżek serwera, nazw hostów i katalogów kont | tak |
| `headers.required` | nagłówek (trzy wiersze noty prawnej i pola Module, Responsibility, Dependencies, Author, Version, License) i stopka (trzy wiersze komentarza) w każdym pliku źródłowym, skrypcie, konfiguracji z komentarzami i dokumencie; w pre-commit tylko pliki zmieniane | tak |
| `migrations.applied-changed` | treść migracji (katalogi `migrations`, `drizzle`, `alembic`, `flyway`, `db/migrate`) istniejącej w najnowszym tagu wydania albo w `origin/main` nie zmienia się, a plik nie znika; ustalenie wskazuje pierwszy zmieniony wiersz i polecenie przywracające treść | tak |

Wiersz z oznaczeniem `standard-ok` jest pomijany przez reguły treści.

## Nagłówki i stopki

Reguła `headers.required` i narzędzie `add-headers.py` domyślnie pomijają migracje bazy danych (`migrations/**`, `drizzle/**`, `alembic/**`, `flyway/**`, `db/migrate/**`: zastosowana migracja ma sumę kontrolną, więc dopisany nagłówek blokuje wdrożenie), fixtures i dane testowe (`fixtures/**`, `testdata/**`, `seed/**`, `__snapshots__/**`) oraz pliki danych (`*.csv`, `*.tsv`, `*.ndjson`, `*.jsonl`); wpisy `header_exempt` konfiguracji dopisują się do tej listy. Reguła pomija też pliki bez komentarzy (JSON, `LICENSE`, `NOTICE`), puste, wygenerowane (znacznik `@generated`, `Code generated … DO NOT EDIT`
w pierwszych 12 wierszach) i zminimalizowane (wiersz dłuższy niż 3000 znaków) oraz pliki z pola `header_exempt` w `.github/project-standard.json`
(wzorce fnmatch, na przykład `vendor/**`, `**/fixtures/**`, `**/*.lock`). Składnia komentarza wynika z typu pliku: `#`, `<!-- -->`, `//`, `/* */`, `--`.

```text
python3 -I tools/standard/add-headers.py                        # podgląd: lista plików i zmian
python3 -I tools/standard/add-headers.py --write               # zapis: dopisuje brakujący nagłówek, pola i stopkę
python3 -I tools/standard/add-headers.py --write src/a.py      # tylko wskazane pliki
```

Opcje `--year`, `--version` i `--date` ustawiają rok noty prawnej oraz pole Version nowych nagłówków. Pole Responsibility dostaje opis ogólny, który
autor zmiany doprecyzowuje. Plik z cudzą notą prawną (`Copyright` innego podmiotu) narzędzie zgłasza do ręcznej poprawy i nie zmienia.

---

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
