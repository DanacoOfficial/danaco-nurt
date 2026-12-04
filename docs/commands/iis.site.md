---
command: iis.site
group: iis
summary: Create or remove an IIS site in applicationHost.config.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/iis.site.md -->
<!-- Responsibility:   Documents iis.site. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.site

## Synopsis

```text
iis.site <action> <name> [name: value]...
```

## Description

`iis.site` creates or removes a site of Internet Information Services by editing `applicationHost.config`. It replaces `New-Website`, `New-IISSite` and `Remove-Website`, and it needs no PowerShell module.

`create` adds a site with a root application (`/`) whose directory is `path`, in the application pool `pool` or the default of the server, and with one binding built from `protocol`, `address`, `port` and `host`. The identifier is `id` or the next free one. The site is placed after the last site, and the rest of the file stays as it is: comments, indentation, the order of attributes and the line ends. The name of a site that exists already (case is ignored), an identifier that another site has and a binding that another site has end with `E_EXISTS`; a pool that does not exist ends with `E_NOT_FOUND`. `path` is not required to exist yet; the preview states the directory.

`remove` deletes the site element with its applications and bindings. The directories of the site stay on disk.

The change is a change of the target `iis:site:<name>`. The file goes through the journal: `undo` restores it, and IIS reads it again. The command needs the rights to write the file; `privilege: elevated` runs it as the administrator. Without `config` the command needs Windows.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `action` | `enum(create\|remove)` | required | Create the site or remove it. |
| `name` | `text` | required | Name of the site. |
| `path` | `text` | none | Directory of the root application of the new site; required for create. |
| `protocol` | `enum(http\|https)` | `http` | Protocol of the first binding. |
| `address` | `text` | `"*"` | IP address of the first binding; `*` is every address. |
| `port` | `int` | none | Port of the first binding; 80 for http and 443 for https when omitted. |
| `host` | `text` | `""` | Host name of the first binding; every name when empty. |
| `pool` | `text` | none | Application pool of the root application; the default of the server when omitted. |
| `id` | `int` | none | Identifier of the site; the next free one when omitted. |
| `start` | `bool` | `true` | Start the site together with the service. |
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
| Reversibility conditions | `undo` restores the configuration file from the journal. The directories of a removed site stay on disk. |

## Examples

Create a site on port 8080 for a host name.

```nurt example
iis.site create "shop" path: "D:/sites/shop" port: 8080 host: "shop.example.com"
```

Create a site with its own pool.

```nurt example
iis.site create "api" path: "D:/sites/api" pool: "ApiPool"
```

Preview the removal of a site.

```nurt example
iis.site remove "shop" preview: true
```

Remove the site.

```nurt example
iis.site remove "shop"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | No `config` is given and the system is not Windows. | Name the file with `config` or run the command on the host. |
| `E_MISSING_PARAM` | `action`, `name` or, for create, `path` is missing. | Give the parameter. |
| `E_EXISTS` | A site has the name or the identifier, or another site has the binding. | Choose another value; see `iis.list`. |
| `E_NOT_FOUND` | The site, the pool or the file does not exist. | Check with `iis.list`. |
| `E_INVALID_VALUE` | A name, a port or an address is not valid, or the file is not well-formed. | Read the message. |
| `E_PERMISSION` | The user may not write the file. | Run with `privilege: elevated`. |

## Related

`iis.list` shows the result, `iis.binding` adds bindings, `iis.app` adds applications, `iis.pool` creates pools, `iis.state` starts and stops.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
