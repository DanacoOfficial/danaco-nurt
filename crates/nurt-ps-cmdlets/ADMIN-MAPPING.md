<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           crates/nurt-ps-cmdlets/ADMIN-MAPPING.md -->
<!-- Responsibility:   Mapping of the administration cmdlets to the commands of the Nurt engine. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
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

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
