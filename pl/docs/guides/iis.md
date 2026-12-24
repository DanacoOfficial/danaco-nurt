---
name: iis
description: Administracja IIS bez modułów PowerShell: witryny, pule aplikacji, powiązania, aplikacje, katalogi wirtualne i ich stan.
commands: [iis.list, iis.site, iis.pool, iis.binding, iis.app, iis.state]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/iis.md -->
<!-- Responsibility:   Documents iis.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis

<a id="boundaries"></a>

## Granice

Polecenia grupy `iis` zarządzają Internet Information Services na hoście z systemem Windows. Konfiguracja IIS to jeden plik, `C:/Windows/System32/inetsrv/config/applicationHost.config`. Polecenia, które zmieniają witryny, pule aplikacji, powiązania, aplikacje i katalogi wirtualne, edytują ten plik w miejscu zmiany, pozostawiają resztę tekstu bez zmian (komentarze, wcięcia, kolejność atrybutów, końce wierszy) i zapisują go przez kosz, więc `undo` przywraca plik; IIS wczytuje go ponownie po zmianie. Stan witryny lub puli żyje w usłudze, a nie w pliku, więc `iis.state` uruchamia `appcmd.exe`. Nie są potrzebne ani moduły `WebAdministration` i `IISAdministration` programu PowerShell, ani `powershell.exe`.

Każde polecenie poza `iis.state` przyjmuje `config`, ścieżkę innego pliku. Polecenia działają wtedy w każdym systemie: kopię konfiguracji serwera, pobraną na komputer z systemem Linux lub macOS, można tam odczytać i edytować, a wynik odesłać. Bez `config` polecenia wymagają systemu Windows i gdzie indziej kończą się `E_OS_ONLY`; użytkownik potrzebuje prawa odczytu i zapisu pliku, które daje `privilege: elevated`.

Czego polecenia nie robią: certyfikatów powiązań, sekcji uwierzytelniania i autoryzacji, modułów, programów obsługi ani plików web.config aplikacji. Do tego, czego tu nie ma, sięgają `windows.cim` i `run`.

<a id="from-powershell-to-nurt"></a>

## Od PowerShell do Nurt

| PowerShell | Nurt |
|---|---|
| `Get-Website` | `iis.list` |
| `Get-Website -Name shop` | `iis.list "shop"` |
| `Get-WebAppPoolState`, `Get-IISAppPool` | `iis.list kind: pool` |
| `Get-WebBinding -Name shop` | `iis.list kind: binding site: "shop"` |
| `Get-WebApplication -Site shop` | `iis.list kind: application site: "shop"` |
| `Get-WebVirtualDirectory -Site shop` | `iis.list kind: vdir site: "shop"` |
| `(Get-WebsiteState -Name shop).Value` | `iis.list "shop" state: true` |

<a id="sites-pools-bindings-and-applications"></a>

## Witryny, pule, powiązania i aplikacje

| PowerShell | Nurt |
|---|---|
| `New-Website -Name shop -PhysicalPath D:\sites\shop -Port 8080 -HostHeader shop.example.com` | `iis.site create "shop" path: "D:/sites/shop" port: 8080 host: "shop.example.com"` |
| `Remove-Website -Name shop` | `iis.site remove "shop"` |
| `New-WebAppPool -Name ApiPool` | `iis.pool create "ApiPool"` |
| `Remove-WebAppPool -Name ApiPool` | `iis.pool remove "ApiPool"` |
| `New-WebBinding -Name shop -Protocol https -Port 443 -HostHeader www.shop.example.com` | `iis.binding add "shop" protocol: https host: "www.shop.example.com"` |
| `Remove-WebBinding -Name shop -Port 80` | `iis.binding remove "shop" port: 80` |
| `New-WebApplication -Site shop -Name api -PhysicalPath D:\api -ApplicationPool ApiPool` | `iis.app add "shop" "/api" physical_path: "D:/api" pool: "ApiPool"` |
| `Remove-WebApplication -Site shop -Name api` | `iis.app remove "shop" "/api"` |
| `New-WebVirtualDirectory -Site shop -Name static -PhysicalPath D:\static` | `iis.app add "shop" "/static" kind: vdir physical_path: "D:/static"` |
| `Remove-WebVirtualDirectory -Site shop -Name static` | `iis.app remove "shop" "/static" kind: vdir` |
| `Start-Website shop`, `Stop-Website shop` | `iis.state start "shop"`, `iis.state stop "shop"` |
| `Start-WebAppPool ApiPool`, `Stop-WebAppPool ApiPool` | `iis.state start "ApiPool" kind: pool`, `iis.state stop "ApiPool" kind: pool` |
| `Restart-WebAppPool ApiPool` | `iis.state recycle "ApiPool" kind: pool` |

<a id="undo"></a>

## Cofanie

| Polecenie | Cofnięcie |
|---|---|
| `iis.site`, `iis.pool`, `iis.binding`, `iis.app` | Kosz przywraca `applicationHost.config`; katalogi na dysku nie są dotykane. |
| `iis.state` `start`, `stop` | Zmiana przeciwna. |
| `iis.state` `recycle` | Nieodwracalne: procesy robocze kończą się, a ich pamięć jest odrzucana. |

Podgląd (`preview: true`) pokazuje zmianę celu i katalogi, które pozostają. Każde polecenie to jedna zmiana z jednym wpisem kosza; `undo` przywraca plik do stanu sprzed tej zmiany.

<a id="limits"></a>

## Ograniczenia

- Zmiana pliku dociera do IIS, gdy IIS ją zauważy, zwykle od razu; witryna z `start: false` pozostaje zatrzymana do `iis.state start`.
- Dwie witryny nie mogą mieć tego samego powiązania: `iis.site create` i `iis.binding add` odmawiają, a komunikat wskazuje witrynę, która je ma.
- Pula, której używa aplikacja albo ustawienia domyślne witryn, nie jest usuwana.
- Skaner pliku rozumie elementy, atrybuty, komentarze, CDATA i encje. Plik, który nie jest poprawnym XML, kończy się `E_INVALID_VALUE` z numerem wiersza.

<a id="checking-on-a-host"></a>

## Sprawdzenie na hoście

Testy jednostkowe działają w każdym systemie: skaner i edytor XML na próbkach pliku, polecenia na atrapie systemu. Scenariusz dla hosta z systemem Windows i rolą Web-Server to `tools/windows/iis-check.nurt`, uruchamiany przez `nurt script` w sesji z podniesionymi uprawnieniami: tworzy pulę, witrynę, powiązanie, aplikację i katalog, zatrzymuje i uruchamia witrynę, recykluje pulę, cofa każdą zmianę i usuwa to, co utworzył.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
