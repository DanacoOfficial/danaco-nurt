---
command: iis.site
group: iis
summary: Tworzy lub usuwa witrynę IIS w pliku applicationHost.config.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/iis.site.md -->
<!-- Responsibility:   Documents iis.site.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.site

<a id="synopsis"></a>

## Składnia

```text
iis.site <action> <name> [name: value]...
```

<a id="description"></a>

## Opis

`iis.site` tworzy lub usuwa witrynę Internet Information Services przez edycję `applicationHost.config`. Polecenie zastępuje `New-Website`, `New-IISSite` i `Remove-Website` i nie wymaga modułu PowerShell.

`create` dodaje witrynę z aplikacją główną (`/`), której katalogiem jest `path`, w puli aplikacji `pool` albo domyślnej puli serwera, z jednym powiązaniem zbudowanym z `protocol`, `address`, `port` i `host`. Identyfikatorem jest `id` albo następny wolny. Witryna trafia za ostatnią witryną, a reszta pliku pozostaje bez zmian: komentarze, wcięcia, kolejność atrybutów i końce wierszy. Nazwa istniejącej witryny (wielkość liter jest pomijana), identyfikator, który ma inna witryna, i powiązanie, które ma inna witryna, kończą się `E_EXISTS`; pula, która nie istnieje, kończy się `E_NOT_FOUND`. `path` nie musi jeszcze istnieć; podgląd podaje katalog.

`remove` usuwa element witryny wraz z jej aplikacjami i powiązaniami. Katalogi witryny pozostają na dysku.

Zmiana jest zmianą celu `iis:site:<name>`. Plik przechodzi przez kosz: `undo` go przywraca, a IIS wczytuje go ponownie. Polecenie wymaga prawa zapisu pliku; `privilege: elevated` uruchamia je jako administrator. Bez `config` polecenie wymaga systemu Windows.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `action` | `enum(create\|remove)` | wymagany | Tworzy witrynę albo ją usuwa. |
| `name` | `text` | wymagany | Nazwa witryny. |
| `path` | `text` | brak | Katalog aplikacji głównej nowej witryny; wymagany dla create. |
| `protocol` | `enum(http\|https)` | `http` | Protokół pierwszego powiązania. |
| `address` | `text` | `"*"` | Adres IP pierwszego powiązania; `*` oznacza każdy adres. |
| `port` | `int` | brak | Port pierwszego powiązania; 80 dla http i 443 dla https, gdy pominięty. |
| `host` | `text` | `""` | Nazwa hosta pierwszego powiązania; każda nazwa, gdy pusta. |
| `pool` | `text` | brak | Pula aplikacji aplikacji głównej; domyślna pula serwera, gdy pominięta. |
| `id` | `int` | brak | Identyfikator witryny; następny wolny, gdy pominięty. |
| `start` | `bool` | `true` | Uruchamia witrynę razem z usługą. |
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
| Warunki odwracalności | `undo` przywraca plik konfiguracji z kosza. Katalogi usuniętej witryny pozostają na dysku. |

<a id="examples"></a>

## Przykłady

Utworzenie witryny na porcie 8080 dla nazwy hosta.

```nurt example
iis.site create "shop" path: "D:/sites/shop" port: 8080 host: "shop.example.com"
```

Utworzenie witryny z własną pulą.

```nurt example
iis.site create "api" path: "D:/sites/api" pool: "ApiPool"
```

Podgląd usunięcia witryny.

```nurt example
iis.site remove "shop" preview: true
```

Usunięcie witryny.

```nurt example
iis.site remove "shop"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | Nie podano `config`, a system nie jest Windows. | Wskaż plik przez `config` albo uruchom polecenie na hoście. |
| `E_MISSING_PARAM` | Brakuje `action`, `name` albo, dla create, `path`. | Podaj parametr. |
| `E_EXISTS` | Witryna ma tę nazwę lub identyfikator albo inna witryna ma to powiązanie. | Wybierz inną wartość; zobacz `iis.list`. |
| `E_NOT_FOUND` | Witryna, pula lub plik nie istnieje. | Sprawdź za pomocą `iis.list`. |
| `E_INVALID_VALUE` | Nazwa, port lub adres jest nieprawidłowy albo plik nie jest poprawnym XML. | Odczytaj komunikat. |
| `E_PERMISSION` | Użytkownik nie może zapisać pliku. | Uruchom z `privilege: elevated`. |

<a id="related"></a>

## Powiązane

`iis.list` pokazuje wynik, `iis.binding` dodaje powiązania, `iis.app` dodaje aplikacje, `iis.pool` tworzy pule, `iis.state` uruchamia i zatrzymuje.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
