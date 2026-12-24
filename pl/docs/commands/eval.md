---
command: eval
group: text
summary: Uruchamia tekst jako program Nurt, który tylko czyta, i zwraca jego rekordy.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/eval.md -->
<!-- Responsibility:   Documents eval.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# eval

<a id="synopsis"></a>

## Składnia

```text
eval <program>
```

<a id="description"></a>

## Opis

`eval` uruchamia tekst jako program Nurt i zwraca rekordy tego programu.
Rozpoczyna potok, więc rekordy można przekazać do dalszych etapów. Jest
postacią Nurt `eval` powłoki i `Invoke-Expression` w przypadku, gdy program
buduje tekst zapytania: ścieżka, filtr albo polecenie programu odczytującego
pochodzi z wartości.

Tekst nie zasługuje na większe zaufanie niż tekst żądania. Przechodzi przez ten
sam parser, te same korekty, ten sam binder, planer i wykonawcę, z tym samym
katalogiem, tą samą konfiguracją i tymi samymi limitami, więc każda kontrola,
która dotyczy programu, dotyczy także jego. `eval` dodaje trzy reguły:

- Program tylko czyta. Tekst, który zmienia świat, czyli program ze skutkiem
  dla plików, programów, usług, rejestru albo repozytorium, jest odrzucany
  błędem `E_ARG` przed uruchomieniem czegokolwiek; taki program uruchamia się
  osobnym wywołaniem, które ma własny wpis w koszu i własne zatwierdzenie.
- Tekst nie wywołuje `eval`. Program, który buduje program, który buduje
  program, jest odrzucany błędem `E_ARG`.
- Tekst nie widzi nazw programu wokół siebie. Wartość trafia do tekstu przez
  dołączenie jej do niego znakiem `+`; wartość staje się wtedy częścią
  programu, parsowaną tymi samymi regułami co reszta tekstu, więc wartość
  zawierająca cudzysłów albo koniec wiersza zmienia program, tak jak w
  powłoce.

Ścieżki względne tekstu są liczone od parametru wywołania `base` programu wokół.
Błąd parsowania, wiązania albo wykonania tekstu jest błędem etapu `eval`, z
własnym kodem i pozycją w tekście.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `program` | `text` | wymagany | Tekst programu do uruchomienia. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `any` |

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

Uruchomienie tekstu zawierającego program odczytujący.

```nurt example
eval "evaluate 6 * 7"
```

```text expected
42
```

Uruchomienie tekstu zawierającego cudzysłowy.

```nurt example
eval "evaluate \"Release \" + \"1.0\""
```

```text expected
Release 1.0
```

Uruchomienie tekstu z rozmiarem i przekazanie jego rekordów dalej.

```nurt example
eval "evaluate 1.5gib / 3" |> count
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_ARG` | tekst zmienia świat albo wywołuje `eval` | uruchom program zmieniający osobnym wywołaniem; zapisz program wewnętrzny bez `eval` |
| `E_SYNTAX` | tekst nie jest programem Nurt | popraw tekst; pozycja jest pozycją w tekście |
| `E_TYPE` | wartość nie jest tekstem | podaj tekst albo zbuduj go przez `+` |
| `E_MISSING_PARAM` | brakuje tekstu | podaj tekst jako pierwszy argument |

<a id="related"></a>

## Powiązane

`evaluate`, `next`, `help`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
