# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/common/nurt-compat.ps1
# Responsibility:   Registers and unregisters the names of the compatibility interpreters of nurt for a Windows package.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Registers the names of the compatibility interpreters next to nurt.exe.

.DESCRIPTION
nurt-compat.ps1 register   makes the folder "compat" next to this script with
cmd.exe, pwsh.exe, powershell.exe, node.exe, npm.exe, npx.exe, sh.exe and
bash.exe (hard links to nurt.exe, copies where the volume cannot link) and
appends the folder to the end of the PATH of the user.

nurt-compat.ps1 unregister   removes the files and the PATH entry.

The folder is at the end of PATH, so a program of the system (cmd.exe,
powershell.exe) or an installed one (node.exe, pwsh.exe) found earlier keeps
precedence, and the names reach nurt only where no such program exists. Set
NURT_COMPAT_PATH_SCOPE to Machine to use the PATH of the machine (needs
administrator rights). Set NURT_COMPAT_DIR to put the folder elsewhere.
#>

param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('register', 'unregister')]
    [string]$Action
)

$ErrorActionPreference = 'Stop'
$names = 'cmd.exe', 'pwsh.exe', 'powershell.exe', 'node.exe', 'npm.exe', 'npx.exe', 'sh.exe', 'bash.exe'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$exe = Join-Path $root 'nurt.exe'
$compat = if ($env:NURT_COMPAT_DIR) { $env:NURT_COMPAT_DIR } else { Join-Path $root 'compat' }
$scope = if ($env:NURT_COMPAT_PATH_SCOPE -eq 'Machine') { 'Machine' } else { 'User' }

function Update-NurtPath {
    param([string]$Entry, [bool]$Present)
    $key = if ($scope -eq 'Machine') {
        [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager\Environment', $true)
    }
    else {
        [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    }
    $current = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $entries = if ($current) { @($current.Split(';') | Where-Object { $_ }) } else { @() }
    $has = $entries -contains $Entry
    if ($Present -and -not $has) {
        $entries += $Entry
    }
    elseif (-not $Present -and $has) {
        $entries = @($entries | Where-Object { $_ -ne $Entry })
    }
    else {
        $key.Close()
        return
    }
    $key.SetValue('Path', ($entries -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString)
    $key.Close()
    # Deleting a variable that does not exist makes the system announce the
    # change of the environment to running programs.
    [Environment]::SetEnvironmentVariable('NURT_PATH_CHANGED', $null, $scope)
}

if ($Action -eq 'register') {
    if (-not (Test-Path -LiteralPath $exe)) { throw "nurt.exe is not next to this script: $exe" }
    New-Item -ItemType Directory -Force -Path $compat | Out-Null
    foreach ($name in $names) {
        $path = Join-Path $compat $name
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        try { New-Item -ItemType HardLink -Path $path -Target $exe | Out-Null }
        catch { Copy-Item -LiteralPath $exe -Destination $path -Force }
    }
    Update-NurtPath -Entry $compat -Present $true
    Write-Host "registered the interpreter names in $compat"
}
else {
    Update-NurtPath -Entry $compat -Present $false
    foreach ($name in $names) {
        Remove-Item -LiteralPath (Join-Path $compat $name) -Force -ErrorAction SilentlyContinue
    }
    Remove-Item -LiteralPath $compat -Force -ErrorAction SilentlyContinue
    Write-Host 'removed the interpreter names'
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
