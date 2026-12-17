# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/windows/undo.ps1
# Responsibility:   Checks undo and redo of NTFS metadata, streams, links and junctions on Windows.
# Dependencies:     Windows PowerShell 5.1, nurt.exe under test
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Usage: powershell -NoProfile -File undo.ps1 -Nurt <nurt.exe> -ResultsDirectory <dir> [-Work <dir>]
#
# Every scenario builds a directory, takes a snapshot, runs one Nurt program,
# takes the snapshot again, runs undo, redo and undo and compares the
# snapshots: undo equals the state before, redo equals the state after. A
# snapshot records for every entry the kind, the attributes, the SHA-256 of the
# data, the SDDL of the security descriptor, the alternate data streams with
# their contents, the target of a link or junction and the modification time
# of files. Results go to undo.tsv (identifier, PASS or FAIL, detail).

param(
    [Parameter(Mandatory = $true)][string]$Nurt,
    [Parameter(Mandatory = $true)][string]$ResultsDirectory,
    [string]$Work = "$env:TEMP\nurt-undo-win"
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $ResultsDirectory | Out-Null
$results = New-Object System.Collections.Generic.List[string]
$failed = 0
$stamp = [datetime]'2023-11-14T22:13:20Z'

New-Item -ItemType Directory -Force -Path $Work | Out-Null
foreach ($root in @($Work, $env:LOCALAPPDATA) | ForEach-Object { [System.IO.Path]::GetPathRoot($_) } | Sort-Object -Unique) {
    $drive = New-Object System.IO.DriveInfo $root
    Write-Host ('volume {0}: {1:N1} GiB free of {2:N1} GiB' -f $drive.Name, ($drive.AvailableFreeSpace / 1GB), ($drive.TotalSize / 1GB))
}

function Get-Snapshot([string]$Root) {
    $state = @{}
    foreach ($item in Get-ChildItem -LiteralPath $Root -Recurse -Force) {
        $key = $item.FullName.Substring($Root.Length)
        $record = [ordered]@{ attributes = [string]$item.Attributes }
        if ($item.LinkType) {
            $record.link = "$($item.LinkType):$($item.Target -join ',')"
        }
        elseif (-not $item.PSIsContainer) {
            $record.sha256 = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash
            $record.mtime = $item.LastWriteTimeUtc.Ticks
            $streams = Get-Item -LiteralPath $item.FullName -Stream * -ErrorAction SilentlyContinue |
                Where-Object { $_.Stream -ne ':$DATA' } | Sort-Object Stream
            $record.streams = ($streams | ForEach-Object {
                    $name = $_.Stream
                    $data = Get-Content -LiteralPath $item.FullName -Stream $name -Raw -ErrorAction SilentlyContinue
                    "$name=$data"
                }) -join '|'
        }
        $record.sddl = (Get-Acl -LiteralPath $item.FullName).Sddl
        $state[$key] = ($record.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ';'
    }
    return $state
}

function Compare-Snapshot($Want, $Have) {
    $lines = @()
    foreach ($key in (@($Want.Keys) + @($Have.Keys) | Sort-Object -Unique)) {
        if (-not $Have.ContainsKey($key)) { $lines += "missing: $key" }
        elseif (-not $Want.ContainsKey($key)) { $lines += "unexpected: $key" }
        elseif ($Want[$key] -ne $Have[$key]) { $lines += "$key`: expected [$($Want[$key])] found [$($Have[$key])]" }
    }
    return $lines
}

function Invoke-Nurt([string[]]$Arguments) {
    $env:NURT_APPROVE = '1'
    # The scenarios check what undo restores, not the space reserve. With the
    # default reserve, 15 % of the volume, a runner whose volume has less free
    # space keeps no previous content, and every undo then finds nothing.
    $env:NURT_SPACE_RESERVE = '1gib'
    $env:NURT_SPACE_SOFT = '2gib'
    # Windows PowerShell 5.1 drops the double quotes inside an argument of a native
    # program unless each of them is escaped with a backslash.
    $Arguments = @($Arguments | ForEach-Object { $_ -replace '"', '\"' })
    $output = & $Nurt @Arguments 2>&1 | Out-String
    return @{ Code = $LASTEXITCODE; Output = $output }
}

function Test-Scenario([string]$Id, [string]$Title, [scriptblock]$Setup, [scriptblock]$Program) {
    $root = Join-Path $Work $Id
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path $root | Out-Null
    $env:NURT_SESSION = "undo-win-$Id-$PID"
    $detail = ''
    $ok = $true
    $report = ''
    try {
        & $Setup $root
        $before = Get-Snapshot $root
        $run = Invoke-Nurt @('exec', (& $Program $root))
        $report = $run.Output
        if ($run.Code -ne 0) { throw "program failed ($($run.Code)): $($run.Output.Trim())" }
        $after = Get-Snapshot $root
        foreach ($step in @(@('undo', $before), @('redo', $after), @('undo', $before))) {
            $done = Invoke-Nurt @($step[0])
            if ($done.Code -ne 0) { throw "$($step[0]) failed ($($done.Code)): $($done.Output.Trim())" }
            $diff = Compare-Snapshot $step[1] (Get-Snapshot $root)
            if ($diff.Count -gt 0) { throw "$($step[0]) differs: $(($diff | Select-Object -First 4) -join ' | ')" }
        }
    }
    catch {
        $ok = $false
        $detail = $_.Exception.Message
        # The summary of the program and its irreversible changes tell why an
        # undo found nothing to restore.
        $lines = @($report -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ })
        $notes = @($lines | Select-Object -First 1) + @($lines | Select-Object -Skip 1 | Where-Object { $_ -like 'irreversible*' } | Select-Object -First 3)
        if ($notes.Count -gt 0) { $detail += " | program: $($notes -join ' | ')" }
    }
    $status = if ($ok) { 'PASS' } else { 'FAIL' }
    if (-not $ok) { $script:failed++ }
    $line = "$Id`t$status`t${Title}: $detail"
    Write-Output $line
    $script:results.Add($line)
}

function Q([string]$Path) { '"' + ($Path -replace '\\', '/') + '"' }

function New-File([string]$Path, [string]$Text) {
    New-Item -ItemType Directory -Force -Path (Split-Path $Path) | Out-Null
    Set-Content -LiteralPath $Path -Value $Text -NoNewline
    (Get-Item -LiteralPath $Path).LastWriteTimeUtc = $stamp
}

$withHardLinks = { param($r) New-File "$r\a" 'shared'; New-Item -ItemType HardLink -Path "$r\b" -Target "$r\a" | Out-Null; New-File "$r\other" 'other'; New-Item -ItemType Directory -Path "$r\dir" | Out-Null }
$withStreams = {
    param($r)
    New-File "$r\f" 'main data'
    Set-Content -LiteralPath "$r\f" -Stream 'note' -Value 'alternate stream'
    Set-Content -LiteralPath "$r\f" -Stream 'second' -Value 'two'
    New-File "$r\g" 'other'
    New-Item -ItemType Directory -Path "$r\dir" | Out-Null
}
$withAttributes = {
    param($r)
    New-File "$r\f" 'attributes'
    (Get-Item -LiteralPath "$r\f").Attributes = 'ReadOnly,Hidden,Archive'
    # The read-only attribute stops a change of the content (E_PERMISSION), so
    # the edited file has the other attributes only.
    New-File "$r\h" 'attributes'
    (Get-Item -LiteralPath "$r\h").Attributes = 'Hidden,Archive'
    New-File "$r\g" 'plain'
    $acl = Get-Acl "$r\g"
    $acl.SetAccessRuleProtection($true, $true)
    $rule = New-Object System.Security.AccessControl.FileSystemAccessRule('Everyone', 'ReadAndExecute', 'Allow')
    $acl.AddAccessRule($rule)
    Set-Acl -LiteralPath "$r\g" -AclObject $acl
    New-Item -ItemType Directory -Path "$r\dir" | Out-Null
}
$withLinks = {
    param($r)
    New-File "$r\tree\file" 'payload'
    New-Item -ItemType Directory -Path "$r\tree\sub" | Out-Null
    New-Item -ItemType Junction -Path "$r\tree\junction" -Target "$r\tree\sub" | Out-Null
    New-Item -ItemType SymbolicLink -Path "$r\tree\symlink" -Target "$r\tree\file" | Out-Null
    # New-Item of Windows PowerShell 5.1 resolves a relative target against the
    # current directory and refuses a target that does not exist, so mklink
    # creates the relative and the dangling link.
    cmd /c mklink "$r\tree\relative" file | Out-Null
    cmd /c mklink "$r\tree\missing" no-such-target | Out-Null
    New-Item -ItemType HardLink -Path "$r\tree\hard" -Target "$r\tree\file" | Out-Null
    New-Item -ItemType Directory -Path "$r\dest" | Out-Null
}

Test-Scenario 'W1' 'remove a file with two hard links' $withHardLinks { param($r) "remove $(Q "$r\a")" }
Test-Scenario 'W2' 'overwrite a file with two hard links' $withHardLinks { param($r) "write $(Q "$r\a") `"replaced`"" }
Test-Scenario 'W3' 'remove a file with alternate data streams' $withStreams { param($r) "remove $(Q "$r\f")" }
Test-Scenario 'W4' 'overwrite a file with alternate data streams' $withStreams { param($r) "write $(Q "$r\f") `"new`"" }
Test-Scenario 'W5' 'move a file with streams over another' $withStreams { param($r) "move $(Q "$r\f") $(Q "$r\g") on_conflict: overwrite" }
Test-Scenario 'W6' 'remove a file with attributes and an explicit ACL' $withAttributes { param($r) "remove $(Q "$r\g")" }
Test-Scenario 'W7' 'edit a file with attributes' $withAttributes { param($r) "replace `"attributes`" `"edited`" in: $(Q "$r\h")" }
Test-Scenario 'W8' 'change the attributes of a file with an ACL' $withAttributes { param($r) "attributes $(Q "$r\g") readonly: true hidden: true" }
Test-Scenario 'W9' 'remove a tree with links and junctions' $withLinks { param($r) "remove $(Q "$r\tree")" }
Test-Scenario 'W10' 'copy a tree with links and junctions' $withLinks { param($r) "copy $(Q "$r\tree") $(Q "$r\dest\tree")" }
Test-Scenario 'W11' 'move a tree with links and junctions' $withLinks { param($r) "move $(Q "$r\tree") $(Q "$r\dest\moved")" }

$results | Set-Content -Path (Join-Path $ResultsDirectory 'undo.tsv')
if ($failed -gt 0) { exit 1 }
exit 0
