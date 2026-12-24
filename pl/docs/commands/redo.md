---
command: redo
group: core
summary: Stosuje ponownie cofniętą operację.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/redo.md -->
<!-- Responsibility:   Documents redo.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# redo

<a id="synopsis"></a>

## Składnia

```text
redo [<id>] [name: value]...
```

<a id="description"></a>

## Opis

`redo` stosuje ponownie zmiany odwrócone przez cofnięcie (undo). `id` to numer operacji cofnięcia, taki jak na liście `history` (zapis `op: N` lub `operation: N` jest poprawiany na `id: N`, tak jak w `undo`); bez niego wybierane jest najnowsze dostępne cofnięcie sesji; wywołanie bez sesji bierze najnowsze cofnięcie wykonane bez sesji. Zmiany, które Nurt wycofał sam, bo nie powiódł się `verify` albo późniejszy krok tego samego programu, nie są cofnięciem i nigdy nie są wybierane.

Operacja cofnięcia jest odwracana jako całość. Dla cofnięcia jednego pliku (`undo file:`) lub wybranych elementów (`undo N paths:`) ponownie stosowane są tylko te elementy, które cofnięcie przywróciło.

Zanim cokolwiek zostanie zapisane, każdy element jest porównywany ze stanem zapisanym przez cofnięcie, tym samym sprawdzeniem co w `undo`. Późniejsza operacja na tych samych plikach powoduje niepowodzenie porównania, więc ponowienie nigdy nie nadpisuje nowszej pracy: przy `on_conflict: report` (domyślnie) wywołanie kończy się błędem `E_LOG_CONFLICT` i nic się nie zmienia. Gdy scalanie rozstrzyga każdą różnicę, pierwszym programem w `fix` jest `redo N on_conflict: merge`.

Przy `on_conflict: merge` plik tekstowy zmieniony po cofnięciu otrzymuje ponownie zmiany operacji i zachowuje każdą późniejszą zmianę: ponowienie jest cofnięciem operacji cofnięcia, scalanym tak jak `undo … on_conflict: merge`, z zawartością zachowaną przed cofnięciem, zawartością po nim i zawartością bieżącą. Późniejsza zmiana wiersza zmienionego przez operację, plik binarny albo każda różnica, która nie jest zmianą treści tekstu, kończy się błędem `E_LOG_CONFLICT` i nic się nie zmienia. Wynik wymienia scalone pliki w `merged` tak jak `undo`. Inne wartości `on_conflict` kończą się błędem `E_INVALID_VALUE`; aby nadpisać późniejsze zmiany, cofnij operację cofnięcia poleceniem `undo N on_conflict: force`.

Operacja cofnięcia otrzymuje stan `undone`. Operacje, które cofnęła, pozostają `undone`; ich zmiany są teraz przechowywane przez operację ponowienia, którą cofa się poleceniem `undo` jak każdą inną operację.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `int` | najnowsza cofnięta operacja | Cofnięta operacja do ponownego zastosowania: numer cofniętej operacji albo cofnięcia, które ją cofnęło. |
| `on_conflict` | `enum(report\|merge)` | `report` | Zachowanie, gdy pliki zmieniły się po cofnięciu: report kończy się błędem E_LOG_CONFLICT i wymienia różnice; merge ponownie stosuje zmiany operacji w tekście zmienionym później, zachowuje późniejsze zmiany i kończy się błędem E_LOG_CONFLICT przy każdej różnicy, której nie da się scalić. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Ponowne zastosowanie najnowszego cofnięcia sesji:

```nurt example
redo
```

Ponowne zastosowanie operacji cofnięcia 42:

```nurt example
redo 42
```

Ponowne zastosowanie operacji cofnięcia 42 w pliku edytowanym po cofnięciu, z
zachowaniem późniejszych edycji:

```nurt example
redo 42 on_conflict: merge
```

Odwrócenie ponowienia przez jego cofnięcie:

```nurt example
undo 43
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_LOG_NOOP` | nie ma cofnięcia do ponowienia, operacja nie jest cofnięciem albo została już ponowiona | wyświetl operacje poleceniem `history` |
| `E_TRASH_EXPIRED` | operacja cofnięcia wygasła; nic się nie zmieniło | brak; zmian nie można już zastosować z kosza |
| `E_LOG_CONFLICT` | pliki zmieniły się po cofnięciu; nic się nie zmieniło; przy `on_conflict: merge` `overlaps` wymienia pliki, których scalanie nie może ponownie zastosować | `redo N on_conflict: merge` albo sprawdź różnice w `conflicts` |
| `E_INVALID_VALUE` | `on_conflict` nie jest ani `report`, ani `merge` | użyj `report` albo `merge` |
| `E_LOG_PARTIAL` | elementy operacji cofnięcia zostały zwolnione w celu odzyskania miejsca; nic się nie zmieniło | `undo N on_conflict: partial` z operacją cofnięcia |
| `E_TRASH_CORRUPT` | operacja cofnięcia nie przeszła kontroli integralności | `nurt trash salvage` |
| `E_UNSUPPORTED` | kosz nie może przywrócić elementu (jego poprzedni stan nie został zachowany albo jest to zmiana nazwy klucza dostawcy); nic się nie zmieniło | zastosuj zmianę ponownie oryginalnym poleceniem |
| `E_STALE` | element zmienił się w trakcie ponowienia; ponowienie zostało wycofane | powtórz ponowienie |

<a id="related"></a>

## Powiązane

`undo`, `history`, `help skill: "trash-undo"`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
