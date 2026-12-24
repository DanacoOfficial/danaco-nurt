---
command: trash.pin
group: trash
summary: Chroni wpisy kosza przed wygaśnięciem według kroków, wieku i rozmiaru albo zwalnia tę ochronę.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/trash.pin.md -->
<!-- Responsibility:   Documents trash.pin.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# trash.pin

<a id="synopsis"></a>

## Składnia

```text
trash.pin <id>... [name: value]...
```

<a id="description"></a>

## Opis

`trash.pin` chroni wpisy kosza przed wygaśnięciem z powodu limitu kroków,
limitu wieku i budżetu rozmiaru przez podany czas. Przypięty wpis pozostaje
możliwy do cofnięcia po nowszych operacjach, upływie czasu i innych wpisach,
które by go wygasiły. Przypięcie nigdy nie chroni wpisu przed odzyskaniem
miejsca, gdy wolumin potrzebuje miejsca dla użytkownika: wolne miejsce dla
użytkownika zawsze ma priorytet.

Bez `until` przypięcie trwa `nurt-trash.pin_max_age` (domyślnie 24 godziny).
Ponowne przypięcie przypiętego wpisu zastępuje jego przypięcie. `release: true`
usuwa przypięcia; zwolnione wpisy, które w tej chwili przekraczają limit,
wygasają od razu i są wymienione w `expired`.

Przypięcie jest zapisywane poza wpisem, w katalogu kosza każdego woluminu,
który przechowuje część operacji. Przypięcie nie zmienia ani wpisu, ani jego
skrótu, nie tworzy wpisu kosza i nie zużywa numeru operacji ani kroku.

Wpisy, które nie istnieją, wygasły albo zostały cofnięte, są wymienione w
`not_available` i pozostawione bez zmian. Gdy część wpisów została przypięta lub
zwolniona, pierwszy wiersz liczy je jako cele (`2 targets`), a rekord podaje
`changed`, `not_available` i `expired`. Gdy żaden wpis nie został przypięty ani
zwolniony, bo wszystkie podane wpisy są niedostępne, wywołanie kończy się
błędem `E_LOG_NOOP` i wymienia numery. Wynik nie podaje, kiedy przypięcie się
kończy; `history` pokazuje, czy operacja jest przypięta.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `list<int>` | brak | Wpisy do przypięcia lub zwolnienia. |
| `release` | `bool` | `false` | Zwalnia przypięcie zamiast je ustawiać. |
| `until` | `duration` | skonfigurowany maksymalny wiek przypięcia | Czas trwania przypięcia. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Przypięte wpisy nadal można zwolnić, gdy na woluminie zabraknie miejsca. |

<a id="examples"></a>

## Przykłady

Zachowaj możliwość cofnięcia operacji 18 przez domyślny czas:

```nurt example
trash.pin 18
```

Przypnij dwie operacje na trzy dni:

```nurt example
trash.pin 18 19 until: 3d
```

Zwolnij przypięcie operacji 18:

```nurt example
trash.pin 18 release: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_LOG_NOOP` | żaden z podanych wpisów nie jest dostępny (`entries_not_available`): nie istnieje, wygasł, został cofnięty albo należy do innego konta | wypisz wpisy poleceniem `history` i podaj numery dostępnych wpisów |
| `E_IO` | nie można zapisać pliku przypięcia woluminu albo kosz woluminu wpisu jest niedostępny | zamontuj wolumin i sprawdź jego kosz poleceniem `log.status` |
| `E_IN_USE` | inny proces zmienia kosz woluminu wpisu (przypina albo przenosi kosz) dłużej, niż wynosi limit czasu blokady; plik przypięć jest zmieniany pod tą blokadą, więc równoczesne przypięcia nie gubią się nawzajem | przypnij ponownie |

<a id="related"></a>

## Powiązane

`history`, `log.status`, `trash.limits`, `trash.purge`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
