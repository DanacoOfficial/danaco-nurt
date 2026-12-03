---
command: directory.password
group: directory
summary: Reset the password of a user or computer account.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/directory.password.md -->
<!-- Responsibility:   Documents directory.password. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.password

## Synopsis

```text
directory.password <name> <value> [name: value]...
```

## Description

`directory.password` sets a new password for an account of an LDAP directory, as `Set-ADAccountPassword -Reset` does. The password is written to the attribute `unicodePwd`, which a directory server accepts only over an encrypted connection, so the command refuses `tls: none` before it connects.

The reset is irreversible and the preview says so: the previous password is not stored in the directory and cannot be restored. The new password is the secret `value`: it is masked in the journal and in the report, it is not part of the debug output of the plan and it is not kept for `undo`. A password that the policy of the domain refuses (length, complexity, history, minimum age) is refused by the server and the message of the server is returned.

`must_change: true` makes the user change the password at the next sign-in (`pwdLastSet` is set to zero in the same operation). `unlock: true` lifts a lockout at the same time. The account is named by `name`: a name, a distinguished name, a GUID or a SID; it must be a user or a computer.

The connection is described by `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` and `context`, as for `directory.find`. `bind_password` is the password of the account that signs in and is a different secret from `value`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name, distinguished name, GUID or SID of the account. |
| `value` | `text` | required | New password; masked in the journal and the report. |
| `kind` | `enum(user\|computer\|any)` | `user` | Kind of the account. |
| `must_change` | `bool` | `false` | The user must change the password at the next sign-in. |
| `unlock` | `bool` | `false` | Lift a lockout of the account at the same time. |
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
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | Irreversible: the previous password is not stored in the directory. The password is sent only over TLS and is masked in the journal and the report. |

## Examples

Reset the password of a user.

```nurt example
directory.password "alice" "Correct-Horse-9"
```

Reset it and require a change at the next sign-in, lifting a lockout.

```nurt example
directory.password "alice" "Temp-Passw0rd-1" must_change: true unlock: true
```

Reset the password of the account of a computer.

```nurt example
directory.password "SRV01" "Machine-Secret-7" kind: computer
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `name` or `value` is missing, or no server is named. | Give the parameter. |
| `E_INVALID_VALUE` | The connection is not encrypted, the password is empty, too long or has a NUL character, `name` matches more than one object, or the object is not an account. | Use `tls: ldaps` or `tls: starttls`; use the distinguished name. |
| `E_NOT_FOUND` | The account does not exist. | Check the name with `directory.find`. |
| `E_PERMISSION` | The account that binds may not reset the password. | Bind with an account that has the right. |
| `E_STAGE_FAILED` | The server is unwilling to perform the operation, usually because the password does not satisfy the policy of the domain; the message holds its result. | Choose a password that satisfies the policy. |
| `E_NETWORK` | The server cannot be reached or the TLS handshake failed. | Check `server`, the port and the certificate. |

## Related

`directory.create` creates an account, `directory.account` enables, disables and unlocks it, `accounts.password` sets the password of a local account.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
