---
name: iis
description: Administering IIS without the PowerShell modules: sites, application pools, bindings, applications, virtual directories and their state.
commands: [iis.list, iis.site, iis.pool, iis.binding, iis.app, iis.state]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/iis.md -->
<!-- Responsibility:   Guide: administering IIS without the PowerShell modules: sites, application pools, bindings, applications, virtual directories and their state. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis

## Boundaries

The commands of the group `iis` manage Internet Information Services on a Windows host. The configuration of IIS is one file, `C:/Windows/System32/inetsrv/config/applicationHost.config`. The commands that change sites, application pools, bindings, applications and virtual directories edit that file at the place of the change, keep the rest of the text as it is (comments, indentation, the order of attributes, the line ends) and write it through the trash, so `undo` restores the file; IIS reads it again when it changes. The state of a site or a pool lives in the service, not in the file, so `iis.state` runs `appcmd.exe`. Neither the modules `WebAdministration` and `IISAdministration` of PowerShell nor `powershell.exe` are needed.

Every command except `iis.state` takes `config`, the path of another file. The commands then run on every system: a copy of the configuration of a server, fetched to a Linux or macOS computer, can be read and edited there, and the result sent back. Without `config` the commands need Windows and end with `E_OS_ONLY` elsewhere; the user needs the right to read and write the file, which `privilege: elevated` gives.

What the commands do not do: certificates of bindings, authentication and authorization sections, the modules, the handlers and the web.config files of applications. `windows.cim` and `run` reach what is not here.

## From PowerShell to Nurt

| PowerShell | Nurt |
|---|---|
| `Get-Website` | `iis.list` |
| `Get-Website -Name shop` | `iis.list "shop"` |
| `Get-WebAppPoolState`, `Get-IISAppPool` | `iis.list kind: pool` |
| `Get-WebBinding -Name shop` | `iis.list kind: binding site: "shop"` |
| `Get-WebApplication -Site shop` | `iis.list kind: application site: "shop"` |
| `Get-WebVirtualDirectory -Site shop` | `iis.list kind: vdir site: "shop"` |
| `(Get-WebsiteState -Name shop).Value` | `iis.list "shop" state: true` |

## Sites, pools, bindings and applications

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

## Undo

| Command | Undo |
|---|---|
| `iis.site`, `iis.pool`, `iis.binding`, `iis.app` | The trash restores `applicationHost.config`; the directories on disk are not touched. |
| `iis.state` `start`, `stop` | The opposite change. |
| `iis.state` `recycle` | Irreversible: the worker processes end and their memory is discarded. |

The preview (`preview: true`) shows the change of the target and the directories that stay. Every command is one change with one trash entry; `undo` restores the file to the state before that change.

## Limits

- A change of the file reaches IIS when IIS notices it, usually at once; a site that has `start: false` stays stopped until `iis.state start`.
- Two sites cannot have the same binding: `iis.site create` and `iis.binding add` refuse, and the message names the site that has it.
- A pool that an application or the defaults of the sites use is not removed.
- The scanner of the file understands elements, attributes, comments, CDATA and entities. A file that is not well-formed ends with `E_INVALID_VALUE` and the line.

## Checking on a host

The unit tests run on every system: the scanner and the editor of the XML on samples of the file, the commands on a fake system. The scenario for a Windows host with the role Web-Server is `tools/windows/iis-check.nurt`, run with `nurt script` in an elevated session: it creates a pool, a site, a binding, an application and a directory, stops and starts the site, recycles the pool, undoes each change and removes what it created.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
