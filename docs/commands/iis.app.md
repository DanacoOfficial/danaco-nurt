---
command: iis.app
group: iis
summary: Add or remove an application or a virtual directory of an IIS site.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/iis.app.md -->
<!-- Responsibility:   Documents iis.app. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.app

## Synopsis

```text
iis.app <action> <site> <path> [name: value]...
```

## Description

`iis.app` adds or removes an application or a virtual directory of a site of Internet Information Services, by editing `applicationHost.config`. It replaces `New-WebApplication`, `Remove-WebApplication`, `New-WebVirtualDirectory` and `Remove-WebVirtualDirectory`.

With `kind: application` (the default) the command adds the application at `path` in the site, with the directory `physical_path` and the pool `pool` or the default of the server, or removes it. The root application `/` belongs to the site and is removed with `iis.site remove`.

With `kind: vdir` the command adds the virtual directory at `path` to the application `application` (the root application when omitted), with the directory `physical_path`, or removes it. The root directory of an application belongs to the application.

A path starts with `/` and has no empty part and no backslash; a trailing `/` is dropped. An application or a directory that exists ends the `add` with `E_EXISTS`, and a pool that does not exist ends it with `E_NOT_FOUND`. The directories on disk are not touched.

The change is a change of the target `iis:application:<site><path>` or `iis:vdir:<site><application><path>`. The file goes through the journal and `undo` restores it. Without `config` the command needs Windows.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `action` | `enum(add\|remove)` | required | Add the application or directory, or remove it. |
| `site` | `text` | required | Name of the site. |
| `path` | `text` | required | Path in the site, such as /api; for a directory, the path in the application. |
| `kind` | `enum(application\|vdir)` | `application` | An application or a virtual directory. |
| `physical_path` | `text` | none | Directory on disk; required for add. |
| `application` | `text` | `"/"` | Application that holds the virtual directory. |
| `pool` | `text` | none | Application pool of the new application; the default of the server when omitted. |
| `config` | `text` | none | Absolute path of the configuration file; C:/Windows/System32/inetsrv/config/applicationHost.config when omitted, which needs Windows. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `builtin` |
| Reversibility conditions | `undo` restores the configuration file from the journal. The directories on disk stay. |

## Examples

Add an application with its own pool.

```nurt example
iis.app add "shop" "/api" physical_path: "D:/sites/shop-api" pool: "ApiPool"
```

Add a virtual directory to the root application.

```nurt example
iis.app add "shop" "/static" kind: vdir physical_path: "D:/static"
```

Remove the application.

```nurt example
iis.app remove "shop" "/api"
```

Remove the virtual directory.

```nurt example
iis.app remove "shop" "/static" kind: vdir
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | No `config` is given and the system is not Windows. | Name the file with `config` or run the command on the host. |
| `E_MISSING_PARAM` | `physical_path` of an add is missing. | Give the directory. |
| `E_EXISTS` | The site has the application or the directory. | Choose another path. |
| `E_NOT_FOUND` | The site, the application, the directory, the pool or the file does not exist. | Check with `iis.list`. |
| `E_INVALID_VALUE` | A path is not valid, or the root application or directory is named for removal. | Read the message. |
| `E_PERMISSION` | The user may not write the file. | Run with `privilege: elevated`. |

## Related

`iis.list kind: application` and `kind: vdir` list them, `iis.pool` creates pools, `iis.site` creates sites.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
