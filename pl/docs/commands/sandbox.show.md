---
command: sandbox.show
group: sandbox
summary: Pokazuje jedną warstwę, czyli jej rekord, kroki planu montowań, uruchomione programy, próby połączeń albo wszystkie.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/sandbox.show.md -->
<!-- Responsibility:   Documents sandbox.show.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.show

<a id="synopsis"></a>

## Składnia

```text
sandbox.show <id> [name: value]...
```

<a id="description"></a>

## Opis

`sandbox.show` zwraca to, co magazyn konta zawiera o jednej warstwie z kopiowaniem przy zapisie. Z `part: summary` zwraca rekord rodzaju `sandbox` warstwy, z tymi samymi polami co `sandbox.list`. Z `part: mounts` zwraca kroki planu montowań warstwy, po jednym rekordzie rodzaju `map` na krok; warstwa, która nigdy nie działała, nie ma planu i nie daje rekordów. Z `part: processes` zwraca programy uruchomione przez procesy warstwy, po jednym rekordzie rodzaju `sandbox_process` na uruchomienie w ich kolejności; z `part: network` zwraca próby połączeń, po jednym rekordzie rodzaju `sandbox_net` na adres, port, protokół i werdykt. Z `part: all` zwraca rekord warstwy, kroki, programy i próby, w tej kolejności.

| Pole kroku | Znaczenie |
|---|---|
| `layer` | identyfikator warstwy |
| `no` | numer kroku, od 1 |
| `step` | `overlay_at`, `bind_alias`, `bind_readonly`, `passthrough`, `kernel` albo `hide` |
| `mount_point`, `path` | punkt montowania albo ukryta ścieżka kroku `hide` |
| `k`, `of`, `subpath` | numer nakładki, a dla widoku nakładka, którą pokazuje, i jej część |
| `device`, `root`, `fs_type`, `lower_readonly` | system plików nakładki |
| `kind` | co buduje krok `kernel` (`proc`, `sys`, `dev`, `empty`) albo co zakrywa krok `hide` (`dir`, `file`) |

Ścieżka, która nie jest poprawnym UTF-8, jest pokazywana jako `b64:` i jej bajty w base64.

| Pole rekordu `sandbox_process` | Znaczenie |
|---|---|
| `layer`, `no` | identyfikator warstwy i numer uruchomienia, od 1 |
| `pid`, `ns_pid` | identyfikator procesu na hoście i wewnątrz warstwy |
| `ppid_no`, `depth` | numer uruchomienia programu nadrzędnego i liczba programów powyżej |
| `argv`, `exe`, `cwd` | argumenty z sekretami zastąpionymi przez `***`, plik programu w postaci podanej przy uruchomieniu, katalog roboczy |
| `uid`, `started_ms` | identyfikator użytkownika na hoście i milisekundy od początku uruchomienia |

| Pole rekordu `sandbox_net` | Znaczenie |
|---|---|
| `layer`, `no` | identyfikator warstwy i numer grupy prób, od 1 |
| `pid`, `process_no` | proces i numer uruchomienia programu pierwszej próby |
| `call`, `family`, `proto` | `connect` albo `sendto`; `inet`, `inet6`, `unix` albo `other`; `tcp`, `udp` albo `unknown` |
| `address`, `port` | adres, ścieżka gniazda albo `@nazwa` gniazda abstrakcyjnego oraz port |
| `verdict`, `errno` | `blocked`, `allowed` albo `observed` oraz błąd przekazany programowi przez warstwę |
| `count`, `first_ms`, `last_ms` | liczba prób oraz milisekundy od początku uruchomienia do pierwszej i ostatniej |

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `text` | wymagany | Warstwa, na przykład sb3. |
| `part` | `enum(summary\|mounts\|processes\|network\|all)` | `summary` | Rekord warstwy, kroki planu montowań jako rekordy `map`, uruchomione programy jako rekordy `sandbox_process`, próby połączeń jako rekordy `sandbox_net` albo wszystkie. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `sandbox`, `map`, `sandbox_process`, `sandbox_net` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Systemy operacyjne | `linux` |

<a id="examples"></a>

## Przykłady

Rekord warstwy:

```nurt example
sandbox.show "sb3"
```

Plan montowań warstwy:

```nurt example
sandbox.show "sb3" part: mounts
```

Próby połączeń warstwy poza interfejs pętli zwrotnej:

```nurt example
sandbox.show "sb3" part: network |> filter verdict != "allowed"
```

Tylko montowania, które warstwa pozostawia w trybie tylko do odczytu:

```nurt example
sandbox.show "sb3" part: mounts |> filter step == "bind_readonly"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowe rozwiązanie |
|---|---|---|
| `E_OS_ONLY` | System nie jest Linuksem. | Uruchom polecenie na hoście z Linuksem przez `remote.run`. |
| `E_NOT_FOUND` | Warstwy nie ma w magazynie; `problem` ma wartość `sandbox`. | Wyświetl warstwy poleceniem `sandbox.list`. |
| `E_INVALID_VALUE` | Identyfikator nie jest literami `sb` z numerem. | Podaj warstwę tak, jak pokazuje ją `sandbox.list`. |
| `E_SANDBOX_CORRUPT` | Rekord, plan albo plik zdarzeń warstwy jest uszkodzony. | Odrzuć warstwę poleceniem `sandbox.discard`. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |

<a id="related"></a>

## Powiązane

`sandbox.list`, `sandbox.discard`, `sandbox.check`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
