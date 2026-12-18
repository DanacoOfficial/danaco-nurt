# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ps-oracle/record-output.ps1
# Responsibility:   Records the output, the streams and the exit code of PowerShell 7 for scripts.
# Dependencies:     pwsh 7.5 or newer
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Runs scripts in PowerShell 7 and writes a recording for each script.

.DESCRIPTION
For every script the tool starts a child `pwsh -NoProfile -File` process twice.
The first run captures standard output, standard error and the exit code of the
process. The second run captures the streams: the script runs with all streams
merged into the success stream, and every record is tagged with the name of its
stream. The recording is a text file with the sections [meta], [stdout],
[stderr], [streams] and [exit]; see tools/ps-oracle/README.md.

.PARAMETER Path
Script files or directories. A directory is searched for *.ps1 files.

.PARAMETER OutputDirectory
Directory that receives the recordings. The tree below -Root is kept.

.PARAMETER Root
Directory the relative path of a recording is computed from. The default is
the current directory.

.PARAMETER Platform
Suffix of the recording: none, linux, macos, windows or auto. With auto the
suffix is that of the system the tool runs on. The default is none.

.PARAMETER TimeoutSeconds
Time limit of one child process. The default is 120.

.PARAMETER PwshPath
Program that runs the scripts. The default is the program that runs this tool.

.EXAMPLE
pwsh -NoProfile -File tools/ps-oracle/record-output.ps1 -Path tests/ps/t2 -Root tests/ps/t2 -OutputDirectory tests/ps/t2
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory, Position = 0)]
    [string[]] $Path,

    [Parameter(Mandatory)]
    [string] $OutputDirectory,

    [string] $Root = (Get-Location).Path,

    [ValidateSet('none', 'linux', 'macos', 'windows', 'auto')]
    [string] $Platform = 'none',

    [ValidateRange(1, 3600)]
    [int] $TimeoutSeconds = 120,

    [string] $PwshPath = (Get-Process -Id $PID).Path
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$StreamWrapper = @'
param([string] $ScriptPath)
$ErrorActionPreference = 'Continue'
$global:LASTEXITCODE = 0
& $ScriptPath *>&1 | ForEach-Object {
    $record = $_
    $tag = switch ($record.GetType().Name) {
        'ErrorRecord' { 'error' }
        'WarningRecord' { 'warning' }
        'VerboseRecord' { 'verbose' }
        'DebugRecord' { 'debug' }
        'InformationRecord' { 'information' }
        default { 'output' }
    }
    $text = ($record | Out-String -Width 200).TrimEnd("`r", "`n")
    foreach ($line in ($text -split "`r?`n")) {
        [Console]::Out.WriteLine("$tag`t$line")
    }
}
exit $(if ($null -ne $LASTEXITCODE) { $LASTEXITCODE } else { 0 })
'@

function Get-SystemName {
    if ($IsWindows) { return 'windows' }
    if ($IsMacOS) { return 'macos' }
    return 'linux'
}

function ConvertTo-Lf {
    param([string] $Text)
    return ($Text -replace "`r`n", "`n") -replace "`r", "`n"
}

function Invoke-Child {
    param(
        [string[]] $Arguments,
        [string] $WorkingDirectory
    )
    $info = [System.Diagnostics.ProcessStartInfo]::new($PwshPath)
    foreach ($argument in $Arguments) {
        $info.ArgumentList.Add($argument)
    }
    $info.WorkingDirectory = $WorkingDirectory
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.UseShellExecute = $false
    $info.StandardOutputEncoding = [System.Text.UTF8Encoding]::new($false)
    $info.StandardErrorEncoding = [System.Text.UTF8Encoding]::new($false)
    $process = [System.Diagnostics.Process]::new()
    $process.StartInfo = $info
    [void] $process.Start()
    $stdoutTask = $process.StandardOutput.ReadToEndAsync()
    $stderrTask = $process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
        $process.Kill($true)
        $process.WaitForExit()
        return [pscustomobject]@{
            Stdout = $stdoutTask.Result
            Stderr = $stderrTask.Result
            ExitCode = -1
            TimedOut = $true
        }
    }
    return [pscustomobject]@{
        Stdout = $stdoutTask.Result
        Stderr = $stderrTask.Result
        ExitCode = $process.ExitCode
        TimedOut = $false
    }
}

function Get-ScriptFile {
    param([string[]] $Location)
    foreach ($item in $Location) {
        $resolved = (Resolve-Path -LiteralPath $item).Path
        if (Test-Path -LiteralPath $resolved -PathType Container) {
            Get-ChildItem -LiteralPath $resolved -Recurse -File -Filter '*.ps1' | Sort-Object FullName
        } else {
            Get-Item -LiteralPath $resolved
        }
    }
}

$rootPath = (Resolve-Path -LiteralPath $Root).Path
if (-not (Test-Path -LiteralPath $OutputDirectory)) {
    [void] (New-Item -ItemType Directory -Path $OutputDirectory)
}
$outputPath = (Resolve-Path -LiteralPath $OutputDirectory).Path

$suffix = switch ($Platform) {
    'none' { '' }
    'auto' { '.' + (Get-SystemName) }
    default { ".$Platform" }
}

$streamScript = Join-Path ([System.IO.Path]::GetTempPath()) ("ps-oracle-" + [guid]::NewGuid().ToString('N') + '.ps1')
[System.IO.File]::WriteAllText($streamScript, $StreamWrapper, [System.Text.UTF8Encoding]::new($false))

try {
    foreach ($script in Get-ScriptFile -Location $Path) {
        $scriptDirectory = $script.DirectoryName
        $plain = Invoke-Child -WorkingDirectory $scriptDirectory -Arguments @(
            '-NoProfile', '-NonInteractive', '-File', $script.FullName
        )
        $streams = Invoke-Child -WorkingDirectory $scriptDirectory -Arguments @(
            '-NoProfile', '-NonInteractive', '-File', $streamScript, $script.FullName
        )

        $relative = [System.IO.Path]::GetRelativePath($rootPath, $script.FullName)
        $target = Join-Path $outputPath ([System.IO.Path]::ChangeExtension($relative, $null).TrimEnd('.') + $suffix + '.golden')
        $targetDirectory = Split-Path -Parent $target
        if (-not (Test-Path -LiteralPath $targetDirectory)) {
            [void] (New-Item -ItemType Directory -Path $targetDirectory)
        }

        $meta = @(
            '[meta]'
            "script=$($relative -replace '\\', '/')"
            "pwsh=$($PSVersionTable.PSVersion)"
            "edition=$($PSVersionTable.PSEdition)"
            "platform=$(Get-SystemName)"
            "timed_out=$($plain.TimedOut -or $streams.TimedOut)".ToLowerInvariant()
        ) -join "`n"

        $builder = [System.Text.StringBuilder]::new()
        [void] $builder.Append($meta).Append("`n")
        [void] $builder.Append("[stdout]`n").Append((ConvertTo-Lf $plain.Stdout))
        if ($plain.Stdout.Length -gt 0 -and -not $plain.Stdout.EndsWith("`n")) { [void] $builder.Append("`n") }
        [void] $builder.Append("[stderr]`n").Append((ConvertTo-Lf $plain.Stderr))
        if ($plain.Stderr.Length -gt 0 -and -not $plain.Stderr.EndsWith("`n")) { [void] $builder.Append("`n") }
        [void] $builder.Append("[streams]`n").Append((ConvertTo-Lf $streams.Stdout))
        if ($streams.Stdout.Length -gt 0 -and -not $streams.Stdout.EndsWith("`n")) { [void] $builder.Append("`n") }
        [void] $builder.Append("[exit]`n").Append($plain.ExitCode).Append("`n")

        [System.IO.File]::WriteAllText($target, $builder.ToString(), [System.Text.UTF8Encoding]::new($false))
        Write-Verbose "recorded $target"
        [pscustomobject]@{
            Script = $script.FullName
            Recording = $target
            ExitCode = $plain.ExitCode
        }
    }
} finally {
    Remove-Item -LiteralPath $streamScript -Force -ErrorAction SilentlyContinue
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
