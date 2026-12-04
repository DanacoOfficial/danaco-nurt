---
command: directory.find
group: directory
summary: Find users, groups, computers and organizational units in Active Directory or another LDAP directory.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/directory.find.md -->
<!-- Responsibility:   Documents directory.find. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.find

## Synopsis

```text
directory.find [<name>] [name: value]...
```

## Description

`directory.find` reads objects from an LDAP directory and returns one `cim_object` record for each: the field `class` is the most specific object class (`user`, `group`, `computer`, `organizationalUnit`), `path` is the distinguished name and `properties` holds the attributes. It replaces `Get-ADUser`, `Get-ADGroup`, `Get-ADComputer`, `Get-ADOrganizationalUnit`, `Get-ADObject`, `Get-ADGroupMember` and `Search-ADAccount`, and works on Linux, macOS and Windows alike.

`name` selects objects. A plain name matches `sAMAccountName`, `userPrincipalName` and `cn` (for computers also the DNS host name and the account name with a trailing `$`); `*` is a wildcard. A distinguished name reads that one object, a GUID (`{...}` or without braces) and a SID (`S-1-5-...`) select by identifier. `kind` limits the result to one kind of object. `filter` adds a condition in the LDAP filter syntax of RFC 4515; a malformed filter is rejected before the command connects, and the values that the command builds from `name` are escaped, so a name cannot change the filter.

`members_of` selects the members of a group, given by name, distinguished name, GUID or SID; with `recursive: true` the members of nested groups are included. `state` selects accounts: `disabled`, `locked`, `password_expired`, `expired` and `inactive` (no sign-in for `inactive_days`, 90 by default). `search_scope` limits the part of the tree below the context that is searched.

`properties` names the attributes to return. When it is omitted, a set suited to the kind is returned; `["*"]` returns every attribute that the account may read. The values are converted to values of the language:

| Attribute | Value |
|---|---|
| `pwdLastSet`, `lastLogon`, `lastLogonTimestamp`, `accountExpires`, `lockoutTime`, `badPasswordTime` | `instant` in UTC; the property is left out when the directory holds zero or the maximum, which mean never |
| `whenCreated`, `whenChanged` | `instant` in UTC |
| `userAccountControl`, `groupType`, `primaryGroupID`, `badPwdCount`, `logonCount` and other counters and flags | `int` |
| `objectGUID`, `objectSid` | `text` in the usual written form |
| other binary attributes | `bytes` |
| `member`, `memberOf`, `objectClass` and attributes with several values | `list` |
| `TRUE`, `FALSE` | `bool` |

For an account with `userAccountControl` the record also has the property `enabled`. The search is paged, so a result larger than the limit of the server arrives complete; the rest of the pipeline may limit the number of records, for example with `first`, and the search then stops after that number.

The connection is described by `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` and `context`; the same parameters belong to every command of the group. A parameter that the call leaves out comes from the environment: `NURT_DIRECTORY_SERVER` (on Windows the domain of the user, `USERDNSDOMAIN`, when it is not set), `NURT_DIRECTORY_USER` and `NURT_DIRECTORY_PASSWORD`. The default transport is LDAPS with a verified certificate. With `auth: auto` the command signs in with Kerberos when the call has no password (Windows, and builds with the feature `gssapi`) and with a simple bind over TLS otherwise; `auth: ntlm` needs a build with the feature `ntlm`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | none | Name, wildcard pattern, distinguished name, GUID or SID of the objects; all objects of the kind when omitted. |
| `kind` | `enum(any\|user\|group\|computer\|unit)` | `any` | Kind of the objects. |
| `filter` | `text` | none | Further condition as an LDAP filter in the form of RFC 4515, such as (mail=*@corp.example). |
| `state` | `enum(disabled\|locked\|password_expired\|expired\|inactive)` | none | Only accounts in this state: disabled, locked out, with an expired password, expired, or without a sign-in for inactive_days. |
| `inactive_days` | `int` | `90` | Days without a sign-in after which an account is inactive. |
| `search_scope` | `enum(subtree\|onelevel\|base)` | `subtree` | Part of the tree below the context that is searched. |
| `properties` | `list<text>` | none | Attributes to return; a set suited to the kind when omitted, all attributes for ["*"]. |
| `members_of` | `text` | none | Only members of this group, given by name, distinguished name, GUID or SID. |
| `recursive` | `bool` | `false` | With members_of, include the members of nested groups. |
| `server` | `text` | none | Directory server as a host name, host:port or an LDAP URL; NURT_DIRECTORY_SERVER or, on Windows, the domain of the user when omitted. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Transport security: TLS from the first byte, an upgrade with StartTLS, or none; a password is sent only over TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Authentication; auto uses Kerberos without a password and a simple bind with one. |
| `bind_user` | `text` | none | Name that binds for simple and NTLM authentication, a distinguished name or user@domain; NURT_DIRECTORY_USER when omitted. |
| `bind_password` | `text` | none | Password of the bind; masked in the journal and the report; NURT_DIRECTORY_PASSWORD when omitted. |
| `verify_tls` | `bool` | `true` | Verify the TLS certificate of the server. |
| `context` | `text` | none | Naming context (base name of the domain) where the search starts; the default naming context of the server when omitted. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `cim_object` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Find a user by account name.

```nurt example
directory.find "alice" kind: user
```

List the users whose names start with `al`, with chosen attributes.

```nurt example
directory.find "al*" kind: user properties: ["sAMAccountName", "mail", "title"]
```

List the disabled accounts of an organizational unit.

```nurt example
directory.find kind: user state: disabled context: "OU=Staff,DC=corp,DC=example"
```

Count the members of a group, nested groups included.

```nurt example
directory.find members_of: "ops" recursive: true |> count
```

Find the users that have not signed in for 180 days.

```nurt example
directory.find kind: user state: inactive inactive_days: 180 |> first 20
```

Read with a filter, over an explicit server and a simple bind.

```nurt example
directory.find kind: computer filter: "(operatingSystem=Windows Server*)" server: "dc1.corp.example" auth: simple bind_user: "svc-read@corp.example"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | No server is named by `server` or the environment, or the authentication needs `bind_user` and `bind_password`. | Give `server` or set NURT_DIRECTORY_SERVER; give the credentials. |
| `E_INVALID_VALUE` | `filter` is not a valid LDAP filter, `state` does not apply to the kind, a name is not valid, or a simple bind was asked without TLS. | Correct the filter; use `tls: ldaps` or `tls: starttls`. |
| `E_UNSUPPORTED` | The program was built without Kerberos or NTLM. | Use `auth: simple` over TLS, or a build with the feature `gssapi` or `ntlm`. |
| `E_NOT_FOUND` | The context, the group of `members_of` or the base does not exist. | Check the names. |
| `E_PERMISSION` | The server rejected the credentials or the account may not read the objects. | Check `bind_user` and `bind_password`. |
| `E_NETWORK` | The server cannot be reached or the TLS handshake failed. | Check `server`, the port and the certificate; `verify_tls: false` is for tests only. |
| `E_LIMIT` | The search returns more objects than a stage may hold. | Narrow it with `filter`, `context` or `name`. |

## Related

`directory.create`, `directory.modify`, `directory.remove`, `directory.member`, `directory.password`, `directory.account`, `accounts`, `windows.cim`.

## Notes

`directory.find` serves Active Directory first: the filters of the kinds use `objectCategory`, and `state` uses `userAccountControl`, `lockoutTime`, `pwdLastSet`, `accountExpires` and `lastLogonTimestamp`. On another LDAP server the commands work with the attributes that the server has; `filter` and `properties` reach any of them. `lastLogonTimestamp` is replicated with a delay of up to fourteen days, so `inactive` is a coarse measure.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
