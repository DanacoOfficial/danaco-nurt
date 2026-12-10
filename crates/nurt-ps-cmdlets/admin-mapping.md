<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           crates/nurt-ps-cmdlets/admin-mapping.md -->
<!-- Responsibility:   Mapping of the administration cmdlets to the commands of the Nurt engine. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Mapping of the administration cmdlets to Nurt commands

Every cmdlet of `crates/nurt-ps-cmdlets/src/admin` turns its parameters into a
program of the Nurt command language, runs it through the `SystemGateway` of
the session and turns the records of the result into `PSObject` values. The
state column has three values:

- `gotowe`: the command exists in release 0.1.5 (catalog and
  `docs/commands`);
- `P9`: the command exists in the work of package P9 (worktree
  `p9-windows-admin`) with the name and parameters given here;
- `czeka na polecenie`: the command does not exist yet; the cmdlet sends the
  proposed command and reports `E_NOT_IMPLEMENTED` with its name while the
  engine answers `E_UNKNOWN_COMMAND`.

A change runs after `ShouldProcess`; under `-WhatIf` the program runs with
`preview: true`. A program with several statements (one per line) is one call
of the gateway.

## ScheduledTasks (every system)

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-ScheduledTask` | `schedule.list` | gotowe | `State`: `active` is `Ready`, `paused` is `Disabled` |
| `Get-ScheduledTaskInfo` | `schedule.list` | gotowe | `LastRunTime`, `NextRunTime`, `LastTaskResult` from the record |
| `Register-ScheduledTask` | `schedule.create <label> cron: \| every: \| at: action: (run [...])` | gotowe | one action and one trigger; `New-ScheduledTask*` objects are folded into one call; settings give `overlap`, `timeout`, `on_missed`, `enabled` |
| `Unregister-ScheduledTask` | `schedule.list`, `schedule.remove <id>` | gotowe | the name of a task is the `label`; the cmdlet looks the identifier up |
| `Start-ScheduledTask` | `schedule.run <id>` | gotowe | |
| `Enable-ScheduledTask` | `schedule.resume <id>` | gotowe | |
| `Disable-ScheduledTask` | `schedule.pause <id>` | gotowe | |
| `New-ScheduledTaskAction`, `New-ScheduledTaskTrigger`, `New-ScheduledTaskPrincipal`, `New-ScheduledTaskSettingsSet` | none | gotowe | objects of the interpreter |

## NetSecurity (every system)

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-NetFirewallRule` | `firewall.rules` | gotowe | `-Enabled False` finds nothing: the commands know enabled rules only |
| `New-NetFirewallRule` | `firewall.allow` or `firewall.deny` per port and protocol | gotowe | `-LocalPort` is required; `-Protocol Any` creates TCP and UDP; the display name is not stored |
| `Remove-NetFirewallRule` | `firewall.rules`, `firewall.remove` | gotowe | |
| `Disable-NetFirewallRule` | `firewall.rules`, `firewall.remove` | gotowe | the engine has no `enable` or `disable` for rules: a disabled rule is a removed rule |
| `Enable-NetFirewallRule` | `firewall.rules`, `firewall.allow` or `firewall.deny` | gotowe | creates the rules of `-InputObject` that the firewall does not list |
| `Set-NetFirewallRule` | `firewall.rules`, then `firewall.remove` and `firewall.allow` or `firewall.deny` in one program | gotowe | removal and creation are one call of the gateway |

## Storage (Windows, Linux)

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-Disk` | `windows.cim "MSFT_Disk" namespace: "root/Microsoft/Windows/Storage"` on Windows, `disks` on Linux | gotowe | |
| `Get-Partition` | `windows.cim "MSFT_Partition" ...` on Windows, `disks` on Linux | gotowe | |
| `Get-Volume` | `disks` | gotowe | |
| `Initialize-Disk` | `disks.initialize <n> style:` | czeka na polecenie | |
| `New-Partition`, `Remove-Partition`, `Resize-Partition` | `disks.partition <device> action: create \| delete \| resize` | gotowe | |
| `Format-Volume` | `disks.format <device> fs: label:` | gotowe | `FAT32` becomes `vfat`, `ReFS` is refused by the engine |

## NetTCPIP, NetAdapter, DnsClient (every system)

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-NetAdapter` | `network.interfaces` | gotowe | |
| `Get-NetIPAddress` | `network.interfaces` | gotowe | one object per address of an interface |
| `Get-NetRoute` | `network.routes` | czeka na polecenie | |
| `New-NetRoute` | `network.route_add` | gotowe | `0.0.0.0/0` and `::/0` become `default` |
| `Remove-NetRoute` | `network.route_remove` | gotowe | |
| `Get-NetTCPConnection` | `ports state: all \| listen protocol: tcp` | gotowe | |
| `Get-NetUDPEndpoint` | `ports state: all protocol: udp` | gotowe | |
| `Get-DnsClientServerAddress` | `network.dns` | czeka na polecenie | |
| `Set-DnsClientServerAddress` | `network.dns_set` | gotowe | `-ResetServerAddresses` sends an empty list |
| `Resolve-DnsName` | `network.resolve` | gotowe | |
| `Test-Connection` | `network.ping` | gotowe | `-Quiet` returns a boolean |

## Microsoft.PowerShell.LocalAccounts (every system)

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-LocalUser`, `Get-LocalGroup`, `Get-LocalGroupMember` | `accounts kind: user \| group` | gotowe | |
| `New-LocalUser` | `accounts.create`, `accounts.password`, `accounts.modify lock: true` | gotowe | a `SecureString` is refused |
| `Set-LocalUser` | `accounts.modify`, `accounts.password` | gotowe | |
| `Remove-LocalUser` | `accounts.remove` | gotowe | |
| `Enable-LocalUser`, `Disable-LocalUser` | `accounts.modify lock: false \| true` | gotowe | |
| `New-LocalGroup`, `Remove-LocalGroup` | `groups.create`, `groups.remove` | gotowe | |
| `Add-LocalGroupMember`, `Remove-LocalGroupMember` | `groups.add_member`, `groups.remove_member` | gotowe | |
| `Rename-LocalUser`, `Rename-LocalGroup` | none | czeka na polecenie | not registered |

## Microsoft.PowerShell.Archive (every system)

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Compress-Archive` | `find <path> \|> archive.create <destination> base: <parent>` | gotowe | `-Force` removes the destination first, in the same program |
| `Compress-Archive -Update` | `archive.update` | czeka na polecenie | `E_NOT_IMPLEMENTED` |
| `Expand-Archive` | `archive.extract <path> into: <destination> on_conflict:` | gotowe | `-Force` is `overwrite`, otherwise `error` |

## CimCmdlets and Get-WmiObject (Windows)

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-CimInstance`, `Get-WmiObject` | `windows.cim <class> namespace: where: properties:` | gotowe | `-Query` of the form `SELECT … FROM … [WHERE …]` is translated; `-ComputerName` of a remote computer is `E_PSRP_UNSUPPORTED` |
| `Invoke-CimMethod` | `windows.cim <class> where: invoke: arguments:` | gotowe | |
| `Get-CimClass` | `windows.cim "meta_class"` | czeka na polecenie | `windows.cim` has to accept `meta_class` |
| `New-CimSession` | none | gotowe | a session object for the local computer |

## Events, packages, hotfixes

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-WinEvent`, `Get-EventLog` | `logs unit: source: level: since: until: limit:` | gotowe | identifiers and several levels are filtered on the records |
| `Get-Package`, `Find-Package` | `package.list`, `package.search` | gotowe | |
| `Install-Package`, `Uninstall-Package` | `package.install`, `package.remove` | gotowe | `-ProviderName` selects the `manager` when it names one |
| `Get-HotFix` | `windows.cim "Win32_QuickFixEngineering"` | gotowe | Windows only |

## ActiveDirectory (every system; LDAP client of P9)

`-Filter` is translated to an LDAP filter by `src/admin/ad_filter.rs`
(operators `-eq -ne -like -notlike -gt -ge -lt -le -and -or -not`, `-approx`,
`-recursivematch`, `-band`, `-bor`, case-sensitive forms; variables `$x` and
`$x.Prop`) and passed as `filter:`. `-LDAPFilter` is passed unchanged.
`-Server` is `server:`, `-Credential` is `bind_user:` and `bind_password:`,
`-SearchBase` is `context:`, `-SearchScope` is `search_scope:`.

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-ADUser`, `Get-ADGroup`, `Get-ADComputer`, `Get-ADOrganizationalUnit` | `directory.find kind: user \| group \| computer \| unit name: filter: properties:` | P9 | `-Properties` extends `properties:`; `*` returns every attribute |
| `Get-ADGroupMember` | `directory.find kind: any members_of: recursive:` | P9 | |
| `New-ADUser` | `directory.create kind: user name: container: attributes: password: enabled:` | P9 | |
| `Set-ADUser` | `directory.modify set: add: remove:`, `directory.account` for `-Enabled` | P9 | `-Clear` sets the attribute to `null` |
| `Remove-ADUser` | `directory.remove kind: user recursive:` | P9 | |
| `Add-ADGroupMember`, `Remove-ADGroupMember` | `directory.member group: members: action: add \| remove` | P9 | |
| `Set-ADAccountPassword` | `directory.password` | P9 | `-NewPassword` as text |
| `Unlock-ADAccount`, `Enable-ADAccount`, `Disable-ADAccount` | `directory.account action: unlock \| enable \| disable` | P9 | |
| `Search-ADAccount` | `directory.find state: disabled \| locked \| password_expired \| expired \| inactive` | P9 | one query per condition |
| `Get-ADDomain` | `directory.domain` | czeka na polecenie | |
| `Get-ADForest` | `directory.forest` | czeka na polecenie | |

## Hyper-V (Windows; `crates/nurt-sys/src/hyperv` of P9)

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-VM` | `vm.list kind: machine name:` | P9 | |
| `Start-VM`, `Stop-VM`, `Suspend-VM`, `Resume-VM` | `vm.power action: start \| stop \| pause \| resume` | P9 | `Stop-VM -TurnOff` is `force: true`, `-Save` is `action: save` |
| `Restart-VM` | `vm.power action: stop` and `action: start` in one program | P9 | |
| `New-VM` | `vm.create kind: machine name: generation: memory:` | P9 | |
| `Set-VM`, `Set-VMProcessor`, `Set-VMMemory` | `vm.modify new_name: processors: memory:` | P9 | |
| `Remove-VM` | `vm.remove` | P9 | |
| `Checkpoint-VM`, `Restore-VMCheckpoint` | `vm.checkpoint action: create \| apply checkpoint:` | P9 | |
| `Get-VMSnapshot` | `vm.list kind: checkpoint` | P9 | |
| `Get-VMSwitch` | `vm.list kind: switch` | P9 | |
| `Get-VMHardDiskDrive`, `Get-VHD` | `vm.list kind: disk name:` | P9 | for `Get-VHD` the name is the path of the disk; P9 may need a command that reads a file |
| `New-VHD` | `vm.create kind: disk path: size: dynamic:` | P9 | |
| `New-VMSwitch` | `vm.create kind: switch` | czeka na polecenie | `vm.create` has `machine` and `disk` only |
| `Add-VMNetworkAdapter` | `vm.create kind: adapter` | czeka na polecenie | |
| `Export-VM`, `Import-VM` | `vm.export`, `vm.import` | czeka na polecenie | |

`-ComputerName` of a remote computer is `E_PSRP_UNSUPPORTED`.

## IISAdministration and WebAdministration (Windows)

The commands are those of the branch `feat/iis-config` of P9
(`catalog/iis.toml`), not yet merged into `feat/windows-admin-native`.

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Get-IISSite`, `Get-Website` | `iis.list kind: site` | P9 | |
| `Get-IISAppPool`, `Get-WebAppPool` | `iis.list kind: pool` | P9 | |
| `Get-WebBinding` | `iis.list kind: binding site:` | P9 | |
| `New-IISSite`, `New-Website` | `iis.site create <name> path: protocol: address: port: host: pool:` | P9 | `-BindingInformation address:port:host` is split |
| `Remove-IISSite` | `iis.site remove <name>` | P9 | |
| `Start-IISSite`, `Stop-IISSite` | `iis.state start \| stop <name> kind: site` | P9 | |
| `Start-WebAppPool`, `Stop-WebAppPool`, `Restart-WebAppPool` | `iis.state start \| stop \| recycle <name> kind: pool` | P9 | |
| `New-IISSiteBinding`, `New-WebBinding` | `iis.binding add <site> protocol: address: port: host:` | P9 | |
| `Get-Item IIS:\Sites\…`, `Get-ChildItem IIS:\AppPools` | `iis::get_item` (`iis.list <name> kind: site \| pool`) | P9 | helper for the provider `IIS:` |
| `Set-ItemProperty IIS:\Sites\… -Name -Value` | `iis::set_item_property` (`iis.config <kind>/<item>/<name> value:`) | czeka na polecenie | P9 has no command that sets one property |

The provider `IIS:` itself is registered by the runtime (integration task):
it calls `get_item` and `set_item_property`.

## Remote execution over SSH and WS-Management (every system; P9)

`-HostName` (and `-ComputerName` with `-SSHTransport`) reach the computer over
SSH. `-ComputerName` reaches it with the PowerShell remoting protocol over
WS-Management (HTTPS, port 5986 unless `-Port` names another): with
`-Credential` the account is proved with NTLM, or with a user name and password
for `-Authentication Basic`; without `-Credential` (or with `-Authentication
Kerberos`) the Kerberos ticket of the user is used, through the program `curl` of
the system. The output of a script comes back as the text of its
objects. Plain HTTP (port 5985) and CredSSP are `E_PSRP_UNSUPPORTED`.

| Cmdlet | Command | State | Notes |
|---|---|---|---|
| `Invoke-Command -HostName \| -ComputerName \| -Session` | `remote.run <host> command: ["pwsh", "-NoProfile", "-NonInteractive", "-Command", <script>] user: key: port:` | czeka na polecenie | output comes back as text lines; without a remote parameter the block runs locally |
| `New-PSSession` | `remote.run <host> command: ["true"]` (connection test) | czeka na polecenie | the session object keeps the connection parameters |
| `Enter-PSSession` | `remote.shell <host>` | czeka na polecenie | |
| `Remove-PSSession` | none | gotowe | asks `ShouldProcess`; sessions hold no connection |
| `Invoke-Command -ComputerName \| -Session`, `New-PSSession -ComputerName`, `Enter-PSSession -ComputerName` (WSMan) | `nurt-remote`: `Winrm::run_script` | gotowe | `-Credential`, `-Authentication` (NTLM, Basic, Kerberos), `-Port`; each command and each line of `Enter-PSSession` runs in a runspace pool of its own |
| `Copy-Item -ToSession \| -FromSession` | `remote.copy <from> to: <to> recursive:` | czeka na polecenie | `remote::copy_item_session` is called by the `Copy-Item` of the utility crate before its local copy |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
