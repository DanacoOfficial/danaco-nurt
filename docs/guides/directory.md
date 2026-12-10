---
name: directory
description: Administering Active Directory and other LDAP directories without PowerShell: users, groups, computers, memberships and accounts.
commands: [directory.find, directory.create, directory.modify, directory.remove, directory.member, directory.password, directory.account]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/directory.md -->
<!-- Responsibility:   Guide: administering Active Directory and other LDAP directories without PowerShell: users, groups, computers, memberships and accounts. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory

## Boundaries

The commands of the group `directory` talk to a directory server over LDAP: Active Directory of a Windows domain, Samba AD or another LDAP server. They run on Linux, macOS and Windows; nothing of the Active Directory module of PowerShell is needed, and the computer does not have to be a member of the domain when it can reach a domain controller. The objects that they return are `cim_object` records: `class` is the object class, `path` the distinguished name and `properties` the attributes.

## Connecting

Every command takes the same parameters. `server` is a host name, `host:port` or an LDAP URL; when it is omitted the command reads `NURT_DIRECTORY_SERVER`, and on Windows the DNS name of the domain of the signed-in user (`USERDNSDOMAIN`), which resolves to a domain controller. The transport is LDAPS with a verified certificate (`tls: ldaps`); `tls: starttls` upgrades a plain connection and `tls: none` sends everything in clear text, so it is refused for every operation that sends a password.

| `auth` | Meaning | Needs |
|---|---|---|
| `auto` | Kerberos when the call has no password, a simple bind with `bind_user` and `bind_password` otherwise | Kerberos: Windows, or a build with the feature `gssapi` |
| `simple` | A bind with a distinguished name or `user@domain` and a password | TLS |
| `kerberos` | The ticket of the signed-in user (SSPI on Windows, GSSAPI elsewhere) | Windows, or a build with the feature `gssapi` |
| `ntlm` | NTLM with a name and a password | Not built into this release; the call fails with `E_UNSUPPORTED` |

The name and the password can be given once for a session in the environment: `NURT_DIRECTORY_USER` and `NURT_DIRECTORY_PASSWORD`. A password that a call carries is masked in the log and the report, and the trash never keeps it. An `undo` reaches the same server with the same mode of authentication and reads the credentials from the environment again.

## From PowerShell to Nurt

| PowerShell | Nurt |
|---|---|
| `Get-ADUser -Identity alice` | `directory.find "alice" kind: user` |
| `Get-ADUser -Filter 'Name -like "al*"' -Properties mail` | `directory.find "al*" kind: user properties: ["mail"]` |
| `Get-ADUser -LDAPFilter '(mail=*)'` | `directory.find kind: user filter: "(mail=*)"` |
| `Get-ADGroup -Identity ops` | `directory.find "ops" kind: group` |
| `Get-ADGroupMember -Identity ops -Recursive` | `directory.find members_of: "ops" recursive: true` |
| `Get-ADComputer -Identity SRV01` | `directory.find "SRV01" kind: computer` |
| `Get-ADOrganizationalUnit -Filter *` | `directory.find kind: unit` |
| `Get-ADObject -SearchBase "OU=Staff,DC=corp,DC=example" -SearchScope OneLevel` | `directory.find context: "OU=Staff,DC=corp,DC=example" search_scope: onelevel` |
| `Search-ADAccount -AccountDisabled` | `directory.find kind: user state: disabled` |
| `Search-ADAccount -LockedOut` | `directory.find kind: user state: locked` |
| `Search-ADAccount -PasswordExpired` | `directory.find kind: user state: password_expired` |
| `Search-ADAccount -AccountExpired` | `directory.find kind: user state: expired` |
| `Search-ADAccount -AccountInactive -TimeSpan 90.00:00:00` | `directory.find kind: user state: inactive inactive_days: 90` |

## Creating, changing and removing objects

| PowerShell | Nurt |
|---|---|
| `New-ADUser -Name alice -AccountPassword $pw -Enabled $true` | `directory.create kind: user name: "alice" password: "..."` |
| `New-ADGroup -Name ops -GroupScope Global -GroupCategory Security` | `directory.create kind: group name: "ops" group_scope: global` |
| `New-ADComputer -Name SRV01` | `directory.create kind: computer name: "SRV01"` |
| `New-ADOrganizationalUnit -Name Sales -Path "OU=Staff,DC=corp,DC=example"` | `directory.create kind: unit name: "Sales" container: "OU=Staff,DC=corp,DC=example"` |
| `Set-ADUser alice -Title "Lead" -Replace @{mail="a@b"}` | `directory.modify "alice" kind: user set: {"title": "Lead", "mail": "a@b"}` |
| `Set-ADUser alice -Add @{otherTelephone="1"}` | `directory.modify "alice" kind: user add: {"otherTelephone": ["1"]}` |
| `Set-ADUser alice -Clear manager` | `directory.modify "alice" kind: user set: {"manager": null}` |
| `Rename-ADObject -Identity $dn -NewName "x"` | `directory.modify $dn rename: "x"` |
| `Move-ADObject -Identity $dn -TargetPath $ou` | `directory.modify $dn move: $ou` |
| `Remove-ADUser alice` | `directory.remove "alice" kind: user` |
| `Remove-ADOrganizationalUnit $ou -Recursive` | `directory.remove $ou recursive: true` |

## Members, passwords and accounts

| PowerShell | Nurt |
|---|---|
| `Add-ADGroupMember -Identity ops -Members alice,bob` | `directory.member "ops" members: ["alice", "bob"]` |
| `Remove-ADGroupMember -Identity ops -Members alice` | `directory.member "ops" members: ["alice"] action: remove` |
| `Set-ADAccountPassword alice -Reset -NewPassword $pw` | `directory.password "alice" "..."` |
| `Set-ADUser alice -ChangePasswordAtLogon $true` | `directory.password "alice" "..." must_change: true` |
| `Enable-ADAccount alice` | `directory.account "alice" action: enable` |
| `Disable-ADAccount alice` | `directory.account "alice" action: disable` |
| `Unlock-ADAccount alice` | `directory.account "alice" action: unlock` |

Where a cmdlet has no row, `directory.find` with `filter` and `properties` and `directory.modify` with `set` reach every attribute of the directory.

## Safety

Every change reads the directory first and checks what can be checked: the container exists, the name is free, the object is not a critical system object, a group member is a user, group or computer. A call that would change nothing is reported as `unchanged`. The preview (`preview`) shows the operations and the states before and after without writing anything.

| Command | Undo |
|---|---|
| `directory.create` | removes the object that was created |
| `directory.modify` | sets the recorded values, the name and the container again |
| `directory.member` | applies the opposite action to the members that changed |
| `directory.account` | enable and disable are opposite; the lifting of a lockout is irreversible |
| `directory.remove` | irreversible: the object returns with a new SID and GUID |
| `directory.password` | irreversible: the previous password is not stored |

## Limits

The commands manage objects of the directory. Exchange, Azure Active Directory and Microsoft Graph are not part of Nurt. Group Policy, replication and the schema have no command; the attributes that they use can be read with `directory.find properties: ["*"]`. A search of the global catalog uses `server: "ldaps://dc1.corp.example:3269"`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
