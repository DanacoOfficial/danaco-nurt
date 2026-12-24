---
title: Konfiguracja
order: 8
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/configuration.md -->
<!-- Responsibility:   Describes the configuration format `nurt-config/1`: the files, their order and the keys. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="configuration"></a>

# Konfiguracja

Format to `nurt-config/1`. Pełna lista kluczy z typami i wartościami domyślnymi znajduje się w [specyfikacji](../../spec/configuration.md); schemat wypisuje `nurt schema config`.

<a id="files"></a>

## Pliki

| System | Plik systemowy | Plik użytkownika | Katalog stanu |
|---|---|---|---|
| Linux | `/etc/nurt/nurt.toml` | `$XDG_CONFIG_HOME/nurt/nurt.toml` (wartość domyślna `~/.config/nurt/nurt.toml`) | `$XDG_STATE_HOME/nurt/` |
| macOS | `/Library/Application Support/Nurt/nurt.toml` | `~/Library/Application Support/Nurt/nurt.toml` | `~/Library/Application Support/Nurt/` |
| Windows | `%PROGRAMDATA%\Nurt\nurt.toml` | `%APPDATA%\Nurt\nurt.toml` | `%LOCALAPPDATA%\Nurt\` |

Projekt może zawierać `.nurt.toml`.

<a id="recipes"></a>

## Receptury

Programy zapisane poleceniem `recipe` są przechowywane w dwóch plikach: `recipes.toml` w katalogu pliku użytkownika konfiguracji, dla konta, oraz `.nurt.recipes.toml` w projekcie, który jest przeznaczony do zatwierdzania razem z nim. Nazwa jest wyszukiwana najpierw w projekcie, a potem na koncie. Pliki zapisują `recipe save` i `recipe remove`, które kosz może cofnąć, a człowiek może je czytać i edytować; format `nurt-recipes/1` jest w [specyfikacji](../../spec/recipes.md). Receptura projektu pochodzi z repozytorium i działa pod kontrolami każdego programu: `recipe show` wypisuje ją, zanim `recipe run` ją uruchomi.

<a id="precedence"></a>

## Pierwszeństwo

Późniejsze poziomy nadpisują wcześniejsze:

1. wbudowane wartości domyślne
2. plik systemowy
3. plik użytkownika
4. `.nurt.toml` projektu
5. plik wskazany przez `NURT_CONFIG`
6. zmienne `NURT_*`
7. parametry wywołania

<a id="project-files"></a>

## Pliki projektu

`.nurt.toml` może ustawiać `scope.base`, `scope.project_roots`, `report.*` i `run.*`, a `nurt-trash.*` i `nurt-log.*` wyłącznie dla zaufanych projektów. Klucze `scope.trusted_projects`, `scope.trust*` i `service.*` w pliku projektu są ignorowane i zgłaszane jako `trust_config_ignored`.

<a id="keys-used-in-the-documentation"></a>

## Klucze używane w dokumentacji

| Klucz | Zmienna | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `syntax.variant` | `NURT_SYNTAX` | `a` | zapis, w którym nurt pisze i formatuje programy: `a` słowa (`find "C:/logs" glob: "*.log"`), `b` wywołania (`find("C:/logs", glob: "*.log")`), `c` nazwy (`find path="C:/logs" glob="*.log"`) |
| `syntax.tolerant` | `NURT_SYNTAX_TOLERANT` | `true` | akceptowanie składni pozostałych wariantów |
| `correction.enabled` | `NURT_CORRECTION` | `true` | korekty formy |
| `nurt-trash.enabled` | `NURT_TRASH` | `true` | kosz zmian |
| `nurt-log.max_ops` | `NURT_LOG_MAX_OPS` | `30` | liczba przechowywanych operacji |
| `nurt-trash.max_age` | `NURT_TRASH_MAX_AGE` | `"24h"` | wiek przechowywanych operacji |
| `nurt-log.session_idle` | brak | `"4h"` | czas bez operacji, po którym sesja się zakończyła; powyższe limity nie dotyczą najnowszych operacji sesji, która się nie zakończyła |
| `nurt-log.session_max_ops` | brak | `500` | liczba tych najnowszych operacji |
| `nurt-trash.max_size` | `NURT_TRASH_MAX_SIZE` | `"10%"` | rozmiar kosza woluminu, między 2 GiB a 50 GiB, gdy jest podany w procentach |
| `run.timeout` | `NURT_RUN_TIMEOUT` | `"0s"` | limit czasu `run`; `0s` oznacza brak limitu |
| `output.language` | `NURT_LANGUAGE` | `"en"` | język `help`, `describe`, komunikatów błędów i uwag w wyniku (`en` lub `pl`); kody i programy nigdy nie są tłumaczone |
| `output.color` | `NURT_COLOR` | `"auto"` | kolory wyniku: `auto` tylko w terminalu (pliki i potoki dostają czysty tekst), `always`, `never` |
| `session.id` | `NURT_SESSION` | brak | identyfikator sesji w koszu |
| `session.prompt` | brak | brak | format lewego znaku zachęty sesji interaktywnej, na przykład `"{dir}{git: (\|)} {sigil} "` |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
