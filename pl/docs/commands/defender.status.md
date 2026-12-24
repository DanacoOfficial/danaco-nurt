---
command: defender.status
group: defender
summary: Odczytuje stan Microsoft Defender, jego ustawienia, znalezione zagrożenia lub ich wykrycia.
since: 0.1.7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/defender.status.md -->
<!-- Responsibility:   Documents defender.status. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# defender.status

<a id="synopsis"></a>

## Składnia

```text
defender.status [<kind>] [name: value]...
```

<a id="description"></a>

## Opis

`defender.status` czyta dostawcę `root\Microsoft\Windows\Defender` usługi WMI i zwraca jeden rekord na obiekt. Zastępuje `Get-MpComputerStatus`, `Get-MpPreference`, `Get-MpThreat` i `Get-MpThreatDetection`.

| `kind` | Klasa | Zwykłe właściwości |
|---|---|---|
| `status` | `MSFT_MpComputerStatus` | przełączniki ochrony, wersje i daty sygnatur oraz silnika, końce ostatnich skanowań |
| `preference` | `MSFT_MpPreference` | ochrona w czasie rzeczywistym, wykluczenia, harmonogram skanowania, odstęp aktualizacji |
| `threat` | `MSFT_MpThreat` | identyfikator, nazwa, waga, kategoria, czy aktywne i czy uruchomione, zasoby |
| `detection` | `MSFT_MpThreatDetection` | identyfikator, zagrożenie, czasy, stan, wynik akcji, zasoby, proces |

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `kind` | `enum(status\|preference\|threat\|detection)` | `status` | Co odczytać. |
| `properties` | `list<text>` | brak | Właściwości do zwrócenia; bez podania zwykłe. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `cim_object` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Systemy operacyjne | `windows` |

<a id="examples"></a>

## Przykłady

Odczytaj, czy ochrona działa i jak stare są sygnatury.

```nurt example
defender.status
```

Wypisz wykluczenia.

```nurt example
defender.status preference properties: ["ExclusionPath", "ExclusionExtension", "ExclusionProcess"]
```

Wypisz aktywne zagrożenia.

```nurt example
defender.status threat |> filter properties."IsActive" == true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_NOT_FOUND` | Brak dostawcy Defender: Defender nie jest zainstalowany albo zastąpił go inny program antywirusowy. | Odczytaj stan centrum zabezpieczeń Windows. |
| `E_PERMISSION` | Użytkownik nie może odczytać ustawień Defender. | Uruchom z podniesionymi uprawnieniami. |

<a id="related"></a>

## Powiązane

`defender.scan` uruchamia skanowanie, `defender.update` aktualizuje sygnatury, `defender.exclusion` zmienia wykluczenia.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
