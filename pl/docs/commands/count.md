---
command: count
group: core
summary: Zlicza rekordy.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/count.md -->
<!-- Responsibility:   Documents count.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# count

<a id="synopsis"></a>

## Składnia

```text
any |> count
```

<a id="description"></a>

## Opis

`count` odczytuje całe wejście i podaje liczbę rekordów jako `int`.
Rekordy nie są przechowywane w pamięci. Puste wejście daje 0.

`count` zlicza rekordy plików przed skutkiem oraz rekordy skutku po nim
(etap `5a`), na przykład rekordy `exec` uruchomionego programu. Po zmianie podaje
liczbę celów, które zmiana objęła, tak jak `assert count:`:
`replace "old" "new" in: "/srv/app" |> count` podaje liczbę zmienionych plików.

<a id="parameters"></a>

## Parametry

Polecenie nie ma parametrów.

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `any` | `int` |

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

Zliczenie plików projektu:

```nurt example
find "/home/user/project" |> count
```

Zliczenie wierszy pustego pliku daje 0:

```nurt example
lines "/home/user/empty.txt" |> count
```

Zliczenie wyników uruchomienia programu:

```nurt example
run ["git", "status", "--short"] cwd: "/home/user/project" |> count
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_TYPE` | wejście jest pojedynczą wartością, a nie rekordami | zastosuj `count` do etapu, który tworzy rekordy |

<a id="related"></a>

## Powiązane

`assert`, `summarize`, `group`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
