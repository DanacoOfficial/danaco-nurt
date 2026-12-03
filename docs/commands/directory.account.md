---
command: directory.account
group: directory
summary: Enable, disable or unlock a user or computer account.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/directory.account.md -->
<!-- Responsibility:   Documents directory.account. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.account

## Synopsis

```text
directory.account <name> <action> [name: value]...
```

## Description

`directory.account` switches an account of an LDAP directory on or off or lifts its lockout. It replaces `Enable-ADAccount`, `Disable-ADAccount` and `Unlock-ADAccount`.

`enable` and `disable` change the bit 2 of `userAccountControl` and leave every other flag as it is. An account that already has the requested state is left alone: the report states `unchanged` and nothing is written. The change is a change of the target `directory:<distinguished name>/account` from `enabled` to `disabled` or back, and `undo` applies the opposite action.

`unlock` sets `lockoutTime` to zero. An account that is not locked is left alone. The lifting of a lockout is irreversible, because a lockout is set by the directory after failed sign-ins and cannot be restored; the catalog marks the action `unlock` accordingly.

The account is named by `name`: a name, a distinguished name, a GUID or a SID; it must have the attribute `userAccountControl`, as users and computers have. The connection is described by `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` and `context`, as for `directory.find`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name, distinguished name, GUID or SID of the account. |
| `action` | `enum(enable\|disable\|unlock)` | required | Allow the account to sign in, forbid it, or lift its lockout. |
| `kind` | `enum(user\|computer\|any)` | `user` | Kind of the account. |
| `server` | `text` | none | Directory server as a host name, host:port or an LDAP URL; NURT_DIRECTORY_SERVER or, on Windows, the domain of the user when omitted. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Transport security: TLS from the first byte, an upgrade with StartTLS, or none; a password is sent only over TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Authentication; auto uses Kerberos without a password and a simple bind with one. |
| `bind_user` | `text` | none | Name that binds for simple and NTLM authentication, a distinguished name or user@domain; NURT_DIRECTORY_USER when omitted. |
| `bind_password` | `text` | none | Password of the bind; masked in the journal and the report; NURT_DIRECTORY_PASSWORD when omitted. |
| `verify_tls` | `bool` | `true` | Verify the TLS certificate of the server. |
| `context` | `text` | none | Naming context (base name of the domain) where the account is looked up; the default naming context of the server when omitted. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | `undo` applies the opposite of enable and disable; the lifting of a lockout cannot be undone. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `unlock` | `external` | `irreversible` | Applies when action is unlock. |

## Examples

Disable the account of a user who left.

```nurt example
directory.account "alice" action: disable
```

Enable it again.

```nurt example
directory.account "alice" action: enable
```

Lift the lockout of a user.

```nurt example
directory.account "bob" action: unlock
```

Disable the account of a computer.

```nurt example
directory.account "SRV01" action: disable kind: computer
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `name` or `action` is missing, or no server is named. | Give the parameter. |
| `E_INVALID_VALUE` | `name` matches more than one object, or the object has no `userAccountControl`. | Use the distinguished name; name an account. |
| `E_NOT_FOUND` | The account does not exist. | Check the name with `directory.find`. |
| `E_PERMISSION` | The account that binds may not change the account. | Bind with an account that has the right. |
| `E_NETWORK` | The server cannot be reached or the TLS handshake failed. | Check `server`, the port and the certificate. |

## Related

`directory.find` with `state` lists disabled, locked and inactive accounts, `directory.password` resets a password, `directory.modify` changes other attributes of an account.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
