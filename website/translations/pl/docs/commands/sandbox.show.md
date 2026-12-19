---
command: sandbox.show
group: sandbox
summary: Pokazuje jedną warstwę, czyli jej rekord, kroki planu montowań albo oba.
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
<!-- Version:          0.1.13, 2026-12-19 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.show

## Składnia {#synopsis}

```text
sandbox.show <id> [name: value]...
```

## Opis {#description}

`sandbox.show` zwraca to, co magazyn konta zawiera o jednej warstwie z kopiowaniem przy zapisie. Z `part: summary` zwraca rekord rodzaju `sandbox` warstwy, z tymi samymi polami co `sandbox.list`. Z `part: mounts` zwraca kroki planu montowań warstwy, po jednym rekordzie rodzaju `map` na krok; warstwa, która nigdy nie działała, nie ma planu i nie daje rekordów. Z `part: all` zwraca rekord warstwy, a po nim kroki.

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

## Parametry {#parameters}

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `text` | wymagany | Warstwa, na przykład sb3. |
| `part` | `enum(summary\|mounts\|all)` | `summary` | Rekord warstwy, kroki planu montowań jako rekordy `map` albo oba. |

## Wejście i wyjście {#input-and-output}

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `sandbox`, `map` |

## Skutek {#effect}

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Systemy operacyjne | `linux` |

## Przykłady {#examples}

Rekord warstwy:

```nurt example
sandbox.show "sb3"
```

Plan montowań warstwy:

```nurt example
sandbox.show "sb3" part: mounts
```

Tylko montowania, które warstwa pozostawia w trybie tylko do odczytu:

```nurt example
sandbox.show "sb3" part: mounts |> filter step == "bind_readonly"
```

## Błędy {#errors}

| Kod | Znaczenie | Typowe rozwiązanie |
|---|---|---|
| `E_OS_ONLY` | System nie jest Linuksem. | Uruchom polecenie na hoście z Linuksem przez `remote.run`. |
| `E_NOT_FOUND` | Warstwy nie ma w magazynie; `problem` ma wartość `sandbox`. | Wyświetl warstwy poleceniem `sandbox.list`. |
| `E_INVALID_VALUE` | Identyfikator nie jest literami `sb` z numerem. | Podaj warstwę tak, jak pokazuje ją `sandbox.list`. |
| `E_SANDBOX_CORRUPT` | Rekord albo plan warstwy jest uszkodzony. | Odrzuć warstwę poleceniem `sandbox.discard`. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |

## Powiązane {#related}

`sandbox.list`, `sandbox.discard`, `sandbox.check`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
