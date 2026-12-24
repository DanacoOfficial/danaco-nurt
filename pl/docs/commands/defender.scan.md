---
command: defender.scan
group: defender
summary: Uruchamia szybkie, pełne lub wybrane skanowanie Microsoft Defender i czeka na jego koniec.
since: 0.1.7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/defender.scan.md -->
<!-- Responsibility:   Documents defender.scan. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# defender.scan

<a id="synopsis"></a>

## Składnia

```text
defender.scan [<kind>] [name: value]...
```

<a id="description"></a>

## Opis

`defender.scan` wywołuje statyczną metodę `Start` klasy `MSFT_MpScan` i kończy się, gdy skanowanie się skończy. Zastępuje `Start-MpScan`. Szybkie skanowanie czyta miejsca, w których zwykle zostaje złośliwe oprogramowanie, pełne każdy plik i działający program, wybrane pliki pod `path`. Znalezione zagrożenia odczytuje `defender.status threat`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `kind` | `enum(quick\|full\|custom)` | `quick` | Rodzaj skanowania. |
| `path` | `path` | brak | Plik lub katalog wybranego skanowania. |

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
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Skanowanie czyta pliki i może przenieść znalezione zagrożenia do kwarantanny; nie zmienia ustawień, które `undo` mogłoby przywrócić. |
| Systemy operacyjne | `windows` |

<a id="examples"></a>

## Przykłady

Uruchom szybkie skanowanie.

```nurt example
defender.scan
```

Przeskanuj jeden katalog.

```nurt example
defender.scan custom path: "C:/Users/user/Downloads"
```

Uruchom pełne skanowanie wszystkich plików i działających programów.

```nurt example
defender.scan full
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_MISSING_PARAM` | Wybrane skanowanie nie ma `path`. | Podaj `path`. |
| `E_INVALID_VALUE` | `path` podano dla skanowania szybkiego lub pełnego. | Użyj rodzaju custom. |
| `E_STAGE_FAILED` | Metoda zwróciła kod błędu; kod jest w szczegółach. | Odczytaj kod; sprawdź, czy Defender jest aktywnym programem antywirusowym. |
| `E_PERMISSION` | Użytkownik nie może uruchomić skanowania. | Uruchom z podniesionymi uprawnieniami. |

<a id="related"></a>

## Powiązane

`defender.status threat` wypisuje, co znalazło skanowanie, `defender.update` aktualizuje sygnatury przed skanowaniem.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
