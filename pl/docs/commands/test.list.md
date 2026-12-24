---
command: test.list
group: verify
summary: Wylistowuje wcześniejsze przebiegi testów.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/test.list.md -->
<!-- Responsibility:   Documents test.list.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# test.list

<a id="synopsis"></a>

## Składnia

```text
test.list [name: value]...
```

<a id="description"></a>

## Opis

Zwraca nagłówki `test_run` zapisanych przebiegów, od najnowszego. Historia
przechowuje liczbę przebiegów ustawioną przez `verify.history_max` (wartość
domyślna `50`); starsze przebiegi są usuwane, gdy zapisywany jest nowy
przebieg. Zapisany przebieg, którego nie można odczytać, jest pomijany na
liście i zgłaszany w notatkach wyniku jako `source_unavailable`, ze ścieżką
jego pliku i radą usunięcia pliku; pozostałe przebiegi są wylistowane.
`test.show` tego przebiegu nadal kończy się błędem nieczytelnego wpisu.

Tekst wyniku jest tabelą z kolumnami `id`, `framework`, `status`, `passed`,
`failed`, `skipped`, `errors`, `duration` i `started`. Pozostałe pola `test_run`
(`command`, `cwd`, `fingerprint`, `output_file` i inne) są w postaci JSON, przy
poziomie szczegółowości `detailed` albo gdy wywołanie wymienia je w `fields`;
`select` wybiera dowolne z nich.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `limit` | `int` | `20` | Maksymalna liczba przebiegów, od najnowszego. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `test_run` |

Polecenie nie przyjmuje wejścia. Daje rekordy `test_run`.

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

Wylistowanie pięciu najnowszych przebiegów.

```nurt example
test.list limit: 5
```

Wylistowanie przebiegów, które zakończyły się niepowodzeniem.

```nurt example
test.list |> filter status == "failed"
```

Pokazanie identyfikatora i odcisku najnowszego przebiegu.

```nurt example
test.list limit: 1 |> select id fingerprint
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | `limit` jest ujemny albo za duży. | Podaj liczbę od 0 do 4294967295. |

<a id="related"></a>

## Powiązane

`test.run`, `test.show`, `test.failed`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
