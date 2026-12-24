---
command: iis.app
group: iis
summary: Dodaje lub usuwa aplikację albo katalog wirtualny witryny IIS.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/iis.app.md -->
<!-- Responsibility:   Documents iis.app.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.app

<a id="synopsis"></a>

## Składnia

```text
iis.app <action> <site> <path> [name: value]...
```

<a id="description"></a>

## Opis

`iis.app` dodaje lub usuwa aplikację albo katalog wirtualny witryny Internet Information Services przez edycję `applicationHost.config`. Polecenie zastępuje `New-WebApplication`, `Remove-WebApplication`, `New-WebVirtualDirectory` i `Remove-WebVirtualDirectory`.

Z `kind: application` (domyślnie) polecenie dodaje aplikację pod ścieżką `path` w witrynie, z katalogiem `physical_path` i pulą `pool` albo domyślną pulą serwera, lub ją usuwa. Aplikacja główna `/` należy do witryny i jest usuwana przez `iis.site remove`.

Z `kind: vdir` polecenie dodaje katalog wirtualny pod ścieżką `path` do aplikacji `application` (aplikacji głównej, gdy pominięta), z katalogiem `physical_path`, lub go usuwa. Katalog główny aplikacji należy do aplikacji.

Ścieżka zaczyna się od `/`, nie ma pustej części ani ukośnika odwrotnego; końcowy `/` jest pomijany. Istniejąca aplikacja lub katalog kończą `add` błędem `E_EXISTS`, a pula, która nie istnieje, błędem `E_NOT_FOUND`. Katalogi na dysku nie są dotykane.

Zmiana jest zmianą celu `iis:application:<site><path>` albo `iis:vdir:<site><application><path>`. Plik przechodzi przez kosz, a `undo` go przywraca. Bez `config` polecenie wymaga systemu Windows.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `action` | `enum(add\|remove)` | wymagany | Dodaje aplikację lub katalog albo je usuwa. |
| `site` | `text` | wymagany | Nazwa witryny. |
| `path` | `text` | wymagany | Ścieżka w witrynie, na przykład /api; dla katalogu ścieżka w aplikacji. |
| `kind` | `enum(application\|vdir)` | `application` | Aplikacja albo katalog wirtualny. |
| `physical_path` | `text` | brak | Katalog na dysku; wymagany dla add. |
| `application` | `text` | `"/"` | Aplikacja, która zawiera katalog wirtualny. |
| `pool` | `text` | brak | Pula aplikacji nowej aplikacji; domyślna pula serwera, gdy pominięta. |
| `config` | `text` | brak | Bezwzględna ścieżka pliku konfiguracji; C:/Windows/System32/inetsrv/config/applicationHost.config, gdy pominięte, co wymaga systemu Windows. |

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
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `builtin` |
| Warunki odwracalności | `undo` przywraca plik konfiguracji z kosza. Katalogi na dysku pozostają. |

<a id="examples"></a>

## Przykłady

Dodanie aplikacji z własną pulą.

```nurt example
iis.app add "shop" "/api" physical_path: "D:/sites/shop-api" pool: "ApiPool"
```

Dodanie katalogu wirtualnego do aplikacji głównej.

```nurt example
iis.app add "shop" "/static" kind: vdir physical_path: "D:/static"
```

Usunięcie aplikacji.

```nurt example
iis.app remove "shop" "/api"
```

Usunięcie katalogu wirtualnego.

```nurt example
iis.app remove "shop" "/static" kind: vdir
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | Nie podano `config`, a system nie jest Windows. | Wskaż plik przez `config` albo uruchom polecenie na hoście. |
| `E_MISSING_PARAM` | Brakuje `physical_path` przy add. | Podaj katalog. |
| `E_EXISTS` | Witryna ma już aplikację lub katalog. | Wybierz inną ścieżkę. |
| `E_NOT_FOUND` | Witryna, aplikacja, katalog, pula lub plik nie istnieje. | Sprawdź za pomocą `iis.list`. |
| `E_INVALID_VALUE` | Ścieżka jest nieprawidłowa albo do usunięcia wskazano aplikację lub katalog główny. | Odczytaj komunikat. |
| `E_PERMISSION` | Użytkownik nie może zapisać pliku. | Uruchom z `privilege: elevated`. |

<a id="related"></a>

## Powiązane

`iis.list kind: application` i `kind: vdir` je wylistowują, `iis.pool` tworzy pule, `iis.site` tworzy witryny.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
