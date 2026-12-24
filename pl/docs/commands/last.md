---
command: last
group: core
summary: Zachowuje ostatnie rekordy.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/last.md -->
<!-- Responsibility:   Documents last.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# last

<a id="synopsis"></a>

## Składnia

```text
any |> last <count>
```

<a id="description"></a>

## Opis

`last` przekazuje dalej ostatnie `count` rekordów wejścia. Etap odczytuje całe
wejście i przechowuje jednocześnie nie więcej niż `count` rekordów; gdy
`count` jest większe niż limit rekordów żądania, a wejście jest dłuższe niż
limit, program kończy działanie błędem `E_LIMIT`.

Kolejność, nagłówek i wskazówka prezentacji strumienia zostają zachowane.
Wejście zawierające mniej rekordów niż `count` jest przekazywane w całości.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `count` | `int` | wymagany | Liczba rekordów do zachowania. |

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

Zachowanie ostatniego pliku z listy:

```nurt example
find "/home/user/project" |> last 1
```

Wyświetlenie ostatnich dwóch wierszy kosza:

```nurt example
lines "/home/user/app.log" |> last 2
```

Zachowanie wszystkich plików, gdy jest ich mniej niż dziesięć:

```nurt example
find "/home/user/project" |> last 10
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | brak `count` | wpisz liczbę po `last` |
| `E_INVALID_VALUE` | `count` jest ujemne | użyj 0 lub większej liczby |
| `E_LIMIT` | należy przechować więcej rekordów, niż dopuszcza limit | zmniejsz `count` lub zawęź wejście |

<a id="related"></a>

## Powiązane

`first`, `skip`, `sort`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
