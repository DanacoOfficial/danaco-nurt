---
command: context
group: core
summary: Podsumowuje fakty sesji: ostatni wynik, zmienione pliki, wywołania zakończone błędem i działające zadania.
since: 0.1.10
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/context.md -->
<!-- Responsibility:   Polish reference of the `context` command: the summary of the facts of the session of the call. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# context

<a id="synopsis"></a>

## Składnia

```text
context
```

<a id="description"></a>

## Opis

`context` podaje krótkie podsumowanie sesji wywołania, które wywołujący czyta
przed wyborem następnego wywołania. Silnik zapisuje dla każdej sesji, która ma
katalog stanu, rekordy ostatniego wywołania zwracającego rekordy, pliki
zmienione w sesji i wywołania zakończone błędem. `context` je zlicza i nazywa
ostatni błąd; same listy to odwołania `@last`, `@changed` i `@failed`, które
każdy program czyta bez `let`.

Wynikiem jest jeden rekord rodzaju `map`. Pole, dla którego sesja nie ma
wartości, nie występuje. Pola:

| Pole | Znaczenie |
|---|---|
| `session` | identyfikator sesji wywołania |
| `base` | katalog bazowy wywołania |
| `project` | rodzaj projektu w katalogu bazowym, nazwany przez jego manifest (`rust` dla `Cargo.toml`, `node`, `go`, `python`, `java`); pełny profil daje `code.profile` |
| `last` | program ostatniego wywołania zwracającego rekordy |
| `last_failure` | kod i komunikat ostatniego nieudanego wywołania, jako `E_NOT_FOUND: komunikat` |
| `calls` | liczba wywołań zapisanych w sesji |
| `last_records` | liczba rekordów ostatniego wyniku, także gdy `@last` zawiera ich mniej |
| `changed` | liczba plików zmienionych w sesji |
| `failed` | liczba nieudanych wywołań |
| `jobs` | liczba działających zadań w tle |

Fakty są ograniczone: `@last` zawiera najwyżej 200 rekordów, `@changed` najwyżej
500 plików, a `@failed` ostatnie 20 wywołań. Leżą w katalogu stanu, po jednym
pliku na sesję (`<stan>/context/<skrót>.json`), więc przetrwają między
wywołaniami i między procesami. Wywołanie bez sesji albo silnik bez katalogu
stanu nie ma faktów: liczby są zerowe, a odwołania to puste listy. Wywołanie
`context` nie jest zapisywane, aby nie zastępowało faktów, które pokazuje.

<a id="parameters"></a>

## Parametry

`context` nie ma parametrów.

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `map` |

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

Podsumowanie sesji:

```nurt example
context
```

Lista wywołań zakończonych błędem:

```nurt example
@failed |> first 5
```

Lista plików zmienionych w sesji, według ścieżki:

```nurt example
@changed |> sort path |> first 20
```

<a id="errors"></a>

## Błędy

`context` nie kończy się własnym błędem: fakt, którego silnik nie może
odczytać, nie występuje w wyniku.

<a id="related"></a>

## Powiązane

`session`, `session.changes`, `session.summary`, `jobs`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
