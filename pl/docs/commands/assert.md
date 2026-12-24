---
command: assert
group: core
summary: Zatrzymuje program z błędem E_ASSERT, chyba że rekordy spełniają jeden warunek.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/assert.md -->
<!-- Responsibility:   Documents assert.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# assert

<a id="synopsis"></a>

## Składnia

```text
any |> assert (count: <range> | paths: <range> | exit_code: <range> | all: <expression> | any: <expression> | empty: <bool> | contains: <text> | if_match: <text>)
```

<a id="description"></a>

## Opis

`assert` odczytuje całe wejście, sprawdza dokładnie jeden warunek i, gdy
warunek jest spełniony, przekazuje rekordy dalej bez zmian, z ich nagłówkiem
i kolejnością. Gdy warunek nie jest spełniony, program zatrzymuje się z błędem
`E_ASSERT`; błąd zawiera `expected`, `actual` oraz `sample` obejmujący do pięciu
rekordów lub ścieżek.

Gdy `exit_code` nie jest spełniony dla wyniku uruchomienia (rekordu `exec`), błąd
zawiera również `details.exec`, czyli dowody niepowodzenia, tak aby przyczyna nie
wymagała drugiego wywołania: `command`, `exit_code`, `diagnostics` (narzędzie,
liczby błędów i ostrzeżeń oraz pierwsze najwyżej 10 błędów, tylko dla znanego
narzędzia), `tail` (ostatnie najwyżej 10 wierszy wyjścia) i `output_file`. Tekst
błędu pokazuje liczniki, błędy w postaci `exec error file:line:col  code  message`
oraz plik z całym wyjściem.

| Warunek | Jest spełniony, gdy |
|---|---|
| `count` | liczba rekordów mieści się w zakresie; po zmianie liczba jej celów |
| `paths` | liczba różnych wartości `path` mieści się w zakresie; po zmianie liczba ścieżek jej zmian |
| `exit_code` | każdy rekord ma `exit_code` w zakresie; kończy się niepowodzeniem, gdy nie uruchomiono żadnego programu |
| `all` | wyrażenie ma wartość `true` dla każdego rekordu |
| `any` | wyrażenie ma wartość `true` dla co najmniej jednego rekordu |
| `empty` | wejście nie ma rekordów (`true`) albo ma rekordy (`false`) |
| `contains` | treść rekordu zawiera ten tekst: `stdout` i `stderr` uruchomienia lub zadania, `text` pliku, wiersza, dopasowania lub węzła, `value` elementu (liczba jako tekst jej cyfr); pole opisujące rekord (`command`, `etag`, `path`, `encoding`) nie jest przeszukiwane; rekord innego rodzaju jest przeszukiwany we wszystkich polach tekstowych |
| `if_match` | każdy rekord wejściowy ma podany `etag`; kończy się niepowodzeniem bez wejścia |

Przed skutkiem (etap `3`) nieudana asercja niczego nie zmienia. Po skutku
(etap `5a`), na przykład po `run`, skutek pozostaje, raport jest kompletny,
a błąd ma etap `5a`; skutek wycofuje wyłącznie `verify`.

Po zmianie wejściem jest jeden rekord `effect` niezależnie od liczby celów.
Gdy ten rekord podaje `targets`, `count` sprawdza tę liczbę, a `paths` różne
ścieżki jej zmian: `replace "a" "b" in: "/f" |> assert count: 1` kończy się
`E_ASSERT`, gdy nic nie zostało dopasowane. Cel to wpis, który zmiana
zmieniła, dla `replace` plik: kilka zamian w jednym pliku to jeden cel,
a dopasowanie zastąpione tym samym tekstem niczego nie zmienia. Liczbę zamian
sprawdza `expect` polecenia `replace`. Etap `count` po zmianie nadal zwraca
liczbę rekordów. Po uruchomieniu programu (`run`, zadanie, przebieg testów)
oraz po zmianie, której rekord nie podaje `targets`, `count` liczy rekordy,
tak jak przed skutkiem.

Zakres zapisuje się jako `5`, `1..5`, `40..` lub `..9`; obie granice są
włączone.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `count` | `range` | jeden z `condition` | Oczekiwana liczba rekordów. |
| `paths` | `range` | jeden z `condition` | Oczekiwana liczba różnych ścieżek. |
| `exit_code` | `range` | jeden z `condition` | Oczekiwany kod zakończenia uruchomionych programów. |
| `all` | `expression` | jeden z `condition` | Warunek, który spełnia każdy rekord. |
| `any` | `expression` | jeden z `condition` | Warunek, który spełnia co najmniej jeden rekord. |
| `empty` | `bool` | jeden z `condition` | Czy nie ma rekordów. |
| `contains` | `text` | jeden z `condition` | Tekst, który zawiera treść rekordów. |
| `if_match` | `text` | jeden z `condition` | Oczekiwany etag pliku wejściowego. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `any` | `same` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `check` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Sprawdzenie, że wyszukiwanie znalazło dokładnie dwa pliki, zanim zostaną zmienione:

```nurt example
search /oldName\(/ "/home/user/project/src" |> assert paths: 2
```

Zatrzymanie, gdy liczba plików różni się od oczekiwanej:

```nurt example
find "/home/user/project" glob: "*.md" |> assert count: 2
```

Sprawdzenie kodu zakończenia programu po jego uruchomieniu:

```nurt example
run ["go", "test", "./..."] cwd: "/home/user/project" |> assert exit_code: 0
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_ASSERT` | warunek nie jest spełniony; `expected`, `actual` i `sample` go opisują; dla `exit_code` na uruchomieniu `details.exec` zawiera przyczynę | popraw wejście lub oczekiwaną wartość; dla nieudanego uruchomienia popraw wymienione błędy |
| `E_MISSING_PARAM` | nie podano żadnego warunku | podaj jeden z parametrów |
| `E_PARAM_CONFLICT` | podano więcej niż jeden warunek; `fix` wymienia każdy osobno | zostaw jeden warunek na `assert`, połącz kilka etapów w łańcuch |
| `E_TYPE` | warunek ma wartość innego typu albo `all`/`any` daje wartość inną niż `bool` | użyj typu parametru |

<a id="related"></a>

## Powiązane

`verify`, `count`, `filter`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
