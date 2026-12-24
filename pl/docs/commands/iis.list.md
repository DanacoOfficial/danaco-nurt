---
command: iis.list
group: iis
summary: Wylistowuje witryny, pule aplikacji, powiązania, aplikacje i katalogi wirtualne IIS z pliku applicationHost.config.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/iis.list.md -->
<!-- Responsibility:   Documents iis.list.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.list

<a id="synopsis"></a>

## Składnia

```text
iis.list [<name>] [name: value]...
```

<a id="description"></a>

## Opis

`iis.list` odczytuje konfigurację Internet Information Services z pliku `applicationHost.config` i zwraca po jednym rekordzie dla każdego obiektu. Polecenie zastępuje `Get-Website`, `Get-IISSite`, `Get-WebAppPoolState`, `Get-IISAppPool`, `Get-WebBinding`, `Get-WebApplication` i `Get-WebVirtualDirectory` i nie wymaga modułu PowerShell.

| `kind` | Pola |
|---|---|
| `site` | `name`, `id`, `auto_start`, `pool`, `physical_path` (aplikacji głównej), `bindings` (lista `protocol/address:port:host`), `applications` (liczba) |
| `pool` | `name`, `runtime`, `pipeline`, `auto_start` |
| `binding` | `site`, `protocol`, `address`, `port`, `host` |
| `application` | `site`, `path`, `pool`, `physical_path` |
| `vdir` | `site`, `application`, `path`, `physical_path` |

`name` to nazwa lub wzorzec z `*` i `?`, porównywane bez rozróżniania wielkości liter: nazwy witryn i pul albo ścieżki aplikacji i katalogów. `site` ogranicza rodzaje `binding`, `application` i `vdir` do pasujących witryn. Z `state: true` każda witryna i pula dostaje pole `state` (`started` lub `stopped`), odczytane przez `appcmd.exe`, co wymaga systemu Windows. Wzorzec, który nic nie obejmuje, daje pustą listę.

Plik to `C:/Windows/System32/inetsrv/config/applicationHost.config`; `config` wskazuje inny plik, na przykład kopię konfiguracji serwera pobraną na ten komputer, a wtedy polecenie działa w każdym systemie. Bez `config` polecenie wymaga systemu Windows i gdzie indziej kończy się `E_OS_ONLY`. Odczyt pliku może wymagać uprawnienia `administrator`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | brak | Nazwa lub wzorzec witryn albo pul; aplikacji lub katalogów według ścieżki. |
| `kind` | `enum(site\|pool\|binding\|application\|vdir)` | `site` | Co wylistować. |
| `site` | `text` | brak | Nazwa lub wzorzec witryny dla rodzajów binding, application i vdir. |
| `state` | `bool` | `false` | Dodaje stan działania każdej witryny lub puli, odczytany przez appcmd.exe; wymaga systemu Windows. |
| `config` | `text` | brak | Bezwzględna ścieżka pliku konfiguracji; C:/Windows/System32/inetsrv/config/applicationHost.config, gdy pominięte, co wymaga systemu Windows. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `any` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| External use | `system_program`: `appcmd`; Konfiguracja jest odczytywana z pliku; appcmd.exe jest uruchamiany tylko do odczytu stanu witryny albo puli, gdy state ma wartość true. |

<a id="examples"></a>

## Przykłady

Lista witryn z powiązaniami.

```nurt example
iis.list
```

Lista witryn, które są zatrzymane.

```nurt example
iis.list state: true |> filter state == "stopped"
```

Lista pul aplikacji z klasycznym potokiem.

```nurt example
iis.list kind: pool |> filter pipeline == "Classic"
```

Lista powiązań witryn, których nazwa zaczyna się od shop.

```nurt example
iis.list kind: binding site: "shop*"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | Nie podano `config`, a system nie jest Windows. | Wskaż plik przez `config` albo uruchom polecenie na hoście. |
| `E_NOT_FOUND` | Plik nie istnieje; rola Web-Server nie jest zainstalowana. | Zainstaluj rolę albo sprawdź `config`. |
| `E_INVALID_VALUE` | Plik nie jest poprawnym XML albo nie jest applicationHost.config; komunikat wskazuje wiersz. | Sprawdź plik. |
| `E_PERMISSION` | Użytkownik nie może odczytać pliku. | Uruchom z podniesionymi uprawnieniami. |

<a id="related"></a>

## Powiązane

`iis.site`, `iis.pool`, `iis.binding` i `iis.app` zmieniają konfigurację; `iis.state` uruchamia i zatrzymuje.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
