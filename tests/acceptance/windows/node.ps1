# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/windows/node.ps1
# Responsibility:   Clean-machine acceptance of the Node.js host on Windows 11 (C1-C18).
# Dependencies:     Windows PowerShell 5.1, prepare.ps1, curl.exe, network access to the npm registry
# Author:           Danaco Official
# Version:          0.1.7, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Runs the scenarios C1 to C18 of the clean-machine criteria of the Node.js
host (design W16, section 6.2) on Windows 11.

.DESCRIPTION
The machine is prepared by prepare.ps1: Node.js is hidden and node.exe,
npm.exe and npx.exe in PATH are names of nurt. C14 runs the callers
available on Windows (Python and cmd); the shebang belongs to the Linux run.

.PARAMETER ResultsDirectory
Directory of node.tsv.

.PARAMETER BaselineSize
Size in bytes of nurt.exe of 0.1.5 for C18; C18 is skipped without it.

.EXAMPLE
C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -File node.ps1 -ResultsDirectory C:\praca\results
#>
param(
    [Parameter(Mandatory = $true)][string]$ResultsDirectory,
    [long]$BaselineSize = 0
)

. (Join-Path $PSScriptRoot 'common.ps1')
$work = Start-Acceptance -Name 'node' -ResultsDirectory $ResultsDirectory
$node = Resolve-Program 'node.exe'
$npm = Resolve-Program 'npm.exe'
$npx = Resolve-Program 'npx.exe'
$nurt = Resolve-Program 'nurt.exe'
$python = Resolve-Program 'python.exe'

function Write-Text([string]$Path, [string]$Text) {
    New-Item -ItemType Directory -Force -Path (Split-Path $Path -Parent) | Out-Null
    [IO.File]::WriteAllText($Path, $Text)
}

# C1: a script file.
Write-Text "$work\hello.js" "console.log(process.version, process.argv.length)`n"
$run = Invoke-Captured -File $node -Arguments "`"$work\hello.js`""
if ($run.Code -eq 0 -and $run.Out -match '^v\d+\.\d+\.\d+ 2$') {
    Add-Result 'C1' PASS $run.Out
} else {
    Add-Result 'C1' FAIL "exit $($run.Code), output: $($run.Out) $($run.Err)"
}

# C2: -e and -p.
$first = Invoke-Captured -File $node -Arguments '-e "console.log(1+1)"'
$second = Invoke-Captured -File $node -Arguments '-p "[1,2,3].map(x=>x*2).join()"'
Assert-Equal 'C2' '0:2|0:2,4,6' "$($first.Code):$($first.Out)|$($second.Code):$($second.Out)" '-e and -p'

# C3: an ES module with a relative import and top-level await.
Write-Text "$work\lib.mjs" "export const x = 42;`n"
Write-Text "$work\m.mjs" "import fs from 'node:fs';`nimport {x} from './lib.mjs';`nconsole.log(typeof fs.readFileSync, await Promise.resolve(x));`n"
$run = Invoke-Captured -File $node -Arguments "`"$work\m.mjs`""
Assert-Equal 'C3' '0:function 42' "$($run.Code):$($run.Out)" 'ESM'

# C4: the conditions import and require of the exports of a package.
Write-Text "$work\c4\node_modules\pkg\package.json" '{"name":"pkg","version":"1.0.0","exports":{".":{"import":"./esm.mjs","require":"./cjs.cjs"}}}'
Write-Text "$work\c4\node_modules\pkg\esm.mjs" "export default 'esm';`n"
Write-Text "$work\c4\node_modules\pkg\cjs.cjs" "module.exports = 'cjs';`n"
Write-Text "$work\c4\r.cjs" "console.log(require('pkg'));`n"
Write-Text "$work\c4\i.mjs" "import v from 'pkg';`nconsole.log(v);`n"
$required = Invoke-Captured -File $node -Arguments "`"$work\c4\r.cjs`""
$imported = Invoke-Captured -File $node -Arguments "`"$work\c4\i.mjs`""
Assert-Equal 'C4' '0:cjs|0:esm' "$($required.Code):$($required.Out)|$($imported.Code):$($imported.Out)" 'exports conditions'

# C5: exit codes and the error on standard error.
$first = Invoke-Captured -File $node -Arguments '-e "process.exit(7)"'
$second = Invoke-Captured -File $node -Arguments "-e `"throw new Error('x')`""
if ($first.Code -eq 7 -and $second.Code -eq 1 -and $second.Err -match 'Error: x' -and -not $second.Out) {
    Add-Result 'C5' PASS 'codes 7 and 1, error on standard error'
} else {
    Add-Result 'C5' FAIL "codes $($first.Code) and $($second.Code), stdout [$($second.Out)], stderr [$($second.Err)]"
}

# C6: child_process.execSync through the shell (cmd of Nurt).
$run = Invoke-Captured -File $node -Arguments "-e `"console.log(require('child_process').execSync('echo ok').toString().trim())`""
Assert-Equal 'C6' '0:ok' "$($run.Code):$($run.Out)" "execSync; stderr: $($run.Err)"

# C7: an HTTP server answers curl.
Write-Text "$work\server.js" "require('http').createServer((q, s) => { s.end('hello from nurt'); setTimeout(() => process.exit(0), 50); }).listen(18080, '127.0.0.1');`n"
$server = Start-Process -FilePath $node -ArgumentList "`"$work\server.js`"" -PassThru -WindowStyle Hidden
$answer = ''
for ($i = 0; $i -lt 50 -and -not $answer; $i++) {
    $answer = (& curl.exe -fsS http://127.0.0.1:18080/ 2> $null)
    if (-not $answer) { Start-Sleep -Milliseconds 200 }
}
$server.WaitForExit(10000) | Out-Null
Assert-Equal 'C7' 'hello from nurt:0' "$answer:$($server.ExitCode)" 'http.createServer and curl'

# C8: npm install of a package of the registry.
$proj = Join-Path $work 'proj'
Write-Text "$proj\package.json" '{"name":"proj","version":"1.0.0","scripts":{"build":"echo a && echo b"}}'
$install = Invoke-Captured -File $npm -Arguments 'install express' -Seconds 600 -Directory $proj
$load = Invoke-Captured -File $node -Arguments "-e `"require('express'); console.log('loaded')`"" -Directory $proj
if ($install.Code -eq 0 -and (Test-Path "$proj\package-lock.json") -and $load.Out -eq 'loaded') {
    Add-Result 'C8' PASS 'express installed, package-lock.json written'
} else {
    Add-Result 'C8' FAIL "install $($install.Code), load $($load.Code): $($install.Err) $($load.Err)"
}

# C9: npm ci from the lockfile.
Remove-Item -Recurse -Force "$proj\node_modules" -ErrorAction SilentlyContinue
$run = Invoke-Captured -File $npm -Arguments 'ci' -Seconds 600 -Directory $proj
if ($run.Code -eq 0 -and (Test-Path "$proj\node_modules\express\package.json")) {
    Add-Result 'C9' PASS 'node_modules restored from package-lock.json'
} else {
    Add-Result 'C9' FAIL "exit $($run.Code): $($run.Err)"
}

# C10: npm run of a script with && through the cmd of Nurt.
$run = Invoke-Captured -File $npm -Arguments 'run --silent build' -Directory $proj
Assert-Equal 'C10' '0|a|b' "$($run.Code)|$(Join-Lines $run.Out)" "npm run build; stderr: $($run.Err)"

# C11: npx of a package written in JavaScript.
$run = Invoke-Captured -File $npx -Arguments '--yes cowsay hello' -Seconds 600 -Directory $work
if ($run.Code -eq 0 -and $run.Out -match '< hello >') {
    Add-Result 'C11' PASS 'cowsay printed the message'
} else {
    Add-Result 'C11' FAIL "exit $($run.Code): $($run.Out) $($run.Err)"
}

# C12: tools of a model project.
$tools = Join-Path $work 'tools'
Write-Text "$tools\package.json" '{"name":"tools","version":"1.0.0","type":"module"}'
Write-Text "$tools\x.js" "const a = 1;`nexport default a;`n"
Write-Text "$tools\eslint.config.js" "export default [{ files: ['**/*.js'], rules: { 'no-unused-vars': 'error' } }];`n"
Write-Text "$tools\index.html" "<!doctype html><script type=`"module`" src=`"/src/main.js`"></script>`n"
Write-Text "$tools\src\main.js" "document.body.textContent = 'built';`n"
$install = Invoke-Captured -File $npm -Arguments 'install --no-audit --no-fund prettier eslint typescript vite' -Seconds 900 -Directory $tools
if ($install.Code -ne 0) {
    Add-Result 'C12' FAIL "npm install of the tools failed, exit $($install.Code): $($install.Err)"
} else {
    $report = @()
    $status = 'PASS'
    foreach ($tool in @('prettier --check x.js', 'eslint x.js', 'tsc --version', 'vite build')) {
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $run = Invoke-Captured -File $npx -Arguments "--no-install $tool" -Seconds 900 -Directory $tools
        $watch.Stop()
        $report += "$(($tool -split ' ')[0])=$($run.Code)/$([int]$watch.Elapsed.TotalMilliseconds)ms"
        if ($run.Code -ne 0) { $status = 'FAIL' }
    }
    if (Test-Path "$tools\dist\index.html") { $report += 'dist=yes' } else { $report += 'dist=no'; $status = 'FAIL' }
    Add-Result 'C12' $status "exit/time: $($report -join ' '); the time of Node is not measured on a machine without Node"
}

# C13: no Node.js on the machine.
$nurtDirectory = Split-Path $nurt -Parent
$process = Start-Process -FilePath $node -ArgumentList '-e', '"setTimeout(()=>{},1500)"' -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 700
$modules = @($process.Modules | Where-Object { $_.ModuleName -match '^(libnode|v8|node)\.dll$' } | ForEach-Object { $_.ModuleName })
$process.WaitForExit()
Assert-Equal 'C13' "$nurtDirectory " "$(Split-Path $node -Parent) $($modules -join ',')" 'node.exe is in the folder of nurt, no libnode or v8 in the process'

# C14: callers of node.
if ($python) {
    $fromPython = Invoke-Captured -File $python -Arguments '-c "import subprocess,sys; sys.exit(subprocess.run([''node'',''-e'',''process.exit(6)'']).returncode)"'
    $pythonCode = $fromPython.Code
} else {
    $pythonCode = 'no-python'
}
$fromCmd = Invoke-Captured -File $nurt -Arguments 'cmd /C "node -e process.exit(3)"'
Assert-Equal 'C14' '6|3' "$pythonCode|$($fromCmd.Code)" 'Python subprocess and cmd; husky and lint-staged are not run'

# C15: npm.cmd through cmd.
$run = Invoke-Captured -File $nurt -Arguments 'cmd /C "npm run --silent build"' -Directory $proj
Assert-Equal 'C15' '0|a|b' "$($run.Code)|$(Join-Lines $run.Out)" "cmd /c npm run build; stderr: $($run.Err)"

# C16: undo of npm install.
$before = [IO.File]::ReadAllText("$proj\package.json")
$install = Invoke-Captured -File $npm -Arguments 'install lodash' -Seconds 600 -Directory $proj
$undo = Invoke-Captured -File $nurt -Arguments 'undo' -Directory $proj
$lodash = if (Test-Path "$proj\node_modules\lodash") { 'present' } else { 'removed' }
$manifest = if ([IO.File]::ReadAllText("$proj\package.json") -ceq $before) { 'restored' } else { 'changed' }
Assert-Equal 'C16' '0 0 removed restored' "$($install.Code) $($undo.Code) $lodash $manifest" "npm install lodash then nurt undo; undo: $($undo.Out) $($undo.Err)"

# C17: start time.
$median = Measure-MedianMilliseconds -Count 50 -File $node -Arguments '-e 1'
if ($median -le 15) {
    Add-Result 'C17' PASS "median $median ms of 50 runs (limit 15 ms)"
} else {
    Add-Result 'C17' FAIL "median $median ms of 50 runs (limit 15 ms)"
}

# C18: size of the executable.
$size = (Get-Item $nurt).Length
if ($BaselineSize -le 0) {
    Add-Result 'C18' SKIP "nurt.exe is $size bytes; the size of 0.1.5 is not given"
} elseif ($size - $BaselineSize -le 12MB) {
    Add-Result 'C18' PASS "nurt.exe is $size bytes, $($size - $BaselineSize) bytes more than 0.1.5 (limit 12 MiB)"
} else {
    Add-Result 'C18' FAIL "nurt.exe is $size bytes, $($size - $BaselineSize) bytes more than 0.1.5 (limit 12 MiB)"
}

Complete-Acceptance

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
