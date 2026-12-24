---
command: defender.exclusion
group: defender
summary: Dodaje lub usuwa wykluczenie Microsoft Defender: ścieżkę, rozszerzenie nazwy pliku lub proces.
since: 0.1.7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/defender.exclusion.md -->
<!-- Responsibility:   Documents defender.exclusion. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# defender.exclusion

<a id="synopsis"></a>

## Składnia

```text
defender.exclusion <value> [name: value]...
```

<a id="description"></a>

## Opis

`defender.exclusion` wywołuje statyczną metodę `Add` lub `Remove` klasy `MSFT_MpPreference` z `ExclusionPath`, `ExclusionExtension` albo `ExclusionProcess`. Zastępuje `Add-MpPreference -ExclusionPath` i `Remove-MpPreference -ExclusionPath` oraz ich odmiany dla rozszerzeń i procesów. Wartość, która już jest na liście albo której już nie ma, zostaje bez zmian: raport podaje `unchanged`. Wartości są porównywane bez rozróżniania wielkości liter.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `value` | `text` | wymagany | Ścieżka, rozszerzenie (na przykład `log`) lub program wykluczenia. |
| `kind` | `enum(path\|extension\|process)` | `path` | Lista wykluczeń. |
| `action` | `enum(add\|remove)` | `add` | Dodaje wartość do listy albo ją usuwa. |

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
| Skutek | `external` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | `undo` wykonuje zmianę przeciwną: usuwa dodane wykluczenie i dodaje usunięte. |
| Systemy operacyjne | `windows` |

<a id="examples"></a>

## Przykłady

Wyklucz katalog kompilacji ze skanowania.

```nurt example
defender.exclusion "C:/src/app/target"
```

Wyklucz pliki z rozszerzeniem log.

```nurt example
defender.exclusion "log" kind: extension
```

Usuń wykluczenie.

```nurt example
defender.exclusion "C:/src/app/target" action: remove
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_MISSING_PARAM` | Brakuje `value`. | Podaj wartość. |
| `E_INVALID_VALUE` | Wartość jest pusta albo `kind` lub `action` nie jest jednym ze słów. | Podaj wartość i słowo z listy. |
| `E_STAGE_FAILED` | Metoda zwróciła kod błędu; kod jest w szczegółach. | Odczytaj kod; ustawienie zasad grupy może zabraniać zmiany. |
| `E_PERMISSION` | Użytkownik nie może zmieniać ustawień Defender. | Uruchom z podniesionymi uprawnieniami. |

<a id="related"></a>

## Powiązane

`defender.status preference` wypisuje wykluczenia, `undo` cofa zmianę.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
