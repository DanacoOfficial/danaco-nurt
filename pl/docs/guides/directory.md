---
name: directory
description: Administrowanie Active Directory i innymi katalogami LDAP bez PowerShell: użytkownicy, grupy, komputery, członkostwa i konta.
commands: [directory.find, directory.create, directory.modify, directory.remove, directory.member, directory.password, directory.account]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/directory.md -->
<!-- Responsibility:   Documents directory.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory

<a id="boundaries"></a>

## Zakres

Polecenia grupy `directory` rozmawiają z serwerem katalogu przez LDAP: z Active Directory domeny Windows, z Samba AD lub z innym serwerem LDAP. Działają w systemach Linux, macOS i Windows; nie jest potrzebny żaden element modułu Active Directory dla PowerShell, a komputer nie musi należeć do domeny, jeśli sięga do kontrolera domeny. Zwracane obiekty są rekordami `cim_object`: `class` jest klasą obiektu, `path` nazwą wyróżnioną, a `properties` atrybutami.

<a id="connecting"></a>

## Połączenie

Każde polecenie przyjmuje te same parametry. `server` jest nazwą hosta, `host:port` lub adresem URL LDAP; gdy go pominięto, polecenie odczytuje `NURT_DIRECTORY_SERVER`, a w systemie Windows nazwę DNS domeny zalogowanego użytkownika (`USERDNSDOMAIN`), która wskazuje kontroler domeny. Transportem jest LDAPS ze zweryfikowanym certyfikatem (`tls: ldaps`); `tls: starttls` podnosi połączenie jawne, a `tls: none` wysyła wszystko jawnym tekstem, więc jest odrzucane w każdej operacji wysyłającej hasło.

| `auth` | Znaczenie | Wymaga |
|---|---|---|
| `auto` | Kerberos, gdy wywołanie nie ma hasła, w przeciwnym razie proste wiązanie z `bind_user` i `bind_password` | Kerberos: Windows albo kompilacja z funkcją `gssapi` |
| `simple` | Wiązanie nazwą wyróżnioną lub `user@domain` i hasłem | TLS |
| `kerberos` | Bilet zalogowanego użytkownika (SSPI w systemie Windows, GSSAPI gdzie indziej) | Windows albo kompilacja z funkcją `gssapi` |
| `ntlm` | NTLM z nazwą i hasłem | Niewbudowane w to wydanie; wywołanie kończy się błędem `E_UNSUPPORTED` |

Nazwę i hasło można podać raz dla sesji w środowisku: `NURT_DIRECTORY_USER` i `NURT_DIRECTORY_PASSWORD`. Hasło przekazane w wywołaniu jest maskowane w koszu i raporcie, a kosz nigdy go nie zachowuje. `undo` sięga do tego samego serwera tym samym trybem uwierzytelnienia i ponownie odczytuje dane logowania ze środowiska.

<a id="from-powershell-to-nurt"></a>

## Z PowerShell do Nurt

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

<a id="creating-changing-and-removing-objects"></a>

## Tworzenie, zmiana i usuwanie obiektów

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

<a id="members-passwords-and-accounts"></a>

## Członkowie, hasła i konta

| PowerShell | Nurt |
|---|---|
| `Add-ADGroupMember -Identity ops -Members alice,bob` | `directory.member "ops" members: ["alice", "bob"]` |
| `Remove-ADGroupMember -Identity ops -Members alice` | `directory.member "ops" members: ["alice"] action: remove` |
| `Set-ADAccountPassword alice -Reset -NewPassword $pw` | `directory.password "alice" "..."` |
| `Set-ADUser alice -ChangePasswordAtLogon $true` | `directory.password "alice" "..." must_change: true` |
| `Enable-ADAccount alice` | `directory.account "alice" action: enable` |
| `Disable-ADAccount alice` | `directory.account "alice" action: disable` |
| `Unlock-ADAccount alice` | `directory.account "alice" action: unlock` |

Tam, gdzie cmdlet nie ma wiersza, `directory.find` z `filter` i `properties` oraz `directory.modify` z `set` sięgają do każdego atrybutu katalogu.

<a id="safety"></a>

## Bezpieczeństwo

Każda zmiana najpierw odczytuje katalog i sprawdza to, co można sprawdzić: kontener istnieje, nazwa jest wolna, obiekt nie jest krytycznym obiektem systemowym, członek grupy jest użytkownikiem, grupą lub komputerem. Wywołanie, które nic by nie zmieniło, jest zgłaszane jako `unchanged`. Podgląd (`preview`) pokazuje operacje oraz stany przed i po bez zapisywania czegokolwiek.

| Polecenie | Cofnięcie |
|---|---|
| `directory.create` | usuwa utworzony obiekt |
| `directory.modify` | ponownie ustawia zapisane wartości, nazwę i kontener |
| `directory.member` | stosuje akcję przeciwną do członków, którzy się zmienili |
| `directory.account` | enable i disable są przeciwne; zdjęcie blokady jest nieodwracalne |
| `directory.remove` | nieodwracalne: obiekt wraca z nowym SID i GUID |
| `directory.password` | nieodwracalne: poprzednie hasło nie jest przechowywane |

<a id="limits"></a>

## Granice

Polecenia zarządzają obiektami katalogu. Atrybuty zasad grup, replikacji i schematu można odczytać za pomocą `directory.find properties: ["*"]`. Wyszukiwanie w katalogu globalnym używa `server: "ldaps://dc1.corp.example:3269"`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
