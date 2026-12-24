---
command: directory.create
group: directory
summary: Create a user, group, computer or organizational unit in the directory.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/directory.create.md -->
<!-- Responsibility:   Documents directory.create. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.create

## Synopsis

```text
directory.create <kind> <name> [name: value]...
```

## Description

`directory.create` adds an object to an LDAP directory. It replaces `New-ADUser`, `New-ADGroup`, `New-ADComputer` and `New-ADOrganizationalUnit`. The call is a change of the target `directory:<distinguished name>` from absent to present; `undo` removes the object again.

The distinguished name is the name of the object in the container, `CN=<name>` for users, groups and computers and `OU=<name>` for units, with every special character of the name escaped, so `Smith, John` stays one name. Without `container` a user or group goes to `CN=Users`, a computer to `CN=Computers` and a unit to the context itself. The container must exist, and neither the distinguished name nor the account name may be taken; both are checked before anything is written.

| Kind | Defaults |
|---|---|
| `user` | `sAMAccountName` is the name (at most 20 characters), `userPrincipalName` is the name and the DNS name of the domain, the account is created disabled |
| `group` | `sAMAccountName` is the name, `group_scope` and `security` give `groupType` |
| `computer` | `sAMAccountName` is the name with a trailing `$` (the name has at most 15 characters), the account is a workstation account |
| `unit` | only the object class `organizationalUnit` |

On a server with another schema than Active Directory, such as OpenLDAP, which the root entry of the server shows, the objects have the standard classes and the default container is the context itself:

| Kind | Object class and defaults |
|---|---|
| `user` | `inetOrgPerson`; `uid` and `sn` are the name unless `attributes` gives them |
| `group` | `groupOfNames` with the empty name as its first member, which the class requires; `posixGroup` when `attributes` gives `gidNumber` |
| `computer` | `device` |
| `unit` | `organizationalUnit` |

There `password` and `enabled` fail with `E_UNSUPPORTED` before anything is written, and `group_scope` and `security` have no meaning.

`attributes` sets further attributes and replaces a default of the same name, for example `sAMAccountName`, `userPrincipalName`, `description` or `mail`; the attributes `objectClass`, `objectGUID`, `objectSid`, `unicodePwd`, `userPassword`, `distinguishedName`, `memberOf` and `member` are not written this way.

A user is created disabled, because a directory server refuses an enabled account without a password. With `password` the command sets the password in a second operation over TLS and enables the account (`enabled: false` keeps it disabled); the password is sent only over an encrypted connection, is masked in the log and the report and is never kept for `undo`. Without `password` the report says that the account stays disabled and names `directory.password` and `directory.account` as the next steps.

The connection is described by `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` and `context`, as for `directory.find`; an `undo` of the change reaches the same server and uses the same credentials from the environment.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `kind` | `enum(user\|group\|computer\|unit)` | required | Kind of the new object. |
| `name` | `text` | required | Name of the new object; the account name of a user or group unless sAMAccountName is given in attributes. |
| `container` | `text` | none | Distinguished name of the container; CN=Users for users and groups, CN=Computers for computers and the context for units when omitted. |
| `attributes` | `map<any>` | none | Further attributes by name: text, int, bool or a list of them; they replace the defaults of the command. |
| `password` | `text` | none | Initial password of a user or computer; the account is then enabled. Masked in the log and the report. |
| `enabled` | `bool` | none | Whether a user account is enabled; true when a password is given, and an account without a password stays disabled. |
| `group_scope` | `enum(global\|domain_local\|universal)` | `global` | Scope of a new group. |
| `security` | `bool` | `true` | A new group is a security group; false creates a distribution group. |
| `server` | `text` | none | Directory server as a host name, host:port or an LDAP URL; NURT_DIRECTORY_SERVER or, on Windows, the domain of the user when omitted. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Transport security: TLS from the first byte, an upgrade with StartTLS, or none; a password is sent only over TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Authentication; auto uses Kerberos without a password and a simple bind with one. |
| `bind_user` | `text` | none | Name that binds for simple and NTLM authentication, a distinguished name or user@domain; NURT_DIRECTORY_USER when omitted. |
| `bind_password` | `text` | none | Password of the bind; masked in the log and the report; NURT_DIRECTORY_PASSWORD when omitted. |
| `verify_tls` | `bool` | `true` | Verify the TLS certificate of the server. |
| `context` | `text` | none | Naming context (base name of the domain) of the new object; the default naming context of the server when omitted. |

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
| Reversibility conditions | `undo` removes the object that was created. |

## Examples

Create a user with a password; the account is enabled.

```nurt example
directory.create kind: user name: "alice" password: "Correct-Horse-9" attributes: {"givenName": "Alice", "sn": "Smith", "mail": "alice@corp.example"}
```

Create a user without a password; the account stays disabled.

```nurt example
directory.create kind: user name: "bob" container: "OU=Staff,DC=corp,DC=example"
```

Create a universal distribution group.

```nurt example
directory.create kind: group name: "all-staff" group_scope: universal security: false
```

Create a computer account.

```nurt example
directory.create kind: computer name: "SRV01"
```

Create an organizational unit below another one.

```nurt example
directory.create kind: unit name: "Sales" container: "OU=Staff,DC=corp,DC=example"
```

Preview the creation: the directory is read and nothing is written.

```nurt example
directory.create kind: user name: "carol" preview: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `kind` or `name` is missing, or no server is named. | Give the parameter or set NURT_DIRECTORY_SERVER. |
| `E_INVALID_VALUE` | The name is too long or has a character that an account name cannot have, an attribute is not written by this command, a password is given for a group or a unit, a password is sent without TLS, or an account is enabled without a password. | Correct the value; use `tls: ldaps` or `tls: starttls`. |
| `E_NOT_FOUND` | The container does not exist. | Create the container first or correct `container`. |
| `E_EXISTS` | The distinguished name or the account name is taken. | Choose another name. |
| `E_PERMISSION` | The account that binds may not create objects in the container. | Bind with an account that has the right. |
| `E_STAGE_FAILED` | The server refused the operation, for example because the password does not satisfy the password policy; the message holds the result of the server. | Read the text of the server and choose a password that satisfies the policy. |
| `E_NETWORK` | The server cannot be reached or the TLS handshake failed. | Check `server`, the port and the certificate. |

## Related

`directory.find` reads objects, `directory.modify` changes them, `directory.remove` deletes them, `directory.password` and `directory.account` finish a user that was created without a password.

## Notes

When the password operation of a new user fails after the object was created, the command ends with the error of the server and states that part of the change is applied; the account exists, disabled, and `directory.password` repeats the second step.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
