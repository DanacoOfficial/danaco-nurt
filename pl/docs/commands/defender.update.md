---
command: defender.update
group: defender
summary: Aktualizuje sygnatury Microsoft Defender.
since: 0.1.7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/defender.update.md -->
<!-- Responsibility:   Documents defender.update. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# defender.update

<a id="synopsis"></a>

## Składnia

```text
defender.update [name: value]...
```

<a id="description"></a>

## Opis

`defender.update` wywołuje statyczną metodę `Update` klasy `MSFT_MpSignature` i kończy się, gdy aktualizacja się skończy. Zastępuje `Update-MpSignature`. Podgląd podaje wersję sygnatur przed aktualizacją; nową odczytuje `defender.status`.

| `source` | Źródło |
|---|---|
| `server` | wewnętrzny serwer aktualizacji definicji |
| `microsoft_update` | Microsoft Update |
| `mmpc` | Microsoft Malware Protection Center |
| `share` | udział plikowy z ustawień |

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `source` | `enum(server\|microsoft_update\|mmpc\|share)` | brak | Źródło sygnatur; bez podania kolejność z ustawień. |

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
| Warunki odwracalności | Poprzednie sygnatury nie są zachowywane, więc aktualizacji nie można cofnąć. |
| Systemy operacyjne | `windows` |

<a id="examples"></a>

## Przykłady

Zaktualizuj sygnatury.

```nurt example
defender.update
```

Zaktualizuj z Microsoft Update.

```nurt example
defender.update source: microsoft_update
```

Zaktualizuj z Microsoft Malware Protection Center.

```nurt example
defender.update source: mmpc
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_STAGE_FAILED` | Metoda zwróciła kod błędu, na przykład bez dostępu do źródła; kod jest w szczegółach. | Sprawdź sieć i źródło. |
| `E_PERMISSION` | Użytkownik nie może aktualizować sygnatur. | Uruchom z podniesionymi uprawnieniami. |

<a id="related"></a>

## Powiązane

`defender.status` odczytuje wersję sygnatur, `defender.scan` skanuje z ich użyciem.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
