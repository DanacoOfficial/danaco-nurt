---
command: directory.remove
group: directory
summary: Delete a directory object, with the objects below it when recursive is set.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/directory.remove.md -->
<!-- Responsibility:   Documents directory.remove. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.remove

## Synopsis

```text
directory.remove <name> [name: value]...
```

## Description

`directory.remove` deletes an object of an LDAP directory. It replaces `Remove-ADUser`, `Remove-ADGroup`, `Remove-ADComputer`, `Remove-ADOrganizationalUnit` and `Remove-ADObject`.

The deletion is irreversible and the preview says so before anything is deleted: a deleted object comes back, if it comes back at all, with a new identifier (SID and GUID), without its password and without its memberships; only the Recycle Bin of the domain can restore the original. The preview names the object and the number of objects below it.

An object that has others below it is not deleted unless `recursive: true` is given; the command then deletes the object and everything below it in one operation of the server (the tree-delete control of Active Directory). The root of the context and an object that the directory marks as critical (`isCriticalSystemObject`) are never deleted.

The object is named by `name`: a name, a distinguished name, a GUID or a SID; a name that matches more than one object ends the command with the list of their distinguished names. The connection is described by `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` and `context`, as for `directory.find`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name, distinguished name, GUID or SID of the object. |
| `kind` | `enum(any\|user\|group\|computer\|unit)` | `any` | Kind of the object. |
| `recursive` | `bool` | `false` | Delete the objects below the object too; without it an object that has others below it is not deleted. |
| `server` | `text` | none | Directory server as a host name, host:port or an LDAP URL; NURT_DIRECTORY_SERVER or, on Windows, the domain of the user when omitted. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Transport security: TLS from the first byte, an upgrade with StartTLS, or none; a password is sent only over TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Authentication; auto uses Kerberos without a password and a simple bind with one. |
| `bind_user` | `text` | none | Name that binds for simple and NTLM authentication, a distinguished name or user@domain; NURT_DIRECTORY_USER when omitted. |
| `bind_password` | `text` | none | Password of the bind; masked in the journal and the report; NURT_DIRECTORY_PASSWORD when omitted. |
| `verify_tls` | `bool` | `true` | Verify the TLS certificate of the server. |
| `context` | `text` | none | Naming context (base name of the domain) where the object is looked up; the default naming context of the server when omitted. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | Irreversible: a deleted object returns with a new SID and GUID, without its password and memberships. The preview names the object and the number of objects below it. |

## Examples

Delete a user.

```nurt example
directory.remove "alice" kind: user
```

Preview the deletion of an organizational unit with everything in it.

```nurt example
directory.remove "OU=Sales,OU=Staff,DC=corp,DC=example" recursive: true preview: true
```

Delete a computer account by its name.

```nurt example
directory.remove "SRV01" kind: computer
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `name` is missing, or no server is named. | Give the name. |
| `E_NOT_FOUND` | No object of the kind matches. | Check the name with `directory.find`. |
| `E_INVALID_VALUE` | `name` matches more than one object, or the object is critical or the root of the context. | Use the distinguished name; critical objects are not deleted. |
| `E_IN_USE` | The object has objects below it and `recursive` is not set. | Look at them with `directory.find`, then give `recursive: true`. |
| `E_PERMISSION` | The account that binds may not delete the object. | Bind with an account that has the right. |
| `E_NETWORK` | The server cannot be reached or the TLS handshake failed. | Check `server`, the port and the certificate. |

## Related

`directory.find` lists the objects that would be deleted, `directory.create` creates an object again, `directory.account` disables an account instead of deleting it.

## Notes

To take an account out of use without losing its identifier, disable it with `directory.account` and move it to a container for retired accounts with `directory.modify`; both changes can be undone.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
