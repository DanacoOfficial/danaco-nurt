---
command: directory.member
group: directory
summary: Add members to a group or remove them.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/directory.member.md -->
<!-- Responsibility:   Documents directory.member. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.member

## Synopsis

```text
directory.member <group> <members> [name: value]...
```

## Description

`directory.member` adds users, groups or computers to a group of an LDAP directory, or removes them. It replaces `Add-ADGroupMember` and `Remove-ADGroupMember`; the members of a group are listed with `directory.find members_of:`, which replaces `Get-ADGroupMember`.

The group and every member are named by a name, a distinguished name, a GUID or a SID. A name that matches no object or more than one object ends the command before anything is changed, and so does an object that cannot be a member (the member must be a user, a group, a computer, a contact or a foreign security principal). The current members are read in the ranges in which Active Directory returns them, so a group of any size is compared completely; a server with another schema, such as OpenLDAP, returns them at once, and the empty first member of a `groupOfNames` is not counted. A member that already is in the group (or already is not, for `action: remove`) is left out; when none is left the report states `unchanged`, so the same call can run twice.

Every member that changes is a change of the target `directory:<group>/member:<member>` from `absent` to `present` or the other way. `undo` applies the opposite action to the members that changed and to no others. The primary group of an account (usually Domain Users) is not stored in the attribute `member`, so it cannot be changed with this command.

The connection is described by `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` and `context`, as for `directory.find`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `group` | `text` | required | Name, distinguished name, GUID or SID of the group. |
| `members` | `list<text>` | required | Users, groups or computers by name, distinguished name, GUID or SID. |
| `action` | `enum(add\|remove)` | `add` | Add the members to the group or remove them from it. |
| `server` | `text` | none | Directory server as a host name, host:port or an LDAP URL; NURT_DIRECTORY_SERVER or, on Windows, the domain of the user when omitted. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Transport security: TLS from the first byte, an upgrade with StartTLS, or none; a password is sent only over TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Authentication; auto uses Kerberos without a password and a simple bind with one. |
| `bind_user` | `text` | none | Name that binds for simple and NTLM authentication, a distinguished name or user@domain; NURT_DIRECTORY_USER when omitted. |
| `bind_password` | `text` | none | Password of the bind; masked in the log and the report; NURT_DIRECTORY_PASSWORD when omitted. |
| `verify_tls` | `bool` | `true` | Verify the TLS certificate of the server. |
| `context` | `text` | none | Naming context (base name of the domain) where the names are looked up; the default naming context of the server when omitted. |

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
| Reversibility conditions | `undo` applies the opposite action to the members that changed; members that were already in the state requested are left alone. |

## Examples

Add two users to a group.

```nurt example
directory.member "ops" members: ["alice", "bob"]
```

Remove a user from a group.

```nurt example
directory.member "ops" members: ["alice"] action: remove
```

Add a group to another group by distinguished names.

```nurt example
directory.member "CN=all-staff,OU=Groups,DC=corp,DC=example" members: ["CN=ops,OU=Groups,DC=corp,DC=example"]
```

Preview the change of a membership.

```nurt example
directory.member "ops" members: ["carol"] preview: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `group` or `members` is missing, or no server is named. | Give the parameter. |
| `E_INVALID_VALUE` | The list of members is empty, a name matches more than one object, or an object cannot be a member. | Name at least one member; use the distinguished name. |
| `E_NOT_FOUND` | The group or a member does not exist. | Check the names with `directory.find`. |
| `E_PERMISSION` | The account that binds may not change the group. | Bind with an account that has the right. |
| `E_STAGE_FAILED` | The server refused the change; the message holds its result. | Read the text of the server. |
| `E_NETWORK` | The server cannot be reached or the TLS handshake failed. | Check `server`, the port and the certificate. |

## Related

`directory.find` with `members_of` lists the members, `directory.create` creates a group, `directory.modify` changes the other attributes of a group.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
