# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/windows/cmd.ps1
# Responsibility:   Clean-machine acceptance of the cmd interpreter on Windows 11 (A1-A9).
# Dependencies:     Windows PowerShell 5.1, prepare.ps1, Python (A3, A4), Visual Studio Build Tools (A5, A6)
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Runs the scenarios A1 to A9 of the clean-machine criteria of the cmd
interpreter (design W14, section 6.2).

.DESCRIPTION
The machine is prepared by prepare.ps1: Nurt is installed for all users with
the replacement of cmd.exe through Image File Execution Options and the audit
of process creation is on. A scenario whose program is not installed (Python,
the Build Tools of Visual Studio) is skipped with the reason.

.PARAMETER ResultsDirectory
Directory of cmd.tsv; start.txt of prepare.ps1 is read from it for A8.

.EXAMPLE
C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -File cmd.ps1 -ResultsDirectory C:\praca\results
#>
param([Parameter(Mandatory = $true)][string]$ResultsDirectory)

. (Join-Path $PSScriptRoot 'common.ps1')
$work = Start-Acceptance -Name 'cmd' -ResultsDirectory $ResultsDirectory
$nurt = Resolve-Program 'nurt.exe'
$python = Resolve-Program 'python.exe'
$installDirectory = Split-Path $nurt -Parent

# A1: a command line of cmd.
$run = Invoke-Captured -File $nurt -Arguments 'cmd /C "echo ok & exit /b 3"' -Directory $work
Assert-Equal 'A1' '3:ok' "$($run.Code):$($run.Out)" 'nurt.exe cmd /C'

# A2: a batch file opened through its file type.
Set-Content -Path (Join-Path $work 'test.bat') -Value "@echo off`r`nexit /b 4" -Encoding ASCII
Set-Content -Path (Join-Path $work 'zero.bat') -Value "@echo off`r`necho batch`r`nexit /b 0" -Encoding ASCII
try {
    $started = Start-Process -FilePath (Join-Path $work 'test.bat') -WorkingDirectory $work -Wait -PassThru -WindowStyle Hidden
    Assert-Equal 'A2' '4' "$($started.ExitCode)" 'Start-Process test.bat'
} catch {
    Add-Result 'A2' FAIL "Start-Process failed: $($_.Exception.Message)"
}

# A3: CreateProcess with a batch file.
if ($python) {
    $run = Invoke-Captured -File $python -Arguments '-c "import subprocess;print(subprocess.call([''zero.bat'']))"' -Directory $work
    Assert-Equal 'A3' '0|batch|0' "$($run.Code)|$(Join-Lines $run.Out)" "Python subprocess.call(['zero.bat']); stderr: $($run.Err)"
} else {
    Add-Result 'A3' SKIP 'Python is not installed'
}

# A4: subprocess with shell=True uses ComSpec.
if ($python) {
    $run = Invoke-Captured -File $python -Arguments '-c "import subprocess;subprocess.call(''echo %COMSPEC%'',shell=True)"' -Directory $work
    $expected = Join-Path $installDirectory 'cmd.exe'
    Assert-Equal 'A4' "0:$expected" "$($run.Code):$($run.Out)" "subprocess shell=True; stderr: $($run.Err)"
} else {
    Add-Result 'A4' SKIP 'Python is not installed'
}

# A5 and A6 need the Build Tools of Visual Studio.
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = $null
if (Test-Path $vswhere) {
    $vs = & $vswhere -latest -products * -requires Microsoft.Component.MSBuild -property installationPath
}

# A5: the Exec task of MSBuild.
if ($vs) {
    $msbuild = Get-ChildItem -Path (Join-Path $vs 'MSBuild') -Recurse -Filter MSBuild.exe | Where-Object { $_.FullName -match '\\Bin\\MSBuild\.exe$' } | Select-Object -First 1
    $project = '<Project><Target Name="Build"><Exec Command="echo dir=%CD% &amp;&amp; exit /b 2" /></Target></Project>'
    Set-Content -Path (Join-Path $work 'exec.proj') -Value $project -Encoding UTF8
    $run = Invoke-Captured -File $msbuild.FullName -Arguments '-nologo -v:n exec.proj' -Seconds 300 -Directory $work
    $echoed = $run.Out -match [regex]::Escape("dir=$work")
    $failed = $run.Out -match 'MSB3073' -and $run.Out -match 'code 2'
    if ($run.Code -ne 0 -and $echoed -and $failed) {
        Add-Result 'A5' PASS 'MSB3073 with code 2 and the output of echo'
    } else {
        Add-Result 'A5' FAIL "exit $($run.Code), echo=$echoed, MSB3073 code 2=$failed; $(($run.Out -split "`n" | Select-String 'MSB|dir=|error') -join ' ')"
    }
} else {
    Add-Result 'A5' SKIP 'the Build Tools of Visual Studio are not installed'
}

# A6: the Developer Command Prompt of Visual Studio.
if ($vs) {
    $devcmd = Join-Path $vs 'Common7\Tools\VsDevCmd.bat'
    $run = Invoke-Captured -File $nurt -Arguments "cmd /C `"call `"$devcmd`" -arch=x64 -no_logo && where cl && echo INCLUDE=%INCLUDE% && echo LIB=%LIB%`"" -Seconds 300 -Directory $work
    $lines = $run.Out -split "`r?`n"
    $cl = $lines | Where-Object { $_ -match '\\cl\.exe$' } | Select-Object -First 1
    $include = $lines | Where-Object { $_ -match '^INCLUDE=.+\\include' } | Select-Object -First 1
    $lib = $lines | Where-Object { $_ -match '^LIB=.+\\lib' } | Select-Object -First 1
    if ($run.Code -eq 0 -and $cl -and $include -and $lib) {
        Add-Result 'A6' PASS "cl: $cl"
    } else {
        Add-Result 'A6' FAIL "exit $($run.Code), cl=[$cl], INCLUDE set=$([bool]$include), LIB set=$([bool]$lib); $(($run.Out + ' ' + $run.Err).Substring(0, [Math]::Min(300, ($run.Out + ' ' + $run.Err).Length)))"
    }
} else {
    Add-Result 'A6' SKIP 'the Build Tools of Visual Studio are not installed'
}

# A7: npm run of a script with &&.
$project = Join-Path $work 'npmproj'
New-Item -ItemType Directory -Force -Path $project | Out-Null
Set-Content -Path (Join-Path $project 'package.json') -Value '{"name":"npmproj","version":"1.0.0","scripts":{"build":"echo a && echo b"}}' -Encoding ASCII
$npm = Resolve-Program 'npm.exe'
$run = Invoke-Captured -File $npm -Arguments 'run --silent build' -Directory $project
Assert-Equal 'A7' '0|a |b' "$($run.Code)|$(Join-Lines $run.Out)" "npm run build ($npm); stderr: $($run.Err)"

# A9: undo of a batch operation.
Set-Content -Path (Join-Path $work 'x.txt') -Value 'keep me' -Encoding ASCII
$deleted = Invoke-Captured -File $nurt -Arguments 'cmd /C "del /q x.txt"' -Directory $work
$undo = Invoke-Captured -File $nurt -Arguments 'undo' -Directory $work
$restored = (Test-Path (Join-Path $work 'x.txt')) -and ((Get-Content (Join-Path $work 'x.txt') -Raw).Trim() -eq 'keep me')
Assert-Equal 'A9' '0 0 True' "$($deleted.Code) $($undo.Code) $restored" "del then nurt undo; undo: $($undo.Out) $($undo.Err)"

# A8: no process of cmd.exe since the start of the scenarios.
$startFile = Join-Path $ResultsDirectory 'start.txt'
if (Test-Path $startFile) {
    $start = [DateTime]::Parse((Get-Content $startFile -Raw).Trim()).ToLocalTime()
    $events = @(Get-WinEvent -FilterHashtable @{ LogName = 'Security'; Id = 4688; StartTime = $start } -ErrorAction SilentlyContinue)
    $cmd = @($events | Where-Object { $_.Properties[5].Value -match '\\cmd\.exe$' })
    if ($events.Count -eq 0) {
        Add-Result 'A8' FAIL 'no event 4688 at all: the audit of process creation is not effective'
    } elseif ($cmd.Count -eq 0) {
        Add-Result 'A8' PASS "$($events.Count) events 4688, none with the image cmd.exe"
    } else {
        Add-Result 'A8' FAIL "$($cmd.Count) events 4688 with cmd.exe: $(($cmd | Select-Object -First 3 | ForEach-Object { $_.Properties[8].Value }) -join ' | ')"
    }
} else {
    Add-Result 'A8' FAIL "start.txt of prepare.ps1 is missing in $ResultsDirectory"
}

Complete-Acceptance

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
