---
command: summarize
group: text
summary: Oblicza liczbę, sumę, minimum, maksimum i średnią pól, opcjonalnie dla każdej grupy.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/summarize.md -->
<!-- Responsibility:   Documents summarize.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# summarize

<a id="synopsis"></a>

## Składnia

```text
any |> summarize <fields>... [name: value]...
```

<a id="description"></a>

## Opis

`summarize` zwraca jeden rekord `summary` na każde pole z `fields`, a gdy
podano `by`, także na każdą grupę, z polami `field`, `count`, `sum`, `min`,
`max` i `average`; przy `by` rekord zaczyna się od wartości grupy pod nazwą
pola `by`.

`count` jest liczbą wartości innych niż `null`; wartości `null` są
pomijane. Liczby całkowite i liczby sumują się do liczby całkowitej lub
liczby, a średnia jest liczbą. Rozmiary i czasy trwania sumują się i uśredniają
we własnej jednostce, zaokrąglone do pełnych bajtów i milisekund. Dla tekstu
i innych typów `sum` i `average` mają wartość `null`, a `min` i `max`
wynikają z całkowitego porządku wartości.

Wartości różnych rodzin typów w jednym polu (`int` i `text`, `size` i `int`)
to `E_TYPE`: nie mają wspólnego porządku. `E_TYPE` jest także pole, którego
wartości są wyłącznie tekstami zawierającymi liczby (`"10"`, `"2.5"`), jak
tworzą je `parse` i `split`, bo takie teksty nie sumują się i porównują się
jako teksty (`"10"` przed `"3"`). Najpierw zamień pole funkcją `int` lub
`number`: `select n: int(n) |> summarize n`.

Bez `fields` każda grupa daje jeden rekord z liczbą jej rekordów w `count`.
Grupy są porządkowane według ich wartości. Puste wejście bez `by` daje jeden
rekord na pole z `count` równym 0.

`by: directory` grupuje rekordy, które mają `path`, według katalogu tej ścieżki, także
rekordy takie jak trafienia `search`, które nie mają własnego pola `directory`.
Wiersze plików drzewa według katalogu daje jedno wywołanie, bez powłoki:
`search /^/ KATALOG glob: "**/*.rs" |> summarize by: directory`.

Pierwszy wiersz wyniku, który zawiera wszystkie jego grupy, kończy się wnioskiem w jednym
zdaniu: `3 groups hold 12 records; the largest is src (7)`. Statystyki z `fields` bez
`by` kończą się jednym członem dla każdego pola: `size: 12 values, 3.2mib in total, 10b to
1.1mib, 270.5kib on average`; pole, którego wartości nie mają sumy ani średniej (teksty),
daje sam zakres. Statystyki pól w grupach i wynik ucięty przez `limit` go nie mają.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `fields` | `list<field>` | brak | Pola liczbowe do podsumowania. |
| `by` | `field` | brak | Pole, którego wartość tworzy grupy. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `any` | `summary` |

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

Obliczenie łącznego i średniego rozmiaru plików projektu:

```nurt example
find "/home/user/project" |> summarize size
```

Obliczenie statystyk rozmiaru dla każdego rozszerzenia:

```nurt example
find "/home/user/project" |> summarize size by: extension
```

Zliczenie plików według rozszerzenia:

```nurt example
find "/home/user/project" |> summarize by: extension
```

Zliczenie wierszy plików Rusta według katalogu:

```nurt example
search /^/ "/home/user/project/src" glob: "**/*.rs" |> summarize by: directory
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_UNKNOWN_FIELD` | pola nie ma w rekordach; `expected` wylicza ich pola | użyj jednego z wymienionych pól |
| `E_TYPE` | pole miesza rodziny typów albo zawiera tylko liczby zapisane jako tekst | najpierw zamień pole: `select n: int(n)` lub `select n: number(n)` |
| `E_LIMIT` | więcej grup niż limit | grupuj według pola o mniejszej liczbie wartości |

<a id="related"></a>

## Powiązane

`group`, `count`, `distinct`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
