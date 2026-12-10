<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tools/verify/README.md -->
<!-- Responsibility:   Describes the local full verification: package lookup, levels, areas, configuration, exceptions and the commit status. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-07 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Pełna weryfikacja lokalna

Weryfikacja działa wyłącznie lokalnie; po stronie GitHub nie wykonuje się żaden test ani analiza (GitHub Actions wyłączone).
Skrypt `tools/verify/verify.py` nie zawiera własnych kontroli: przekazuje wywołanie pakietowi
`danaco_git_test` (polecenie `danaco-git-test`), czyli temu samemu silnikowi, którego używa narzędzie MCP `GitTest`. Skrypt jest identyczny w każdym
repozytorium Danaco. Obszary kontroli, reguły i korpus wstrzykniętych błędów leżą wyłącznie w pakiecie (repozytorium `danaco-code-mcp`, katalog
`services/git-test`); zmiana kontroli trafia do wszystkich repozytoriów z kolejnym wydaniem serwera MCP Danaco.

## Wyszukiwanie pakietu

| Kolejność | Miejsce | Sposób uruchomienia |
|---|---|---|
| 1 | katalog `services/git-test/src` repozytorium, w którym leży skrypt (repozytorium rozwijające pakiet) | w procesie skryptu |
| 2 | polecenie `danaco-git-test` na `PATH`: program `/danaco-nexus/danaco-programs/bin/danaco-git-test` wydania produkcyjnego serwera MCP Danaco | osobny proces z tymi samymi argumentami |

Bez pakietu skrypt kończy się kodem 2 i komunikatem `verify: brak pakietu danaco_git_test`. Bez opcji `--root` i `--path` korzeniem jest repozytorium,
w którym leży skrypt, niezależnie od bieżącego katalogu i zmiennych `GIT_*` ustawianych przez haki.

## Wywołanie

```text
python3 -I tools/verify/verify.py --level pre-commit   # hak pre-commit: zmiany w indeksie
python3 -I tools/verify/verify.py --level pre-push     # kontrola pull requestu, raz: pliki zmienione względem gałęzi bazowej, commity, testy dotknięte zmianą (hak pre-push uruchamia tylko gitleaks)
python3 -I tools/verify/verify.py --level full         # przed dodaniem do kolejki scalania: wszystkie obszary zakresu full
python3 -I tools/verify/verify.py --level release      # pełna weryfikacja z audytem zależności i testami niestabilnymi
python3 -I tools/verify/verify.py --level full --post-status   # informacyjny status commita danaco/git-test dla HEAD
python3 -I tools/verify/verify.py --level full --only 5        # tylko wybrane obszary, etapy albo numery etapów
python3 -I tools/verify/verify.py --list-areas                 # obszary, etapy i zmienne konfiguracji bez uruchamiania
```

| Opcja | Znaczenie | Wartość domyślna |
|---|---|---|
| `--root`, `--path` | katalog w repozytorium | korzeń repozytorium skryptu |
| `--level` | `pre-commit` (zakres `staged`), `pre-push` (`changed`), `full`, `release` | brak (zakres `full`) |
| `--scope` | zakres wprost: `staged`, `changed`, `full`, `release`; wyklucza `--level` | `full` |
| `--only` | obszary, etapy albo numery 1–7 po przecinku; zastępuje etapy poziomu i zawęża je do obszarów zakresu | etapy poziomu (tabela poniżej) |
| `--areas` | obszary po przecinku uruchamiane niezależnie od zakresu | brak |
| `--mode` | `report` albo `block` (tryb wyniku), `check` albo `fix` (tryb pracy) | pole `mode` pliku `.github/verify.json`, inaczej `block`; `check` |
| `--fix`, `--check` | poprawki automatyczne obszarów albo tylko sprawdzenie | `--check` |
| `--base` | gałąź bazowa porównań | `DANACO_CODE_MCP_VERIFY_BASE`, pole `base`, `origin/main` |
| `--mutation-scope` | `changed` (pliki zmienione względem bazy) albo `all` (całe repozytorium) w zakresie `full` | `changed` |
| `--json`, `--format json` | wynik maszynowy z polami `passed`, `level`, `result_mode`, `findings_total`, `by_rule`, `results` | tekst |
| `--post-status`, `--target-url` | informacyjny status commita `danaco/git-test` i adres raportu | brak |

Kody wyjścia: 0 zaliczone albo tryb `report`, 1 niepowodzenie w trybie `block`, 2 błąd wywołania, konfiguracji, zgłoszenia statusu albo brak pakietu.
Brak wymaganego programu daje krok `missing` (niesprawdzone): w trybie `block` zakresów `full` i `release` jest niepowodzeniem, w pozostałych przypadkach
ostrzeżeniem. Poziom `pre-push` dłuższy niż 60 s daje ostrzeżenie na wyjściu błędów.

## Poziomy i obszary

Poziom bez `--only` i `--areas` uruchamia etapy z kolumny „Etapy” (te same co w dawnym skrypcie wzorca), zawężone do obszarów działających w zakresie
poziomu; `--scope` bez poziomu uruchamia wszystkie obszary zakresu.

| Poziom | Zakres | Pliki | Etapy |
|---|---|---|---|
| `pre-commit` | `staged` | zmiany w indeksie | static, rules, hollow, config, standard, secrets |
| `pre-push` | `changed` | pliki zmienione od punktu rozgałęzienia z gałęzią bazową i pliki nowe | static, ecosystems, rules, deep, hollow, tests, config, standard, secrets |
| `full` | `full` | wszystkie pliki śledzone | etapy `pre-push` oraz race, quality, mutation, migrations, dependencies, names, headers, contracts, properties, property, web |
| `release` | `release` | wszystkie pliki śledzone | etapy `full` oraz flaky i audit |

| Obszar | Zakresy | Kontrola | Programy |
|---|---|---|---|
| `conflicts` | staged, full, release | znaczniki konfliktów scalania | brak |
| `config` | staged, full, release | konfigurowalność: wartości środowiskowe zapisane w kodzie, zgodność `.env.example` z odczytami zmiennych | brak |
| `standard` | staged, full, release | standard projektu (`tools/standard/check-project-standard.py`) | python3 |
| `secrets` | staged, full, release | sekrety w indeksie albo w commitach od gałęzi bazowej (wartości ukryte) | gitleaks |
| `whitespace` | staged, full, release | białe znaki i końce wierszy (`git diff --check`) | git |
| `commits` | changed, full, release | Conventional Commits 1.0.0 i podpis DCO (`tools/ci/check-commits.sh`) | bash, git |
| `dead-code` | staged, full, release | martwy kod Pythona w składnikach Pythona, pewność co najmniej 80 procent | vulture |
| `shell-tests` | changed, full, release | testy powłoki repozytorium (`tests/run-all.sh`) | bash |
| `changed-tests` | changed | testy dotknięte zmianą względem gałęzi bazowej | danaco-quality-check |
| `quality` | full, release | pokrycie zmienionych wierszy i wynik mutacji (pole `quality`) | danaco-quality-check |
| `property-tests` | full, release | testy z markerem `property` (Hypothesis), testy katalogów kontraktów, Schemathesis wobec OpenAPI | pytest, schemathesis |
| `rules-length`, `rules-versions`, `rules-comments` | staged, full, release | długość i złożoność kodu, wersje nagłówków, komentarze formalne | brak |
| `rules-duplicates`, `rules-directories`, `rules-graph`, `rules-documentation` | full, release | powielony kod, układ katalogów, graf importów z cyklami, aktualność dokumentacji | brak |
| `static-deep` | staged, full, release | typy ścisłe i wzorce błędów | ruff, mypy, tsc, oxlint, go, staticcheck, cargo, squawk, sqlfluff |
| `tests` | full, release | niezaliczone testy z miejscem błędu w kodzie | pytest, vitest, go, cargo |
| `race` | full, release | wyścigi danych Go oraz ThreadSanitizer i Miri dla Rust; `tools/verify/verify.py` wyłącza ThreadSanitizer i Miri poza zakresem `release` (zmienne `DANACO_CODE_MCP_GIT_TEST_AREA_RACE_THREAD_SANITIZER` i `..._MIRI`), chyba że wywołanie wskazuje obszar `race` albo zmienne ustawił wywołujący | go, cargo, rustc |
| `hollow` | staged, full, release | testy bez asercji, z tautologią, z samą migawką | brak |
| `mutation` | full, release | przeżyłe mutanty (zakres `full`: pliki zmienione względem bazy; `release` i `--mutation-scope all`: całe repozytorium) | mutmut, go-mutesting, cargo-mutants, vitest |
| `migrations` | full, release | migracje PostgreSQL w obie strony na tymczasowym klastrze | initdb, pg_ctl, psql |
| `flaky` | release | testy o zmiennym wyniku w powtórzeniach | pytest |
| `dependencies` | full, release | zależności niezadeklarowane, nieużywane i niespójne | brak |
| `names`, `headers` | staged, full, release | nazwy z członami polskimi, nagłówki plików | brak |
| `contracts` | full, release | zgodność OpenAPI z implementacją | brak |
| `properties` | full, release | właściwości funkcji Pythona (wyjątki, zawieszenia, typ wyniku) | pytest, hypothesis |
| `ecosystems` | staged, full, release | wykryte języki, brakujące narzędzia, reguły języków | według języka |
| `runtime-host` | full, release | ścieżki jednostek systemd i plików konfiguracji hosta | brak |
| `runtime`, `seo` | full, release | aplikacja w bezgłowym Chromium (konsola, żądania, WCAG), SEO i Lighthouse | node, Playwright, axe-core, lighthouse |

Obszary uruchamiające testy i programy projektu (`tests`, `race`, `mutation`, `flaky`, `migrations`, `properties`, `quality`, `property-tests`,
`changed-tests`, `shell-tests`) działają z własnym katalogiem tymczasowym przebiegu (`TMPDIR`, `TEMP`, `TMP`). Reguła `tests.leaves-no-files` zgłasza każdy
plik i katalog, który po przebiegu został w tym katalogu, każdy nowy plik nieśledzony w repozytorium i każdy nowy wpis w katalogu projektu.

## Etapy i numery etapów (`--only`)

| Etap | Obszary |
|---|---|
| `static` | `conflicts`, `whitespace`, `commits`, `dead-code` |
| `deep` | `static-deep` |
| `rules` | wszystkie obszary `rules-*` |
| `tests` | `tests`, `changed-tests`, `shell-tests` |
| `property` | `property-tests` |
| `web` | `runtime`, `seo` |

Numery: 1 `static`, `ecosystems`, `rules`, `deep`, `names`, `headers`; 2 `tests`, `race`; 3 `quality`, `hollow`, `mutation`, `flaky`;
4 `migrations`, `dependencies`, `contracts`, `properties`, `property`, `web`; 5 `config`; 6 `standard`, `secrets`; 7 `audit`.
Pozostałe nazwy etapów są nazwami obszarów.

## Status commita

`--post-status` zgłasza status `danaco/git-test` (stan `success` albo `failure`, opis do 140 znaków) dla commita HEAD programem `gh api`
w repozytorium GitHub z adresu zdalnego `origin`. Status wymaga poziomu `full` albo `release` bez `--only` i `--areas` oraz drzewa roboczego bez
niezatwierdzonych zmian; każda przeszkoda daje kod 2. Status ma charakter informacyjny: zestaw reguł gałęzi `main` nie wymaga statusów
commitów, a o dodaniu pull requestu do kolejki scalania decyduje kod 0 weryfikacji lokalnej.

## Konfiguracja

| Pole `.github/verify.json` | Znaczenie | Wartość domyślna |
|---|---|---|
| `mode` | `report` (wynik bez blokady) albo `block` | `block` |
| `base` | gałąź bazowa porównań zmian | `origin/main` |
| `step_timeout` | limit czasu jednego programu w sekundach | 900 |
| `quality.coverage`, `quality.mutation` | progi obszaru `quality` w procentach | 100 i 90 |
| `components` | lista składników `{"path", "stack"}`; bez niej składniki wynikają z plików `pyproject.toml`, `requirements.txt`, `package.json`, `go.mod`, `Cargo.toml` | wykrywanie |
| `contract` | `directories` (katalogi kontraktów), `openapi` (plik schematu), `base_url_variable` (zmienna z adresem działającej aplikacji dla Schemathesis) | `["contracts"]`, brak, brak |
| `configurability` | `config_modules`, `external_variables`, `ignore`, `env_prefix` obszaru `config` | wartości obszaru |
| `areas.<obszar>` | progi i ścieżki obszaru, na przykład `areas.dead-code.min_confidence`, `areas.property-tests.property_marker` | wartości obszaru |

Zmienne środowiska `DANACO_CODE_MCP_VERIFY_<NAZWA>` mają pierwszeństwo przed plikiem: `PROGRAMS_DIR` (katalogi programów przed `PATH`), `REMOTE_URL`,
`REMOTE_TOKEN_FILE`, `REMOTE_TOOL` i `REMOTE_TIMEOUT` (dostawca zdalny programów), `STEP_TIMEOUT`, `BASE`, `WORKDIR`, `PLUGINS` oraz
`AREA_<OBSZAR>_<KLUCZ>` (nadpisanie pola `areas.<obszar>.<klucz>`). Pełny wykaz z opisem i wartościami domyślnymi wypisuje `--list-areas`.

## Wyjątki

Wyjątki leżą w `.github/verify-exceptions.tsv`: reguła (albo `*`), wzorzec ścieżki, fragment treści ustalenia (może być pusty) i uzasadnienie.
Wiersz bez uzasadnienia jest błędem weryfikacji (`config.exceptions`).

---

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
