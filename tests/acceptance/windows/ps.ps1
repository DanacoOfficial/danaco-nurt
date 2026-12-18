# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/windows/ps.ps1
# Responsibility:   Clean-machine acceptance of the PowerShell interpreter on Windows 11 (B1-B13).
# Dependencies:     Windows PowerShell 5.1, prepare.ps1, git (B7)
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Runs the scenarios B1 to B13 of the clean-machine criteria of the PowerShell
interpreter (design W15, section 6.2) on Windows 11.

.DESCRIPTION
The machine is prepared by prepare.ps1: PowerShell 7 is hidden and pwsh.exe
in PATH is the name of nurt. B9 runs the callers available on Windows (a
dot-sourced command and -File from another process); the shebang, sudo and
the SHELL of Docker belong to the Linux run.

.PARAMETER ResultsDirectory
Directory of ps.tsv.

.PARAMETER Corpus
Directory crates\nurt-ps\tests\data\scripts of the repository (B8).

.EXAMPLE
C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -File ps.ps1 -ResultsDirectory C:\praca\results -Corpus C:\praca\repo\crates\nurt-ps\tests\data\scripts
#>
param(
    [Parameter(Mandatory = $true)][string]$ResultsDirectory,
    [Parameter(Mandatory = $true)][string]$Corpus
)

. (Join-Path $PSScriptRoot 'common.ps1')
$work = Start-Acceptance -Name 'ps' -ResultsDirectory $ResultsDirectory
$pwsh = Resolve-Program 'pwsh.exe'
$nurt = Resolve-Program 'nurt.exe'

# B1: a pipeline of objects ends as JSON.
$b1 = Join-Path $work 'b1'
New-Item -ItemType Directory -Force -Path $b1 | Out-Null
foreach ($file in @(@('one.txt', 'a'), @('three.txt', 'abc'), @('five.txt', 'abcde'), @('seven.txt', 'abcdefg'), @('empty.txt', ''))) {
    [IO.File]::WriteAllText((Join-Path $b1 $file[0]), $file[1])
}
$run = Invoke-Captured -File $pwsh -Arguments "-NoProfile -Command `"Get-ChildItem '$b1' -File | Where-Object Length -gt 0 | Sort-Object Length -Descending | Select-Object -First 3 Name,Length | ConvertTo-Json -Compress`""
try {
    $names = (($run.Out | ConvertFrom-Json) | ForEach-Object { "$($_.Name):$($_.Length)" }) -join ','
} catch {
    $names = "not JSON: $($run.Out) $($run.Err)"
}
Assert-Equal 'B1' '0 seven.txt:7,five.txt:5,three.txt:3' "$($run.Code) $names" 'pipeline to JSON'

# B2: a script file with parameters.
Set-Content -Path (Join-Path $work 'args.ps1') -Encoding UTF8 -Value @'
param([string]$Name, [int]$Count)
"name=$Name count=$Count type=$($Count.GetType().Name)"
1..$Count | ForEach-Object { "$Name$_" }
'@
$run = Invoke-Captured -File $pwsh -Arguments "-File `"$work\args.ps1`" -Name x -Count 3"
Assert-Equal 'B2' '0|name=x count=3 type=Int32|x1|x2|x3' "$($run.Code)|$(Join-Lines $run.Out)" 'param block'

# B3: exit codes of exit and of an unhandled throw.
$first = Invoke-Captured -File $pwsh -Arguments '-Command "exit 7"'
$second = Invoke-Captured -File $pwsh -Arguments "-Command `"throw 'x'`""
Assert-Equal 'B3' '7 1' "$($first.Code) $($second.Code)" 'exit 7 and throw'

# B4: a module with a manifest and classes with inheritance.
$b4 = Join-Path $work 'b4'
New-Item -ItemType Directory -Force -Path (Join-Path $b4 'Greet') | Out-Null
Set-Content -Path (Join-Path $b4 'Greet\Greet.psm1') -Encoding UTF8 -Value @'
function Get-Greeting {
    param([string]$Name)
    "Hello, $Name"
}
Export-ModuleMember -Function Get-Greeting
'@
Set-Content -Path (Join-Path $b4 'Greet\Greet.psd1') -Encoding UTF8 -Value @'
@{
    RootModule = 'Greet.psm1'
    ModuleVersion = '1.2.0'
    GUID = '6f1c1e9a-3b8e-4c55-9d0a-2a7c4e5b1f01'
    FunctionsToExport = @('Get-Greeting')
}
'@
Set-Content -Path (Join-Path $b4 'module-class.ps1') -Encoding UTF8 -Value @'
Import-Module (Join-Path $PSScriptRoot 'Greet/Greet.psd1')
class Animal {
    [string]$Name
    Animal([string]$name) { $this.Name = $name }
    [string] Speak() { return "$($this.Name) makes a sound" }
}
class Dog : Animal {
    Dog([string]$name) : base($name) {}
    [string] Speak() { return "$($this.Name) barks" }
}
[Dog]::new('Rex').Speak()
([Animal][Dog]::new('Max')).Speak()
[Animal]::new('Cat').Speak()
Get-Greeting -Name 'World'
(Get-Module Greet).Version.ToString()
'@
$run = Invoke-Captured -File $pwsh -Arguments "-File `"$b4\module-class.ps1`""
Assert-Equal 'B4' '0|Rex barks|Max makes a sound|Cat makes a sound|Hello, World|1.2.0' "$($run.Code)|$(Join-Lines $run.Out)" "module and classes; stderr: $($run.Err)"

# B5: emulated types of the base class library.
$text = Join-Path $work 'host.txt'
[IO.File]::WriteAllText($text, 'host')
$run = Invoke-Captured -File $pwsh -Arguments "-Command `"[System.IO.File]::ReadAllText('$text'); [Math]::Round(2.5); [DateTime]::UtcNow.Year; [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes('a'))`""
Assert-Equal 'B5' "0|host|2|$((Get-Date).ToUniversalTime().Year)|YQ==" "$($run.Code)|$(Join-Lines $run.Out)" 'File, Math, DateTime, Convert'

# B6: a type outside the emulation.
$run = Invoke-Captured -File $pwsh -Arguments '-Command "[System.Windows.Forms.Form]::new()"'
$all = "$($run.Out) $($run.Err)"
if ($run.Code -eq 1 -and $all -match 'E_DOTNET_UNAVAILABLE' -and $all -match 'System\.Windows\.Forms\.Form') {
    Add-Result 'B6' PASS 'E_DOTNET_UNAVAILABLE with the type name, exit 1'
} else {
    Add-Result 'B6' FAIL "exit $($run.Code), output: $all"
}

# B7: a native program and $LASTEXITCODE.
$git = Resolve-Program 'git.exe'
if ($git) {
    $version = (& $git --version)
    $run = Invoke-Captured -File $pwsh -Arguments '-Command "git --version; $LASTEXITCODE"'
    Assert-Equal 'B7' "0|$version|0" "$($run.Code)|$(Join-Lines $run.Out)" 'git and LASTEXITCODE'
} else {
    Add-Result 'B7' SKIP 'git is not installed'
}

# B8: the corpus of scripts checked against PowerShell 7.5.
$total = 0
$mismatched = New-Object System.Collections.Generic.List[string]
$saved = @{ HOME = $env:HOME; NURT_TEST = $env:NURT_TEST }
$env:HOME = '/home/user'
$env:NURT_TEST = 'value'
foreach ($script in Get-ChildItem -Path $Corpus -Filter *.ps1 | Sort-Object Name) {
    $total++
    $run = Invoke-Captured -File $pwsh -Arguments "-NoProfile -File `"$($script.FullName)`"" -Seconds 60 -Directory $Corpus
    $expectedFile = $script.FullName -replace '\.ps1$', '.windows.expected'
    if (-not (Test-Path $expectedFile)) { $expectedFile = $script.FullName -replace '\.ps1$', '.expected' }
    $expected = ([IO.File]::ReadAllText($expectedFile) -replace "`r`n", "`n").TrimEnd()
    $actual = ($run.Out -replace "`r`n", "`n").TrimEnd()
    if ($actual -cne $expected) { $mismatched.Add($script.Name) }
}
$env:HOME = $saved.HOME
$env:NURT_TEST = $saved.NURT_TEST
if ($mismatched.Count -eq 0) {
    Add-Result 'B8' PASS "$total scripts equal to the output of PowerShell 7.5"
} else {
    Add-Result 'B8' FAIL "$($mismatched.Count) of $total differ: $($mismatched -join ' ')"
}

# B9: callers of pwsh.
Set-Content -Path (Join-Path $work 'caller.ps1') -Encoding UTF8 -Value "'called'`r`nexit 4"
$dot = Invoke-Captured -File $pwsh -Arguments "-command `". '$work\caller.ps1'`""
$file = Invoke-Captured -File $pwsh -Arguments "-File `"$work\caller.ps1`""
$powershell = Invoke-Captured -File (Resolve-Program 'powershell.exe') -Arguments "-NoProfile -File `"$work\caller.ps1`""
Assert-Equal 'B9' '4:called|4:called|4:called' "$($dot.Code):$($dot.Out)|$($file.Code):$($file.Out)|$($powershell.Code):$($powershell.Out)" 'dot-source command, -File, the name powershell.exe in PATH'

# B10: no PowerShell 7 and no .NET 8 used.
$nurtDirectory = Split-Path $nurt -Parent
$pwshDirectory = Split-Path $pwsh -Parent
$installed = @(Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -match '^PowerShell 7' -and (Test-Path ($_.InstallLocation + '')) })
$process = Start-Process -FilePath $pwsh -ArgumentList '-NoProfile', '-Command', 'Start-Sleep -Milliseconds 1500' -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 700
$modules = @($process.Modules | Where-Object { $_.ModuleName -match '^(coreclr|hostfxr|clrjit)\.dll$' } | ForEach-Object { $_.ModuleName })
$process.WaitForExit()
Assert-Equal 'B10' "$nurtDirectory 0 " "$pwshDirectory $($installed.Count) $($modules -join ',')" 'pwsh.exe is in the folder of nurt, no visible PowerShell 7, no CoreCLR in the process'

# B11: undo of a change made by a script.
$target = Join-Path $work 'x.txt'
Set-Content -Path $target -Value 'keep me' -Encoding ASCII
$removed = Invoke-Captured -File $pwsh -Arguments "-Command `"Remove-Item '$target'`""
$undo = Invoke-Captured -File $nurt -Arguments 'undo'
$restored = (Test-Path $target) -and ((Get-Content $target -Raw).Trim() -eq 'keep me')
Assert-Equal 'B11' '0 0 True' "$($removed.Code) $($undo.Code) $restored" "Remove-Item then nurt undo; undo: $($undo.Out) $($undo.Err)"

# B12: the administration modules of Windows.
$run = Invoke-Captured -File $pwsh -Arguments '-Command "Get-ScheduledTask | Select-Object -First 1 TaskName,TaskPath,State | ConvertTo-Json -Compress; Get-NetFirewallRule | Select-Object -First 1 Name,DisplayName,Enabled,Direction | ConvertTo-Json -Compress; Get-Disk | Select-Object -First 1 Number,FriendlyName,Size | ConvertTo-Json -Compress"' -Seconds 180
$shapes = @()
foreach ($line in ($run.Out -split "`r?`n" | Where-Object { $_ })) {
    try { $shapes += ((($line | ConvertFrom-Json).PSObject.Properties.Name) -join ',') } catch { $shapes += "not JSON: $line" }
}
Assert-Equal 'B12' '0|TaskName,TaskPath,State|Name,DisplayName,Enabled,Direction|Number,FriendlyName,Size' "$($run.Code)|$($shapes -join '|')" "ScheduledTask, NetFirewallRule, Disk; stderr: $($run.Err)"

# B13: start time.
$median = Measure-MedianMilliseconds -Count 20 -File $pwsh -Arguments '-NoProfile -Command 1'
if ($median -le 40) {
    Add-Result 'B13' PASS "median $median ms of 20 runs (limit 40 ms)"
} else {
    Add-Result 'B13' FAIL "median $median ms of 20 runs (limit 40 ms)"
}

Complete-Acceptance

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
