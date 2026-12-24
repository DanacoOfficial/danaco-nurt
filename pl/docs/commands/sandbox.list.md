---
command: sandbox.list
group: sandbox
summary: Wyświetla warstwy sesji w kolejności numerów wraz ze stanem, rozmiarami i kolejnymi krokami; najpierw usuwa warstwy, których retencja już nie przechowuje.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/sandbox.list.md -->
<!-- Responsibility:   Documents sandbox.list.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-19 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.list

<a id="synopsis"></a>

## Składnia

```text
sandbox.list [name: value]...
```

<a id="description"></a>

## Opis

`sandbox.list` zwraca jeden rekord rodzaju `sandbox` dla każdej warstwy z kopiowaniem przy zapisie należącej do sesji, w kolejności numerów `sb1`, `sb2` i dalszych. Warstwy są przechowywane w magazynie konta, w katalogu `<state>/sandbox/` katalogu stanu silnika.

Przed odczytem wykazu retencja usuwa warstwy, których konfiguracja już nie przechowuje: zakończone warstwy starsze niż `sandbox.retention`, warstwy `pending` i `partial` starsze niż `sandbox.pending_max_age` oraz najstarsze zakończone warstwy ponad `sandbox.max_layers` albo `sandbox.store_max_size`. Warstwa, którą trzyma proces, nigdy nie jest usuwana. Niepowodzenie retencji pozostawia warstwy do następnego wywołania i nie ukrywa wykazu.

Warstwa w stanie `creating`, `running` albo `exporting`, której proces się zakończył, jest pokazywana jako `lost`; warstwa kontynuowana kolejnym uruchomieniem odzyskuje wcześniejszy stan i zmiany. Warstwa z uszkodzonym rekordem jest pomijana w wykazie; `sandbox.show` podaje rodzaj uszkodzenia, a `sandbox.discard` ją usuwa.

| Pole | Znaczenie |
|---|---|
| `id` | identyfikator `sb<N>` |
| `state` | `creating`, `running`, `exporting`, `pending`, `partial`, `committed`, `discarded`, `failed` albo `lost` |
| `session` | sesja, która utworzyła warstwę |
| `created`, `finished` | utworzenie i koniec ostatniego uruchomienia |
| `mode`, `identity`, `net`, `store` | sposób działania warstwy: tryb, tożsamość programu, sieć i magazyn zapisów |
| `command`, `cwd`, `exit_code` | program pierwszego uruchomienia, jego katalog i kod wyjścia ostatniego uruchomienia |
| `limit`, `used` | największy rozmiar zapisów i rozmiar magazynu warstwy |
| `mounts_overlaid`, `mounts_readonly`, `mounts_hidden` | liczba nakładek, montowań tylko do odczytu i ukrytych ścieżek |
| `entries`, `created_files`, `modified`, `deleted`, `attributes`, `links`, `conflicts` | liczniki zmian |
| `processes`, `net_attempts` | liczba zarejestrowanych procesów i prób połączeń |
| `applied`, `committed_op` | czy wszystkie zmiany są w systemie oraz operacja dziennika ostatniego zatwierdzenia |
| `notes` | krótkie uwagi, na przykład `fs_readonly:/mnt/data` |
| `next` | gotowe wiersze programu z kolejnymi krokami |

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `state` | `enum(any\|creating\|running\|exporting\|pending\|partial\|committed\|discarded\|failed\|lost)` | `any` | Tylko warstwy w tym stanie; warstwa, której proces zakończył się w trakcie uruchomienia, ma stan `lost`. |
| `all_sessions` | `bool` | `false` | Także warstwy pozostałych sesji konta. |
| `limit` | `int` | brak | Tylko podana liczba ostatnich warstw. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `sandbox` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Systemy operacyjne | `linux` |

Polecenie nie zmienia żadnego pliku systemu; retencja usuwa warstwy wyłącznie z magazynu konta.

<a id="examples"></a>

## Przykłady

Wykaz warstw sesji:

```nurt example
sandbox.list
```

Warstwy oczekujące na zatwierdzenie albo odrzucenie:

```nurt example
sandbox.list state: pending
```

Trzy ostatnie warstwy wszystkich sesji konta:

```nurt example
sandbox.list all_sessions: true limit: 3 |> select id state session used
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowe rozwiązanie |
|---|---|---|
| `E_OS_ONLY` | System nie jest Linuksem. | Uruchom polecenie na hoście z Linuksem przez `remote.run`. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |
| `E_IO` | Nie można odczytać magazynu warstw. | Sprawdź dysk, na którym leży `<state>/sandbox/`. |
| `E_PERMISSION` | Konto nie ma prawa odczytu magazynu warstw. | Sprawdź uprawnienia katalogu `<state>/sandbox/`. |

<a id="related"></a>

## Powiązane

`sandbox.show`, `sandbox.discard`, `sandbox.check`, `run`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
