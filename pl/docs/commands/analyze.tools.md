---
command: analyze.tools
group: verify
summary: Wyświetla narzędzia analizy wykryte dla projektu i informację, czy są zainstalowane.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/analyze.tools.md -->
<!-- Responsibility:   Documents analyze.tools.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# analyze.tools

<a id="synopsis"></a>

## Składnia

```text
analyze.tools <path>... [name: value]...
```

<a id="description"></a>

## Opis

Wyświetla jeden rekord `analyze_tool` dla każdego analizatora i formatera
wybranego przez konfigurację projektu: TypeScript (`tsc`, ESLint, Biome,
Prettier), Python (Ruff, mypy), Go (`go vet`, `gofmt`) i Rust (Clippy,
`rustfmt`). Wykrywanie korzysta z plików konfiguracyjnych i rozszerzeń plików
w zakresie. Program zainstalowany w `node_modules/.bin` (albo w `.venv/bin` lub
`venv/bin` projektu Python) jest preferowany względem programu ze ścieżki
wyszukiwania. Ścieżką wyszukiwania jest `PATH` procesu, a po nim `$GOBIN`,
`$GOROOT/bin`, katalog `bin` każdego wpisu `$GOPATH`, `$CARGO_HOME/bin` oraz
`go/bin`, `.cargo/bin` i `.local/bin` w katalogu domowym. Wersje są odczytywane
za pomocą `--version`, równolegle.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `list<path>` | brak | Pliki lub katalogi do sprawdzenia. |
| `changed_only` | `bool` | `false` | Tylko języki plików zmienionych w repozytorium. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `analyze_tool` |

Brak wejścia. Wyjście: rekordy `analyze_tool` z polami `tool`, `language`,
`check`, `found`, `version`, `config` i `command`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Wyświetlenie narzędzi projektu.

```nurt example
analyze.tools
```

Wyświetlenie narzędzi dla zmienionych plików.

```nurt example
analyze.tools changed_only: true
```

Wyświetlenie narzędzi dla jednego katalogu.

```nurt example
analyze.tools "/home/user/app/services/api"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_EXTERNAL_MISSING` | Podano `changed_only` bez usługi zapytań o repozytorium. | Uruchom z `changed_only: false`. |

<a id="related"></a>

## Powiązane

`analyze.check`, `analyze.format`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
