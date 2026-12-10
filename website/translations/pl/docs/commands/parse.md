---
command: parse
group: text
summary: Wyodrębnia pola z tekstu za pomocą nazwanych grup wyrażenia regularnego.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/parse.md -->
<!-- Responsibility:   Documents parse.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# parse

## Składnia {#synopsis}

```text
line|match|content |> parse <pattern>
```

## Opis {#description}

`parse` dopasowuje `pattern` do tekstu każdego rekordu i daje rekord `row`,
którego `cells` są nazwanymi grupami dopasowania, jako tekst; grupa, która nie
uczestniczy w dopasowaniu, ma wartość `null`. Grupy są nazywane za pomocą
`(?<name>…)`. Wiersz zachowuje `path` swojego rekordu wejściowego.

Nazwane grupy są adresowane bezpośrednio w kolejnych etapach: `group level`,
`select level message` i `filter level == "ERROR"` odczytują komórkę `level`, a
zapis `cells.level` nadal działa. Gdy wiersz ma pole i komórkę o tej samej nazwie,
pierwszeństwo ma pole; polami wiersza są `path`, `no` i `table`. Nazwa, która nie
jest ani polem, ani komórką, kończy się błędem `E_UNKNOWN_FIELD`, a błąd wymienia
pola razem z komórkami.

| Wejście | Tekst | Wiersze |
|---|---|---|
| `line` | `text` | jeden wiersz dla pierwszego dopasowania, numerowany według wiersza |
| `match` | `line`, cały wiersz dopasowania | jeden wiersz dla pierwszego dopasowania, numerowany według wiersza |
| `content` | `text`, odczytywany wiersz po wierszu | jeden wiersz dla pierwszego dopasowania w każdym wierszu, numerowany według wiersza |

Rekord `content`, który daje `read`, jest przetwarzany dokładnie tak jak rekordy
`line` z `lines`: wzorzec jest dopasowywany do jednego wiersza naraz, więc
`read "/home/user/app.log" |> parse …` i `lines "/home/user/app.log" |> parse …`
dają te same wiersze. Gdy rekord `content` zawiera zakres wierszy, numerowanie
zaczyna się od początku zakresu.

Rekordy, do których wzorzec nie pasuje, nie dają wiersza. Etap jest leniwy i
zachowuje nagłówek strumienia.

## Parametry {#parameters}

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `pattern` | `regex` | wymagany | Wzorzec, którego nazwane grupy stają się polami. |

## Wejście i wyjście {#input-and-output}

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `line`, `match`, `content` | `row` |

## Skutek {#effect}

| Właściwość | Wartość |
|---|---|
| Kategoria | `transform` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

## Przykłady {#examples}

Podział wierszy kosza na poziom i komunikat:

```nurt example
lines "/home/user/app.log" |> parse /(?<level>[A-Z]+) (?<message>.*)/
```

Zliczenie wierszy kosza dla każdego poziomu; `level` jest nazwaną grupą wzorca:

```nurt example
read "/home/user/app.log" |> parse /^(?<level>[A-Z]+) (?<message>.*)$/ |> group level
```

Zachowanie komunikatów wierszy z poziomem `ERROR`:

```nurt example
lines "/home/user/app.log" |> parse /(?<level>[A-Z]+) (?<message>.*)/ |> filter level == "ERROR" |> select level message
```

Odczyt ustawień z pliku środowiska:

```nurt example
read "/home/user/app.env" |> parse /^(?<key>\w+)=(?<value>.*)$/m
```

Wyodrębnienie nazwy i liczby z wierszy znalezionych przez wyszukiwanie:

```nurt example
search /port/ "/home/user/app.conf" |> parse /(?<name>\w+)\s*=\s*(?<value>\d+)/
```

## Błędy {#errors}

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | wzorzec nie ma nazwanych grup | nazwij grupy, na przykład `(?<level>\w+)` |
| `E_REGEX` | wzorzec nie kompiluje się | popraw wzorzec |
| `E_TYPE` | rekordy wejściowe nie są `line`, `match` ani `content` | najpierw odczytaj tekst za pomocą `lines`, `search` lub `read` |

## Powiązane {#related}

`split`, `search`, `lines`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
