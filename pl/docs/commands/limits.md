---
command: limits
group: system
summary: Wypisuje limity i maskę tworzenia plików, które dziedziczy program uruchomiony przez konsolę.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/limits.md -->
<!-- Responsibility:   Documents limits.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# limits

<a id="synopsis"></a>

## Składnia

```text
limits
```

<a id="description"></a>

## Opis

Wypisuje limity procesu konsoli, które dziedziczy program uruchomiony przez
`run`, o ile wywołanie lub sesja nie ustawiają innych wartości: `ulimit -a` i
`umask` powłoki.

Każdy rekord ma pola `name`, `soft`, `hard` i `unit`. Limit, którego system nie
ustawia, ma wartość `null` w `soft` i `hard`. Nazwy są nazwami parametrów
`run`, które ustawiają limity:

| Nazwa | Jednostka | Wywołanie uniksowe | Parametr `run` |
|---|---|---|---|
| `core_size` | bajty | `RLIMIT_CORE` | `core_dump: false` |
| `data_size` | bajty | `RLIMIT_DATA` | brak |
| `max_file_size` | bajty | `RLIMIT_FSIZE` | `max_file_size` |
| `max_open_files` | pliki | `RLIMIT_NOFILE` | `max_open_files` |
| `max_stack` | bajty | `RLIMIT_STACK` | `max_stack` |
| `max_cpu` | sekundy | `RLIMIT_CPU` | `max_cpu` |
| `max_processes` | procesy | `RLIMIT_NPROC` | `max_processes` |
| `max_memory` | bajty | `RLIMIT_AS` | `max_memory` |

W systemach uniksowych ostatnim rekordem jest `umask`: `soft` jest maską w
cyfrach ósemkowych zapisaną jako tekst, a `hard` ma wartość `null`. W systemie
Windows rekordy są limitami obiektu zadania, który zawiera konsolę, o ile ta
jest w takim obiekcie: `max_processes`, `max_memory`, `process_memory` i
`max_cpu`; Windows nie ma maski, ponieważ nowe pliki dostają domyślną listę
kontroli dostępu swojego katalogu, więc rekord `umask` nie występuje. Konsola,
która nie jest w obiekcie zadania, nie wypisuje niczego.

Wartości sesji (`session`) nie są wypisywane; stosują się do programów sesji
ponad tym, co wypisuje `limits`.

<a id="parameters"></a>

## Parametry

Polecenie nie ma parametrów.

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `any` |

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

Wypisanie limitów i maski.

```nurt example
limits
```

Odczyt limitu otwartych plików.

```nurt example
limits |> select name soft hard
```

Policzenie ustawionych limitów.

```nurt example
limits |> count
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_TYPE` | Polecenie otrzymało rekordy wejściowe. | Użyj `limits` jako pierwszego polecenia programu. |

<a id="related"></a>

## Powiązane

`session`, `run`, `exec`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
