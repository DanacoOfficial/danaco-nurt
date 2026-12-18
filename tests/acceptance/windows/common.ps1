# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/windows/common.ps1
# Responsibility:   Result recording and process helpers of the Windows acceptance scripts.
# Dependencies:     Windows PowerShell 5.1
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Helpers dot-sourced by the acceptance scripts of tests/acceptance/windows.

.DESCRIPTION
The scripts run in Windows PowerShell 5.1 (powershell.exe of System32 started
by its full path), because the names pwsh and powershell in PATH lead to nurt
after the installation. A script calls Start-Acceptance with its name and a
results directory, records one result per scenario and ends with
Complete-Acceptance, whose exit code is 1 when any scenario failed.

The results file <results-dir>\<name>.tsv holds one line per scenario: the
identifier, PASS, FAIL or SKIP, and the detail, separated by tabs.
#>

$script:AcceptanceFailed = $false
$script:AcceptanceResults = $null
$script:AcceptanceWork = $null

function Update-SessionPath {
    # Reads PATH of the machine and of the user again, as a new console would.
    $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    $user = [Environment]::GetEnvironmentVariable('Path', 'User')
    $env:Path = (@($machine, $user) | Where-Object { $_ }) -join ';'
    $env:ComSpec = [Environment]::GetEnvironmentVariable('ComSpec', 'Machine')
}

function Start-Acceptance {
    param([string]$Name, [string]$ResultsDirectory)
    New-Item -ItemType Directory -Force -Path $ResultsDirectory | Out-Null
    $script:AcceptanceResults = Join-Path $ResultsDirectory "$Name.tsv"
    Set-Content -Path $script:AcceptanceResults -Value $null -Encoding UTF8
    # The work directory lies below the current directory, the project of the
    # run: a change outside the project needs an approval, so the scenarios of
    # undo work in a directory of the project.
    $script:AcceptanceWork = Join-Path (Get-Location).Path ("nurt-acceptance-$Name-" + [Guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Force -Path $script:AcceptanceWork | Out-Null
    Update-SessionPath
    return $script:AcceptanceWork
}

function Add-Result {
    param([string]$Id, [ValidateSet('PASS', 'FAIL', 'SKIP')][string]$Status, [string]$Detail)
    $text = ($Detail -replace "[`t`r`n]+", ' ')
    if ($text.Length -gt 400) { $text = $text.Substring(0, 400) }
    Add-Content -Path $script:AcceptanceResults -Value "$Id`t$Status`t$text" -Encoding UTF8
    Write-Output ('{0,-4} {1,-4} {2}' -f $Id, $Status, $text)
    if ($Status -eq 'FAIL') { $script:AcceptanceFailed = $true }
}

function Assert-Equal {
    param([string]$Id, [string]$Expected, [string]$Actual, [string]$Detail)
    if ($Expected -ceq $Actual) {
        Add-Result $Id PASS $Detail
    } else {
        Add-Result $Id FAIL "$Detail; expected [$Expected] got [$Actual]"
    }
}

function Join-Lines {
    param([string]$Text)
    return (($Text -split "`r?`n") | Where-Object { $_ -ne '' }) -join '|'
}

function Resolve-Program {
    param([string]$Name)
    $command = Get-Command $Name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command) { return $command.Source }
    return $null
}

function Invoke-Captured {
    # Runs a program with a raw command line, so that quotes reach it as
    # written, and returns the exit code, the standard output and the
    # standard error. Code 124 means that the time limit ended the run.
    param(
        [string]$File,
        [string]$Arguments = '',
        [int]$Seconds = 120,
        [string]$Directory = (Get-Location).Path
    )
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $File
    $info.Arguments = $Arguments
    $info.WorkingDirectory = $Directory
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = [Text.Encoding]::UTF8
    $info.StandardErrorEncoding = [Text.Encoding]::UTF8
    try {
        $process = [System.Diagnostics.Process]::Start($info)
    } catch {
        return [pscustomobject]@{ Code = -1; Out = ''; Err = $_.Exception.Message }
    }
    $out = $process.StandardOutput.ReadToEndAsync()
    $err = $process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit($Seconds * 1000)) {
        $process.Kill()
        $process.WaitForExit()
        return [pscustomobject]@{ Code = 124; Out = $out.Result.TrimEnd(); Err = $err.Result.TrimEnd() }
    }
    $process.WaitForExit()
    return [pscustomobject]@{ Code = $process.ExitCode; Out = $out.Result.TrimEnd(); Err = $err.Result.TrimEnd() }
}

function Measure-MedianMilliseconds {
    param([int]$Count, [string]$File, [string]$Arguments)
    $times = for ($i = 0; $i -lt $Count; $i++) {
        $watch = [Diagnostics.Stopwatch]::StartNew()
        Invoke-Captured -File $File -Arguments $Arguments | Out-Null
        $watch.Stop()
        [int]$watch.Elapsed.TotalMilliseconds
    }
    $sorted = @($times | Sort-Object)
    if ($sorted.Count % 2) { return $sorted[($sorted.Count - 1) / 2] }
    return [int](($sorted[$sorted.Count / 2 - 1] + $sorted[$sorted.Count / 2]) / 2)
}

function Complete-Acceptance {
    Remove-Item -Recurse -Force -Path $script:AcceptanceWork -ErrorAction SilentlyContinue
    Write-Output "results: $script:AcceptanceResults"
    if ($script:AcceptanceFailed) { exit 1 }
    exit 0
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
