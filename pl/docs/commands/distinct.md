---
command: distinct
group: text
summary: Zachowuje jeden rekord dla każdej odrębnej wartości wraz z liczbą wystąpień.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/distinct.md -->
<!-- Responsibility:   Documents distinct.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# distinct

<a id="synopsis"></a>

## Składnia

```text
any |> distinct <by>...
```

<a id="description"></a>

## Opis

`distinct` zachowuje pierwszy rekord dla każdej odrębnej wartości pól z `by`
i dodaje pole `count` z liczbą rekordów, które miały tę wartość. Bez `by`
rekordy są odrębne ze względu na swój rodzaj i wszystkie swoje pola. Wartości
są porównywane według porządku całkowitego wartości.

Pierwsze wystąpienia zachowują kolejność z wejścia, więc porządek zadeklarowany
przez źródło pozostaje ważny. `distinct` odczytuje całe wejście; liczba
odrębnych rekordów jest ograniczona limitem rekordów żądania. Puste wejście
daje puste wyjście.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `by` | `list<field>` | brak | Pola, które czynią rekordy odrębnymi; wszystkie pola, gdy pominięty. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `any` | `same` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `transform` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Zachowanie jednego pliku dla każdego rozszerzenia:

```nurt example
find "/home/user/project" |> distinct extension
```

Zliczenie powtarzających się wierszy pliku:

```nurt example
lines "/home/user/words.txt" |> distinct text
```

Wyświetlenie plików z dopasowaniami po jednym razie:

```nurt example
search /error/ "/home/user/logs" |> select path |> distinct
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_UNKNOWN_FIELD` | pola nie ma w rekordach; `expected` wymienia ich pola | użyj jednego z wymienionych pól |
| `E_LIMIT` | odrębnych rekordów jest więcej niż limit | najpierw zawęź wejście |

<a id="related"></a>

## Powiązane

`group`, `select`, `sort`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
