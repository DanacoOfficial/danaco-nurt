#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/linux/ps.sh
# Responsibility:   Clean-machine acceptance of the PowerShell interpreter on Linux (B1-B13).
# Dependencies:     bash, coreutils, python3, git (B7), sudo (B9)
# Author:           Danaco Official
# Version:          0.1.8, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Runs the scenarios B1 to B13 of the clean-machine criteria of the PowerShell
# interpreter (design W15, section 6.2) on a Debian 13 machine prepared by
# prepare.sh: pwsh is the link to nurt and neither PowerShell nor .NET is
# installed. B12 needs the administration modules of Windows and is skipped.
#
# Usage:
#
#   tests/acceptance/linux/ps.sh <results-dir>
#
# The corpus of B8 is crates/nurt-ps/tests/data/scripts of the repository that
# holds this script. Exit code 0 means that no scenario failed.

set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
# shellcheck source=tests/acceptance/linux/lib.sh
. "$here/lib.sh"
acceptance_begin ps "${1:?usage: ps.sh <results-dir>}"
work="$ACCEPTANCE_WORK"

# B1: a pipeline of objects ends as JSON.
mkdir -p "$work/b1"
printf 'a' > "$work/b1/one.txt"
printf 'abc' > "$work/b1/three.txt"
printf 'abcde' > "$work/b1/five.txt"
printf 'abcdefg' > "$work/b1/seven.txt"
: > "$work/b1/empty.txt"
run_captured 60 pwsh -NoProfile -Command "Get-ChildItem '$work/b1' -File | Where-Object Length -gt 0 | Sort-Object Length -Descending | Select-Object -First 3 Name,Length | ConvertTo-Json -Compress"
names="$(printf '%s' "$OUT" | python3 -c 'import json,sys; print(",".join("%s:%s" % (o["Name"], o["Length"]) for o in json.load(sys.stdin)))' 2>&1 || true)"
expect B1 "0 seven.txt:7,five.txt:5,three.txt:3" "$CODE $names" "pipeline to JSON"

# B2: a script file with parameters.
cat > "$work/args.ps1" <<'EOF'
param([string]$Name, [int]$Count)
"name=$Name count=$Count type=$($Count.GetType().Name)"
1..$Count | ForEach-Object { "$Name$_" }
EOF
run_captured 60 pwsh -File "$work/args.ps1" -Name x -Count 3
substitution_1=$(printf '%s' "$OUT" | paste -sd '|')
expect B2 "0|name=x count=3 type=Int32|x1|x2|x3" "$CODE|${substitution_1}" "param block"

# B3: exit codes of exit and of an unhandled throw.
run_captured 60 pwsh -Command "exit 7"
first="$CODE"
run_captured 60 pwsh -Command "throw 'x'"
expect B3 "7 1" "$first $CODE" "exit 7 and throw"

# B4: a module with a manifest and classes with inheritance.
mkdir -p "$work/b4/Greet"
cat > "$work/b4/Greet/Greet.psm1" <<'EOF'
function Get-Greeting {
    param([string]$Name)
    "Hello, $Name"
}
Export-ModuleMember -Function Get-Greeting
EOF
cat > "$work/b4/Greet/Greet.psd1" <<'EOF'
@{
    RootModule = 'Greet.psm1'
    ModuleVersion = '1.2.0'
    GUID = '6f1c1e9a-3b8e-4c55-9d0a-2a7c4e5b1f01'
    FunctionsToExport = @('Get-Greeting')
}
EOF
cat > "$work/b4/module-class.ps1" <<'EOF'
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
EOF
run_captured 60 pwsh -File "$work/b4/module-class.ps1"
substitution_2=$(printf '%s' "$OUT" | paste -sd '|')
expect B4 "0|Rex barks|Max makes a sound|Cat makes a sound|Hello, World|1.2.0" "$CODE|${substitution_2}" "module and classes"

# B5: emulated types of the base class library.
host_name="$(tr -d '\n' < /etc/hostname)"
run_captured 60 pwsh -Command "[System.IO.File]::ReadAllText('/etc/hostname').Trim(); [Math]::Round(2.5); [DateTime]::UtcNow.Year; [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes('a'))"
substitution_3=$(printf '%s' "$OUT" | paste -sd '|')
expect B5 "0|$host_name|2|$(date -u +%Y)|YQ==" "$CODE|${substitution_3}" "File, Math, DateTime, Convert"

# B6: a type outside the emulation.
run_captured 60 pwsh -Command "[System.Windows.Forms.Form]::new()"
if [ "$CODE" -eq 1 ] && printf '%s' "$ERR$OUT" | grep -q 'E_DOTNET_UNAVAILABLE' && printf '%s' "$ERR$OUT" | grep -q 'System.Windows.Forms.Form'; then
  pass B6 "E_DOTNET_UNAVAILABLE with the type name, exit 1"
else
  fail B6 "exit $CODE, output: $ERR$OUT"
fi

# B7: a native program and $LASTEXITCODE.
if command -v git > /dev/null; then
  # shellcheck disable=SC2016 # the variable belongs to PowerShell
  run_captured 60 pwsh -Command 'git --version; $LASTEXITCODE'
  substitution_4=$(printf '%s' "$OUT" | paste -sd '|')
  expect B7 "0|$(git --version)|0" "$CODE|${substitution_4}" "git and LASTEXITCODE"
else
  skip B7 "git is not installed"
fi

# B8: the corpus of scripts checked against PowerShell 7.5. The environment is
# the one of the test of the corpus (HOME=/home/user, NURT_TEST=value); the
# state of Nurt goes to a directory of its own, since /home/user does not exist.
# As in that test, a CR LF of the output is read as LF: the here-strings of a
# script with CR LF line ends keep the CR.
corpus="$repo/crates/nurt-ps/tests/data/scripts"
mkdir -p "$work/b8-state"
total=0
mismatched=()
for script in "$corpus"/*.ps1; do
  total=$((total + 1))
  (cd "$corpus" && env -i HOME=/home/user PATH=/usr/bin:/bin NURT_TEST=value NURT_STATE_DIR="$work/b8-state" \
    timeout 60 /usr/local/bin/pwsh -NoProfile -File "$script" 2> /dev/null | sed 's/\r$//' > "$work/b8.out") || true
  if ! cmp -s "$work/b8.out" "${script%.ps1}.expected"; then
    mismatched+=("$(basename "$script")")
  fi
done
if [ "${#mismatched[@]}" -eq 0 ]; then
  pass B8 "$total scripts equal to the output of PowerShell 7.5"
else
  fail B8 "${#mismatched[@]} of $total differ: ${mismatched[*]}"
fi

# B9: callers of pwsh.
printf '"called"\nexit 4\n' > "$work/caller.ps1"
run_captured 60 pwsh -command ". '$work/caller.ps1'"
actions="$CODE:$OUT"
# shellcheck disable=SC2016 # the expression belongs to PowerShell
printf '#!/usr/bin/env pwsh\n"shebang $($args.Count)"\nexit 5\n' > "$work/shebang.ps1"
chmod +x "$work/shebang.ps1"
run_captured 60 "$work/shebang.ps1" a b
shebang="$CODE:$OUT"
run_captured 60 sudo -n pwsh -File "$work/caller.ps1"
elevated="$CODE:$OUT"
expect B9 "4:called|5:shebang 2|4:called" "$actions|$shebang|$elevated" "dot-source command, shebang, sudo; the Docker SHELL form is not run (no container engine)"

# B10: no PowerShell of Microsoft on the machine.
pwsh_target="$(readlink -f "$(command -v pwsh)")"
nurt_target="$(readlink -f "$(command -v nurt)")"
if dpkg -s powershell > /dev/null 2>&1; then
  package=installed
else
  package=absent
fi
if ldd "$pwsh_target" 2> /dev/null | grep -q libcoreclr; then
  coreclr=linked
else
  coreclr=absent
fi
expect B10 "$nurt_target absent absent" "$pwsh_target $package $coreclr" "pwsh is nurt, no package, no CoreCLR"

# B11: undo of a change made by a script. The file lies in the work directory
# of the project (see acceptance_begin), not in /tmp: the journal does not
# cover /tmp, a tmpfs on Debian 13.
target="$work/x.txt"
printf 'keep me\n' > "$target"
run_captured 60 pwsh -Command "Remove-Item '$target'"
removed="$CODE"
[ -e "$target" ] && removed="$removed:still-there"
run_captured 60 nurt undo
undo="$CODE"
substitution_5=$(cat "$target" 2> /dev/null || true)
if [ -f "$target" ] && [ "${substitution_5}" = "keep me" ]; then
  restored=restored
else
  restored=missing
fi
expect B11 "0 0 restored" "$removed $undo $restored" "Remove-Item then nurt undo; undo output: $OUT $ERR"

# B12: the administration modules of Windows.
skip B12 "Get-ScheduledTask, Get-NetFirewallRule and Get-Disk exist on Windows only"

# B13: start time.
median="$(median_ms 20 pwsh -NoProfile -Command 1)"
if [ "$median" -le 40 ]; then
  pass B13 "median ${median} ms of 20 runs (limit 40 ms)"
else
  fail B13 "median ${median} ms of 20 runs (limit 40 ms)"
fi

acceptance_end

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
