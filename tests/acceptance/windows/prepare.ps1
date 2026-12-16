# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/windows/prepare.ps1
# Responsibility:   Prepares a Windows 11 machine for the clean-machine acceptance.
# Dependencies:     Windows PowerShell 5.1, administrator token
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Prepares a disposable Windows 11 machine for cmd.ps1, ps.ps1 and node.ps1.

.DESCRIPTION
The machine must be disposable: the script hides programs of the system and
redirects cmd.exe.

1. Node.js and PowerShell 7 are hidden: their folders under Program Files are
   renamed and their entries leave PATH of the machine and of the user.
2. The setup wizard installs Nurt silently for all users with the interpreter
   names and the replacement of cmd.exe through Image File Execution Options
   (level P2 of design W14).
3. The audit of process creation (event 4688) is enabled with the command
   line.
4. cmd.exe of System32 and of SysWOW64 stays in place: Image File Execution
   Options start Nurt instead of it, and MSBuild checks that the file exists
   before its Exec task starts it (error MSB6004 without the file). Scenario
   A8 checks that no process with the image cmd.exe starts.
5. The start time of the scenarios is written to <results-dir>\start.txt for
   scenario A8.

.PARAMETER Setup
The setup wizard nurt-VERSION-x86_64-pc-windows-msvc-setup.exe.

.PARAMETER ResultsDirectory
Directory of the setup log and of start.txt.

.EXAMPLE
C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -File prepare.ps1 -Setup .\nurt-setup.exe -ResultsDirectory C:\praca\results
#>
param(
    [Parameter(Mandatory = $true)][string]$Setup,
    [Parameter(Mandatory = $true)][string]$ResultsDirectory
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $ResultsDirectory | Out-Null

foreach ($folder in @("$env:ProgramFiles\nodejs", "$env:ProgramFiles\PowerShell")) {
    if (Test-Path $folder) {
        Rename-Item -Path $folder -NewName ((Split-Path $folder -Leaf) + '.hidden')
    }
}
foreach ($scope in @('Machine', 'User')) {
    $path = [Environment]::GetEnvironmentVariable('Path', $scope)
    if ($path) {
        $kept = ($path -split ';') | Where-Object { $_ -and $_ -notmatch '\\nodejs\\?$' -and $_ -notmatch '\\PowerShell\\7\\?$' -and $_ -notmatch '\\npm\\?$' }
        [Environment]::SetEnvironmentVariable('Path', ($kept -join ';'), $scope)
    }
}

$log = Join-Path $ResultsDirectory 'setup.log'
$process = Start-Process -FilePath $Setup -ArgumentList @('/S', '--scope', 'machine', '--replace-cmd', '--log', "`"$log`"") -Wait -PassThru
if ($process.ExitCode -ne 0) {
    throw "the setup ended with exit code $($process.ExitCode); log: $log"
}

& auditpol.exe /set /subcategory:"Process Creation" /success:enable | Out-Null
New-Item -Force -Path 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Policies\System\Audit' | Out-Null
Set-ItemProperty -Path 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Policies\System\Audit' -Name 'ProcessCreationIncludeCmdLine_Enabled' -Value 1 -Type DWord

$machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
$env:Path = $machinePath + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
$nurt = Get-Command nurt.exe -ErrorAction Stop
& $nurt.Source --version
(Get-Date).ToUniversalTime().ToString('o') | Set-Content -Path (Join-Path $ResultsDirectory 'start.txt') -Encoding ASCII
Write-Output "nurt: $($nurt.Source)"
Write-Output "ComSpec: $([Environment]::GetEnvironmentVariable('ComSpec', 'Machine'))"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
