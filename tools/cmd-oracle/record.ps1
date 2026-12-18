# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/cmd-oracle/record.ps1
# Responsibility:   Prepares the run of one corpus case and writes its golden file from the output of cmd.exe.
# Dependencies:     Windows PowerShell 5.1, cmd.exe
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Helper of record.cmd: prepares and finishes the recording of one case.

.DESCRIPTION
Mode Prepare reads <case>.run.json and writes, below the run directory, the
files meta\wrap.cmd (script cases only), meta\launch.cmd and meta\stdin.txt.
Mode Finish reads the files that the run left in meta and writes <case>.golden
next to the case, with source = "oracle". The format of the golden file and the
layout of the run directory are defined in tests/cmd/README.md.

.PARAMETER Mode
Prepare or Finish.

.PARAMETER Case
Full path of the file <case>.cmd of the corpus.

.PARAMETER Run
Full path of the run directory, with the subdirectories case and meta.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][ValidateSet('Prepare', 'Finish')][string]$Mode,
    [Parameter(Mandatory = $true)][string]$Case,
    [Parameter(Mandatory = $true)][string]$Run
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$OemCodePage = [System.Globalization.CultureInfo]::CurrentCulture.TextInfo.OEMCodePage
$OemEncoding = [System.Text.Encoding]::GetEncoding($OemCodePage)
$StrictOem = [System.Text.Encoding]::GetEncoding(
    $OemCodePage,
    [System.Text.EncoderFallback]::ExceptionFallback,
    [System.Text.DecoderFallback]::ExceptionFallback)
$Utf8 = New-Object System.Text.UTF8Encoding($false)
$Marker = '{CASE_DIR}'

function Get-RunSettings {
    param([string]$CaseFile)
    $settings = @{ args_raw = ''; stdin = ''; command_line = $null; env_report = @() }
    $path = [System.IO.Path]::ChangeExtension($CaseFile, 'run.json')
    if (-not (Test-Path -LiteralPath $path)) {
        return $settings
    }
    $json = Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
    $names = @($json.PSObject.Properties | ForEach-Object { $_.Name })
    foreach ($key in 'args_raw', 'stdin', 'command_line') {
        if (($names -contains $key) -and ($null -ne $json.$key)) {
            $settings[$key] = [string]$json.$key
        }
    }
    if (($names -contains 'env_report') -and ($null -ne $json.env_report)) {
        $settings['env_report'] = @($json.env_report | ForEach-Object { [string]$_ })
    }
    return $settings
}

function Write-Oem {
    param([string]$Path, [string]$Text)
    [System.IO.File]::WriteAllText($Path, $Text, $OemEncoding)
}

function Invoke-Prepare {
    $settings = Get-RunSettings $Case
    $name = [System.IO.Path]::GetFileNameWithoutExtension($Case)
    $caseDir = Join-Path $Run 'case'
    $meta = Join-Path $Run 'meta'
    $script = Join-Path $caseDir ($name + '.cmd')
    $cmdExe = Join-Path $env:SystemRoot 'System32\cmd.exe'
    $stdinFile = Join-Path $meta 'stdin.txt'
    $stdoutFile = Join-Path $meta 'stdout.bin'
    $stderrFile = Join-Path $meta 'stderr.bin'

    Write-Oem $stdinFile $settings['stdin']

    $redirect = '<"{0}" >"{1}" 2>"{2}"' -f $stdinFile, $stdoutFile, $stderrFile
    if ($null -ne $settings['command_line']) {
        $commandLine = $settings['command_line'].Replace('%', '%%').Replace('{SCRIPT}', $script)
        $invoke = '@"{0}" {1} {2}' -f $cmdExe, $commandLine, $redirect
    }
    else {
        $wrapFile = Join-Path $meta 'wrap.cmd'
        $wrap = @(
            ('@call "{0}" {1}' -f $script, $settings['args_raw']),
            '@set "NURT_CASE_RC=%ERRORLEVEL%"',
            ('@>"{0}" cd' -f (Join-Path $meta 'cwd.txt')),
            ('@>"{0}" set' -f (Join-Path $meta 'env.txt')),
            '@exit %NURT_CASE_RC%'
        ) -join "`r`n"
        Write-Oem $wrapFile ($wrap + "`r`n")
        $invoke = '@"{0}" /d /c "{1}" {2}' -f $cmdExe, $wrapFile, $redirect
    }

    $launch = @(
        ('@cd /d "{0}"' -f $caseDir),
        $invoke,
        ('@>"{0}" echo %ERRORLEVEL%' -f (Join-Path $meta 'proc_exit.txt'))
    ) -join "`r`n"
    Write-Oem (Join-Path $meta 'launch.cmd') ($launch + "`r`n")
}

function ConvertTo-TomlString {
    param([string]$Text)
    $builder = New-Object System.Text.StringBuilder
    [void]$builder.Append('"')
    foreach ($ch in $Text.ToCharArray()) {
        $code = [int]$ch
        switch ($code) {
            34 { [void]$builder.Append('\"') }
            92 { [void]$builder.Append('\\') }
            8 { [void]$builder.Append('\b') }
            9 { [void]$builder.Append('\t') }
            10 { [void]$builder.Append('\n') }
            12 { [void]$builder.Append('\f') }
            13 { [void]$builder.Append('\r') }
            default {
                if ($code -lt 32 -or $code -eq 127) {
                    [void]$builder.Append(('\u{0:X4}' -f $code))
                }
                else {
                    [void]$builder.Append($ch)
                }
            }
        }
    }
    [void]$builder.Append('"')
    return $builder.ToString()
}

function ConvertTo-TomlKey {
    param([string]$Name)
    if ($Name -match '^[A-Za-z0-9_-]+$') {
        return $Name
    }
    return ConvertTo-TomlString $Name
}

function ConvertTo-Normalized {
    param([string]$Text, [string]$CaseDir)
    if ($Text.Contains($Marker)) {
        throw "the output contains the marker $Marker"
    }
    $options = [System.Text.RegularExpressions.RegexOptions]::IgnoreCase
    return [System.Text.RegularExpressions.Regex]::Replace(
        $Text, [System.Text.RegularExpressions.Regex]::Escape($CaseDir), $Marker, $options)
}

function Read-Decoded {
    param([string]$Path, [string]$What)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    try {
        return $StrictOem.GetString($bytes)
    }
    catch {
        throw "the $What has bytes that code page $OemCodePage cannot decode"
    }
}

function Get-WindowsBuild {
    $cmdExe = Join-Path $env:SystemRoot 'System32\cmd.exe'
    $text = (& $cmdExe /d /c ver) -join ' '
    $match = [System.Text.RegularExpressions.Regex]::Match($text, 'Version\s+([0-9.]+)\]')
    if (-not $match.Success) {
        throw 'the version of Windows was not found in the output of ver'
    }
    return $match.Groups[1].Value
}

function Invoke-Finish {
    $settings = Get-RunSettings $Case
    $caseDir = Join-Path $Run 'case'
    $meta = Join-Path $Run 'meta'

    $exitText = (Read-Decoded (Join-Path $meta 'proc_exit.txt') 'exit code file').Trim()
    $exitCode = [int64]$exitText
    if ($exitCode -gt 2147483647) {
        $exitCode = $exitCode - 4294967296
    }

    $stdout = ConvertTo-Normalized (Read-Decoded (Join-Path $meta 'stdout.bin') 'standard output') $caseDir
    $stderr = ConvertTo-Normalized (Read-Decoded (Join-Path $meta 'stderr.bin') 'standard error') $caseDir

    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add('source = "oracle"')
    $lines.Add('windows_build = ' + (ConvertTo-TomlString (Get-WindowsBuild)))
    $lines.Add('codepage = ' + $OemCodePage)
    $lines.Add('exit_code = ' + $exitCode)
    $lines.Add('stdout = ' + (ConvertTo-TomlString $stdout))
    $lines.Add('stderr = ' + (ConvertTo-TomlString $stderr))

    $cwdFile = Join-Path $meta 'cwd.txt'
    if (Test-Path -LiteralPath $cwdFile) {
        $cwd = (Read-Decoded $cwdFile 'current directory file').TrimEnd("`r", "`n")
        $lines.Add('cwd = ' + (ConvertTo-TomlString (ConvertTo-Normalized $cwd $caseDir)))
    }

    $envFile = Join-Path $meta 'env.txt'
    $reported = @($settings['env_report'])
    if ((Test-Path -LiteralPath $envFile) -and ($reported.Count -gt 0)) {
        $variables = New-Object 'System.Collections.Generic.Dictionary[string,string]' ([System.StringComparer]::OrdinalIgnoreCase)
        foreach ($line in (Read-Decoded $envFile 'environment file') -split "`r?`n") {
            $index = $line.IndexOf('=')
            if ($index -gt 0) {
                $variables[$line.Substring(0, $index)] = $line.Substring($index + 1)
            }
        }
        $values = New-Object System.Collections.Generic.List[string]
        foreach ($name in $reported) {
            if ($variables.ContainsKey($name)) {
                $value = ConvertTo-Normalized $variables[$name] $caseDir
                $values.Add((ConvertTo-TomlKey $name) + ' = ' + (ConvertTo-TomlString $value))
            }
        }
        if ($values.Count -gt 0) {
            $lines.Add('')
            $lines.Add('[env]')
            foreach ($value in $values) {
                $lines.Add($value)
            }
        }
    }

    $goldenFile = [System.IO.Path]::ChangeExtension($Case, 'golden')
    [System.IO.File]::WriteAllText($goldenFile, (($lines -join "`n") + "`n"), $Utf8)
}

try {
    if ($Mode -eq 'Prepare') {
        Invoke-Prepare
    }
    else {
        Invoke-Finish
    }
    exit 0
}
catch {
    [Console]::Error.WriteLine('record.ps1: ' + $_.Exception.Message)
    exit 1
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
