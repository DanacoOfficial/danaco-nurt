---
command: iis.list
group: iis
summary: List IIS sites, application pools, bindings, applications and virtual directories from applicationHost.config.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/iis.list.md -->
<!-- Responsibility:   Documents iis.list. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.list

## Synopsis

```text
iis.list [<name>] [name: value]...
```

## Description

`iis.list` reads the configuration of Internet Information Services from the file `applicationHost.config` and returns one record for each object. It replaces `Get-Website`, `Get-IISSite`, `Get-WebAppPoolState`, `Get-IISAppPool`, `Get-WebBinding`, `Get-WebApplication` and `Get-WebVirtualDirectory`, and it needs no PowerShell module.

| `kind` | Fields |
|---|---|
| `site` | `name`, `id`, `auto_start`, `pool`, `physical_path` (of the root application), `bindings` (list of `protocol/address:port:host`), `applications` (number) |
| `pool` | `name`, `runtime`, `pipeline`, `auto_start` |
| `binding` | `site`, `protocol`, `address`, `port`, `host` |
| `application` | `site`, `path`, `pool`, `physical_path` |
| `vdir` | `site`, `application`, `path`, `physical_path` |

`name` is a name or a pattern with `*` and `?`, compared without regard to case: the names of sites and pools, or the paths of applications and directories. `site` limits the kinds `binding`, `application` and `vdir` to the sites that match. With `state: true` every site and pool gets the field `state` (`started` or `stopped`), read through `appcmd.exe`, which needs Windows. The command reads a pattern that matches nothing as an empty list.

The file is `C:/Windows/System32/inetsrv/config/applicationHost.config`; `config` names another file, for example a copy of the configuration of a server that was fetched to this computer, and then the command runs on every system. Without `config` the command needs Windows and ends with `E_OS_ONLY` elsewhere. Reading the file may need the privilege `administrator`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | none | Name or wildcard pattern of the sites or pools; of the applications or directories by path. |
| `kind` | `enum(site\|pool\|binding\|application\|vdir)` | `site` | What to list. |
| `site` | `text` | none | Name or wildcard pattern of the site for the kinds binding, application and vdir. |
| `state` | `bool` | `false` | Add the running state of every site or pool, read through appcmd.exe; needs Windows. |
| `config` | `text` | none | Absolute path of the configuration file; C:/Windows/System32/inetsrv/config/applicationHost.config when omitted, which needs Windows. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `any` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| External use | `system_program`: `appcmd`; The configuration is read from the file; appcmd.exe is run only to read the state of a site or a pool when state is true. |

## Examples

List the sites with their bindings.

```nurt example
iis.list
```

List the sites that are stopped.

```nurt example
iis.list state: true |> filter state == "stopped"
```

List the application pools that use the classic pipeline.

```nurt example
iis.list kind: pool |> filter pipeline == "Classic"
```

List the bindings of the sites whose name starts with shop.

```nurt example
iis.list kind: binding site: "shop*"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | No `config` is given and the system is not Windows. | Name the file with `config` or run the command on the host. |
| `E_NOT_FOUND` | The file does not exist; the role Web-Server is not installed. | Install the role or check `config`. |
| `E_INVALID_VALUE` | The file is not well-formed XML or is not applicationHost.config; the message names the line. | Check the file. |
| `E_PERMISSION` | The user may not read the file. | Run elevated. |

## Related

`iis.site`, `iis.pool`, `iis.binding` and `iis.app` change the configuration; `iis.state` starts and stops.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
