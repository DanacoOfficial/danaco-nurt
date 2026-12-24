---
command: sandbox.discard
group: sandbox
summary: Usuwa z magazynu konta jedną warstwę albo wszystkie warstwy starsze niż podany czas; system pozostaje nietknięty.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/sandbox.discard.md -->
<!-- Responsibility:   Documents sandbox.discard.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-19 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.discard

<a id="synopsis"></a>

## Składnia

```text
sandbox.discard [<id>] [name: value]...
```

<a id="description"></a>

## Opis

`sandbox.discard` usuwa warstwy z kopiowaniem przy zapisie z magazynu konta wraz z ich zawartością. Pliki systemu nie są zmieniane: warstwa zawiera zapisy, które nigdy nie trafiły do systemu.

Z identyfikatorem polecenie usuwa tę warstwę w dowolnym stanie, także warstwę z uszkodzonym rekordem. Warstwa, której program działa albo której zmiany są właśnie eksportowane, jest odrzucana z kodem `E_IN_USE`. Z `older_than` polecenie usuwa każdą warstwę konta, której nie trzyma żaden proces i której ostatnie uruchomienie zakończyło się, albo która została utworzona, dawniej niż podany czas.

Podgląd wymienia warstwy i ich katalogi. Skutek jest nieodwracalny z powodem `purged`: zawartość odrzuconej warstwy nie jest zachowywana. Wynik zawiera jeden rekord rodzaju `effect` na warstwę, z celem `sandbox:sb<N>`, działaniem `discard` i licznikiem `bytes`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `text` | brak | Warstwa do odrzucenia, na przykład sb3; warstwa, której program działa, jest odrzucana z błędem. |
| `older_than` | `duration` | brak | Zamiast jednej warstwy każda warstwa konta, której nie trzyma żaden proces i której ostatnie uruchomienie zakończyło się dawniej. |

Wywołanie podaje `id` albo `older_than`.

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Zawartość odrzuconej warstwy przepada; pliki systemu nie są zmieniane. |
| Systemy operacyjne | `linux` |

<a id="examples"></a>

## Przykłady

Odrzucenie jednej warstwy:

```nurt example
sandbox.discard "sb3"
```

Odrzucenie każdej warstwy, której ostatnie uruchomienie zakończyło się ponad dzień temu:

```nurt example
sandbox.discard older_than: 1d
```

Odrzucenie warstwy utraconej po zakończeniu jej procesu:

```nurt example
sandbox.discard "sb7"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowe rozwiązanie |
|---|---|---|
| `E_OS_ONLY` | System nie jest Linuksem. | Uruchom polecenie na hoście z Linuksem przez `remote.run`. |
| `E_NOT_FOUND` | Warstwy nie ma w magazynie; `problem` ma wartość `sandbox`. | Wyświetl warstwy poleceniem `sandbox.list`. |
| `E_INVALID_VALUE` | Identyfikator nie jest literami `sb` z numerem. | Podaj warstwę tak, jak pokazuje ją `sandbox.list`. |
| `E_IN_USE` | Program warstwy działa albo jej zmiany są eksportowane. | Poczekaj na zakończenie programu. |
| `E_MISSING_PARAM` | Wywołanie nie podaje ani warstwy, ani `older_than`. | Podaj warstwę albo wiek. |
| `E_PARAM_CONFLICT` | Wywołanie podaje zarówno warstwę, jak i `older_than`. | Pozostaw jedno z nich. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |

<a id="related"></a>

## Powiązane

`sandbox.list`, `sandbox.show`, `trash.purge`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
