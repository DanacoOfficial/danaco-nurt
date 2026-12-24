---
command: analyze.format
group: verify
summary: Formatuje pliki źródłowe za pomocą formatera skonfigurowanego dla danego języka.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/analyze.format.md -->
<!-- Responsibility:   Documents analyze.format.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# analyze.format

<a id="synopsis"></a>

## Składnia

```text
analyze.format <path>... [name: value]...
```

<a id="description"></a>

## Opis

Znajduje pliki, które skonfigurowane formatery by zmieniły, a następnie
uruchamia formatery dokładnie na tych plikach. Formaterami są Prettier, Biome,
Ruff, `gofmt` i `rustfmt`. Zbiór plików jest ustalany przed uruchomieniem
jakiegokolwiek formatera: każdy formater jest najpierw uruchamiany w trybie
kontroli na żądanych plikach. Programy formaterów są wyszukiwane tak jak
narzędzia `analyze.check`. Gdy projekt ma formatery dla plików w zakresie, a
żadnego z nich nie da się uruchomić, polecenie kończy się błędem
`E_EXTERNAL_MISSING` z komunikatem `no tool found for <language>`; notatka
`nothing_matched` oznacza, że formatery zadziałały i żaden plik nie wymaga
formatowania.

Wynik wymienia pliki, każdy z jego ścieżką bezwzględną, tak jak inne polecenia
zmieniające pliki, i pokazuje do `sample_lines` zmienionych wierszy na plik jako
wiersze `-old` i `+new`. Poprzednia zawartość każdego pliku jest przechowywana w
koszu, więc `undo` przywraca pliki do stanu sprzed formatowania. Próbki są
tworzone przez formatowanie kopii pliku w katalogu tymczasowym; kopia nie jest
obserwowana, a kosz nie ma dla niej operacji.

Pliki zmienione poza ustalonym zbiorem są wykrywane tak jak dla `run`.

Każdy formater, który się kończy, jest zgłaszany jako zdarzenie postępu, na
przykład `prettier 1/2 formatters · elapsed 3s · est. 8s`, które serwer MCP
przekazuje jako powiadomienie o postępie. Oszacowanie jest medianą czasów
ostatnich 5 przebiegów formatowania katalogu zakończonych bez błędu; pierwszy
przebieg nie ma oszacowania (zob. `analyze.check`).

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `list<path>` | brak | Pliki lub katalogi do sformatowania. |
| `changed_only` | `bool` | `false` | Tylko pliki zmienione w repozytorium. |
| `sample_lines` | `int` | `12` | Maksymalna liczba zmienionych wierszy pokazywanych na plik, od 1 do 200. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect` |

Brak wejścia. Wyjście: raport skutków z jedną zmianą na każdy sformatowany plik.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `process` |
| Odwracalność | `reversible` |
| Implementacja | `user_program` |
| Warunki odwracalności | Poprzednia zawartość każdego pliku przekazanego do formatera jest przechowywana w koszu. |

<a id="examples"></a>

## Przykłady

Sformatowanie plików zmienionych w repozytorium.

```nurt example
analyze.format changed_only: true
```

Sformatowanie jednego katalogu z pokazaniem większej liczby zmienionych wierszy.

```nurt example
analyze.format "/home/user/app/src" sample_lines: 40
```

Sformatowanie dwóch katalogów.

```nurt example
analyze.format "/home/user/app/src" "/home/user/app/tests"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_SPAWN` | Formater zakończył się niepowodzeniem. | Uruchom `analyze.check checks: [format]` i popraw zgłoszone błędy składni. |
| `E_EXTERNAL_MISSING` | Nie znaleziono żadnego formatera projektu dla plików w zakresie (`no tool found for <language>`). | Zainstaluj formater lub dodaj jego katalog do `PATH`; `analyze.tools` wymienia narzędzia projektu. |
| `E_PROGRAM_NOT_FOUND` | Nie udało się uruchomić programu formatera. | Zainstaluj formater lub popraw jego ścieżkę. |

<a id="related"></a>

## Powiązane

`analyze.check`, `analyze.tools`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
