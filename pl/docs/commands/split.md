---
command: split
group: text
summary: Dzieli wiersze na kolumny według separatora.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/split.md -->
<!-- Responsibility:   Documents split.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# split

<a id="synopsis"></a>

## Składnia

```text
line |> split <delimiter> [name: value]...
```

<a id="description"></a>

## Opis

`split` dzieli `text` każdego rekordu `line` w miejscu `delimiter` i zwraca
rekord `row`, którego `cells` są częściami, jako tekst. Separator tekstowy
jest dopasowywany dosłownie; wyrażenie regularne pasuje do dowolnego
separatora, który opisuje, na przykład `/\s+/` dla ciągów białych znaków.

Komórki są nazywane kolejno według `names`. Części ponad liczbę nazw są
nazywane `c<n>` według ich pozycji od 1, a nazwy ponad liczbę części
otrzymują `null`. Bez `names` komórki mają nazwy `c1`, `c2` i tak dalej. Wiersz
zachowuje `path` oraz numer wiersza `no` swojego wiersza. Etap jest leniwy i
zachowuje nagłówek strumienia.

Komórki są adresowane bezpośrednio w kolejnych etapach: `group role`,
`select id role` i `filter role == "admin"` odczytują komórkę `role`, a zapis
`cells.role` nadal działa. Gdy wiersz ma pole i komórkę o tej samej nazwie,
pierwszeństwo ma komórka; polami wiersza są `path`, `no` i `table`. Nazwa, która nie
jest ani polem, ani komórką, kończy się błędem `E_UNKNOWN_FIELD`, a błąd wymienia
pola razem z komórkami.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `delimiter` | `text \| regex` | wymagany | Tekst lub wzorzec separatora. |
| `names` | `list<text>` | brak | Nazwy kolumn. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `line` | `row` |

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

Podział wierszy CSV na ponumerowane kolumny:

```nurt example
lines "/home/user/data.csv" |> split ","
```

Podział wierszy CSV po nagłówku na nazwane kolumny:

```nurt example
lines "/home/user/data.csv" |> skip 1 |> split "," names: ["id", "name"]
```

Podział kolumn rozdzielonych białymi znakami:

```nurt example
lines "/home/user/table.txt" |> split /\s+/ names: ["user", "shell"]
```

Zliczenie użytkowników każdej powłoki z odczytem kolumny po jej nazwie:

```nurt example
lines "/home/user/table.txt" |> split /\s+/ names: ["user", "shell"] |> group shell
```

Zachowanie dwóch nazwanych kolumn wierszy spełniających warunek:

```nurt example
lines "/home/user/data.csv" |> skip 1 |> split "," names: ["id", "name", "role"] |> filter role == "admin" |> select id name
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | separator jest pustym tekstem | podaj co najmniej jeden znak |
| `E_REGEX` | wzorzec separatora się nie kompiluje | popraw wzorzec |
| `E_TYPE` | rekordy wejściowe nie są rekordami `line` albo `names` nie jest listą tekstów | odczytaj plik za pomocą `lines`; zapisz nazwy jako `["a", "b"]` |

<a id="related"></a>

## Powiązane

`parse`, `lines`, `skip`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
