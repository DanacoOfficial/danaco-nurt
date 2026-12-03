---
command: directory.modify
group: directory
summary: Change attributes, the name or the container of a directory object.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/directory.modify.md -->
<!-- Responsibility:   Documents directory.modify. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.modify

## Synopsis

```text
directory.modify <name> [name: value]...
```

## Description

`directory.modify` changes an object of an LDAP directory. It replaces `Set-ADUser`, `Set-ADGroup`, `Set-ADComputer`, `Set-ADObject`, `Rename-ADObject` and `Move-ADObject`. The object is named by `name`: a name, a distinguished name, a GUID or a SID; a name that matches more than one object ends the command with the list of their distinguished names.

`set` replaces the values of attributes, `add` adds values that are not there and `remove` removes values; a value is text, an integer, a boolean or a list of them, and `null` in `set` removes the attribute. Integers and booleans are written the way the directory writes them (`TRUE` and `FALSE`). `rename` gives the object a new relative name and `move` moves it to another container; both go after the attribute changes. The attributes `objectClass`, `objectGUID`, `objectSid`, `unicodePwd`, `userPassword`, `distinguishedName`, `memberOf` and `member` are not written here: use `directory.password` for passwords and `directory.member` for the membership of groups.

The command reads the values of every attribute that it changes. When the object already has the requested values the report states `unchanged` and nothing is written. Otherwise the plan records the values before and after for every attribute and the old and the new distinguished name as the state of the target `directory:<distinguished name>`; `undo` sets the recorded values again, removes an attribute that did not exist and gives the object its old name and container.

The connection is described by `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` and `context`, as for `directory.find`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name, distinguished name, GUID or SID of the object. |
| `kind` | `enum(any\|user\|group\|computer\|unit)` | `any` | Kind of the object. |
| `set` | `map<any>` | none | Attributes whose values are replaced: text, int, bool or a list of them; null removes the attribute. |
| `add` | `map<any>` | none | Values that are added to attributes, unless they are there. |
| `remove` | `map<any>` | none | Values that are removed from attributes. |
| `rename` | `text` | none | New name of the object (its relative distinguished name). |
| `move` | `text` | none | Distinguished name of the container that the object moves to. |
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
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | `undo` restores the recorded values of the attributes and the previous name and container. |

## Examples

Change the title and the telephone numbers of a user.

```nurt example
directory.modify "alice" kind: user set: {"title": "Lead Engineer", "telephoneNumber": "+48 22 555 0100"}
```

Remove the manager of a user.

```nurt example
directory.modify "alice" kind: user set: {"manager": null}
```

Add and remove values of a multi-valued attribute.

```nurt example
directory.modify "alice" kind: user add: {"otherTelephone": ["+48 22 555 0101"]} remove: {"otherTelephone": ["+48 22 555 0199"]}
```

Rename a group and move it to another container.

```nurt example
directory.modify "CN=ops,CN=Users,DC=corp,DC=example" rename: "operations" move: "OU=Groups,DC=corp,DC=example"
```

Set the expiry of the password to never.

```nurt example
directory.modify "svc-backup" kind: user set: {"userAccountControl": 66048}
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | None of `set`, `add`, `remove`, `rename` and `move` is given, or no server is named. | Name what to change. |
| `E_INVALID_VALUE` | An attribute name is not valid or is not written by this command, a value has a control character, `name` matches more than one object, or the new container is not a distinguished name. | Correct the name; use the distinguished name of the object. |
| `E_TYPE` | A value of `set`, `add` or `remove` is not text, int, bool or a list of them. | Write the value as text. |
| `E_NOT_FOUND` | The object or the new container does not exist. | Check the names with `directory.find`. |
| `E_EXISTS` | The new name is taken in the container, or the attribute already has the value. | Choose another name. |
| `E_PERMISSION` | The account that binds may not change the attribute. | Bind with an account that has the right. |
| `E_STAGE_FAILED` | The server refused the operation; the message holds its result. | Read the text of the server. |

## Related

`directory.find` reads the attributes, `directory.member` changes the members of a group, `directory.password` resets a password and `directory.account` enables or disables an account.

## Notes

Changes of several attributes of one object are one operation of the server, applied all or none. A change of the name or the container is a second operation after it; when it fails the attribute changes stay applied and the error says so.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
