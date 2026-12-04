---
command: iis.binding
group: iis
summary: Add or remove a binding of an IIS site.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/iis.binding.md -->
<!-- Responsibility:   Documents iis.binding. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.binding

## Synopsis

```text
iis.binding <action> <site> [name: value]...
```

## Description

`iis.binding` adds a binding to a site of Internet Information Services or removes one, by editing `applicationHost.config`. It replaces `New-WebBinding`, `New-IISSiteBinding`, `Remove-WebBinding` and `Remove-IISSiteBinding`.

A binding is the triple `address:port:host` of a protocol, as IIS writes it: `*:80:` is every address on port 80 for every host name. `protocol`, `address`, `port` and `host` build it; the port is 80 for `http` and 443 for `https` when it is omitted. `add` ends with `E_EXISTS` when any site has the same binding, because IIS cannot tell the two apart, and the message names the site. `remove` ends with `E_NOT_FOUND` when the site has no such binding.

The binding of `https` names the certificate in the store of the host; this command does not bind a certificate.

The change is a change of the target `iis:binding:<site>/<protocol>/<address:port:host>`. The file goes through the journal and `undo` restores it. Without `config` the command needs Windows.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `action` | `enum(add\|remove)` | required | Add the binding or remove it. |
| `site` | `text` | required | Name of the site. |
| `protocol` | `enum(http\|https)` | `http` | Protocol of the binding. |
| `address` | `text` | `"*"` | IP address of the binding; `*` is every address. |
| `port` | `int` | none | Port of the binding; 80 for http and 443 for https when omitted. |
| `host` | `text` | `""` | Host name of the binding; every name when empty. |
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
| Reversibility conditions | `undo` restores the configuration file from the journal. |

## Examples

Add a binding for a host name.

```nurt example
iis.binding add "shop" port: 80 host: "www.shop.example.com"
```

Add a binding on port 443.

```nurt example
iis.binding add "shop" protocol: https host: "www.shop.example.com"
```

Remove a binding.

```nurt example
iis.binding remove "shop" port: 80 host: "www.shop.example.com"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | No `config` is given and the system is not Windows. | Name the file with `config` or run the command on the host. |
| `E_EXISTS` | A site has the binding. | Choose another port or host; see `iis.list kind: binding`. |
| `E_NOT_FOUND` | The site, the binding or the file does not exist. | Check with `iis.list`. |
| `E_INVALID_VALUE` | The protocol, the address, the port or the host is not valid. | Read the message. |
| `E_PERMISSION` | The user may not write the file. | Run with `privilege: elevated`. |

## Related

`iis.site` creates a site with its first binding, `iis.list kind: binding` lists bindings.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
