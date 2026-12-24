---
command: join
group: text
summary: Dołącza do każdego rekordu rekordy innego strumienia o tym samym kluczu.
since: 0.1.10
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/join.md -->
<!-- Responsibility:   Documents join.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# join

<a id="synopsis"></a>

## Składnia

```text
any |> join <right> on: <field> [name: value]...
```

<a id="description"></a>

## Opis

`join` łączy dwa strumienie rekordów po wspólnym kluczu w jednym potoku. Dla
każdego rekordu wejścia odczytuje pole `on`, znajduje rekordy strony prawej,
których pole `right_on` ma tę samą wartość, i zwraca rekord wejścia z pasującymi
rekordami w polu listy `into`. Stroną prawą jest potok w nawiasach albo wynik
nazwany (`@name`); potok może tylko odczytywać.

Wynik ma jeden rekord na rekord wejścia, w kolejności wejścia, więc relacja
jeden do wielu nie tworzy duplikatów; następny etap, na przykład `filter` albo
`select`, pracuje na liście. Przy `kind: inner` rekord wejścia bez dopasowania
jest pomijany; przy `kind: left` zostaje z pustą listą. Klucz `null` nie pasuje
do niczego. Klucze są porównywane według pełnego porządku wartości.

`join` wczytuje całą stronę prawą do pamięci, w granicach limitu rekordów
żądania, a następnie przetwarza wejście strumieniowo. Nagłówek strumienia
wejścia przechodzi bez zmian. `join` działa także po etapie zmieniającym pliki,
na rekordach jego skutku.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `right` | `pipeline \| stream<any>` | wymagany | Strona prawa: potok bez skutku albo wynik nazwany. |
| `on` | `field` | wymagany | Pole rekordów wejścia, które tworzy klucz. |
| `right_on` | `field` | wartość on | Pole rekordów strony prawej, które tworzy klucz. |
| `into` | `text` | `"right"` | Nazwa pola listy z pasującymi rekordami strony prawej. |
| `kind` | `enum(inner\|left)` | `inner` | `inner` pomija rekordy bez dopasowania; `left` zostawia je z pustą listą. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `any` | `any` |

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

Dołącz wyniki wyszukiwania do każdego pliku, który je ma:

```nurt example
find "/srv/app/src" glob: "**/*.rs" |> join (search "TODO" "/srv/app/src" mode: literal) on: path into: "todos"
```

Zachowaj pliki bez dopasowania:

```nurt example
find "/srv/app/src" glob: "**/*.rs" |> join (search "TODO" "/srv/app/src" mode: literal) on: path into: "todos" kind: left |> filter len(todos) == 0
```

Wypisz pliki, których sesja nie zmieniła:

```nurt example
find "/srv/app/src" glob: "**/*.rs" |> join (session.changes) on: path into: "change" kind: left |> filter len(change) == 0 |> select path
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | brakuje `right` albo `on` | podaj stronę prawą i pole klucza |
| `E_UNKNOWN_FIELD` | rekordy lewe albo prawe nie mają pola klucza; `expected` wymienia pola tej strony | użyj jednego z wymienionych pól albo ustaw `right_on` |
| `E_INVALID_VALUE` | `kind` nie jest `inner` ani `left`, albo rekord ma już pole `into` (`problem: field_exists`) | wybierz `inner` albo `left`, albo inną nazwę `into` |
| `E_ARG` | potok `right` ma etap zmieniający stan | podaj potok, który tylko odczytuje |
| `E_TYPE` | wynik nazwany w `right` nie zawiera rekordów | połącz wynik nazwany złożony z rekordów |
| `E_LIMIT` | strona prawa ma więcej rekordów niż limit | zawęź stronę prawą |

<a id="related"></a>

## Powiązane

`group`, `filter`, `select`, `distinct`, `session.changes`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
