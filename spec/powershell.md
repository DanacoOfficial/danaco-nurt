<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/powershell.md -->
<!-- Responsibility:   Specifies the compatibility of the PowerShell interpreter with PowerShell 7.5. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# PowerShell compatibility

The interpreter of the `pwsh` personality executes PowerShell 7.5 scripts
without a PowerShell installation and without the .NET runtime. This document
defines the language, the objects, the commands, the modules and the process
interface the interpreter provides, and the corpus against which the
compatibility is measured. A behaviour that this document does not list is
the behaviour of PowerShell 7.5 on the same operating system.

## Identification

| Element | Value |
|---|---|
| `$PSVersionTable.PSVersion` | `7.5.0`; the constant is kept in one source file and changes only with a list of changed behaviours |
| `$PSVersionTable.PSEdition` | `Core` |
| `$PSVersionTable.Platform` | `Win32NT` on Windows, `Unix` on Linux and macOS |
| `$PSVersionTable.OS` | description of the operating system reported by the host layer |
| `$PSVersionTable.Nurt` | `Danaco Nurt 0.1.6 (PowerShell 7.5 compatible)` |
| `$PSVersionTable.PSCompatibleVersions` | `1.0`, `2.0`, `3.0`, `4.0`, `5.0`, `5.1`, `6.0`, `7.0`, `7.5` |
| `$IsWindows`, `$IsLinux`, `$IsMacOS` | exactly one is `$true` |
| `$IsCoreCLR` | `$true` |
| `$PSHOME` | `<directory of the executable>/share/powershell` |

The command `pwsh -Version` prints `PowerShell 7.5.0` and exits with code 0.

## Language

The parser is written in Rust from the documented behaviour of PowerShell. The
names of the nodes of the syntax tree are the names of the classes in
`System.Management.Automation.Language`, so that a tree can be compared with
the tree PowerShell builds for the same text.

| Area | Elements |
|---|---|
| Variables and scopes | `$global:`, `$script:`, `$local:`, `$private:`, `$using:`; automatic variables (`$_`, `$PSItem`, `$args`, `$input`, `$?`, `$LASTEXITCODE`, `$PSScriptRoot`, `$PSCommandPath`, `$MyInvocation`, `$PSBoundParameters`, `$PSCmdlet`, `$PSVersionTable`, `$Error`, `$matches`, `$env:`, `$HOME`, `$PWD`, `$PID`, `$Host`, `$ExecutionContext`); preference variables (`$ErrorActionPreference`, `$ProgressPreference`, `$VerbosePreference`, `$WarningPreference`, `$InformationPreference`, `$ConfirmPreference`, `$WhatIfPreference`, `$OutputEncoding`, `$PSNativeCommandArgumentPassing`); read-only and constant variables; `Set-StrictMode -Version 1`, `2`, `3` and `Latest` |
| Literals | single-quoted and double-quoted strings with expansion of `$name`, `${name with spaces}` and `$(expression)`; escapes `` `n ``, `` `t ``, `` `0 ``, `` `a ``, `` `e ``, `` `u{1F600} ``; here-strings; numbers `0x1F`, `0b101`, `1e3`, with the suffixes `kb mb gb tb pb`, `d`, `l`, `u`, `ul`, `y`, `s`, `uy`, `us`; arrays `@()`, `1,2,3`, `,$x`; hashtables `@{}` and `[ordered]@{}`; `[pscustomobject]@{}` |
| Arithmetic | `+ - * / % ++ --`; promotion from `int` through `long` to `double` on overflow; `/` returns `int` only when the result is integral; banker's rounding in `[math]::Round`; `+` and `*` on strings and arrays |
| Comparison | `-eq -ne -gt -ge -lt -le -like -notlike -match -notmatch -replace -split -join -contains -notcontains -in -notin -is -isnot -as` with the `i` and `c` variants; a collection on the left filters; `$matches` |
| Logic and bits | `-and -or -xor -not !`, `-band -bor -bxor -bnot -shl -shr` |
| Special operators | `-f` with .NET composite formats (`{0:N2}`, `{0:yyyy-MM-dd}`, `{0,10}`), `..`, `?:`, `??`, `??=`, `?.`, `?[]`, `&&`, `\|\|`, `&`, `.`, `::`, splatting `@`, casts `[type]`, `[ref]` |
| Redirection | `> >> 2> 2>> 3> 4> 5> 6> *> >&1 2>&1 *>&1`; `<` is rejected with the message of PowerShell |
| Flow | `if`, `switch` (`-Regex -Wildcard -Exact -CaseSensitive -File`, `default`), `for`, `foreach`, `while`, `do while`, `do until`, labelled `break` and `continue`, `return`, `exit`, `throw`, `trap`, `try`, `catch [Type]`, `finally` |
| Functions | `function`, `filter`, `param()` with types and defaults, `[switch]`, `[Parameter()]` with all its properties, `[Alias()]`, the validation attributes (`ValidateSet`, `ValidateRange`, `ValidatePattern`, `ValidateScript`, `ValidateNotNull`, `ValidateNotNullOrEmpty`, `ValidateCount`, `ValidateLength`, `ArgumentCompleter`), `[CmdletBinding()]` with `SupportsShouldProcess`, `ConfirmImpact` and `DefaultParameterSetName`, `[OutputType()]`, `begin`, `process`, `end`, `clean`, `dynamicparam` of simple form, the common parameters, `$PSCmdlet.ShouldProcess()`, `ShouldContinue`, `ThrowTerminatingError`, `Write-Progress` |
| Classes and enums | `class` with typed properties, defaults, methods, constructors with `: base()` and `: this()`, `static`, `hidden`, inheritance and the interfaces `IComparable`, `IEquatable`, `IDisposable`; `enum` with `[Flags()]` and a base type; `using namespace`, `using module`; `using assembly` fails for an assembly that is not emulated |
| Scripts | `#requires -Version`, `-Modules`, `-PSEdition`, `-RunAsAdministrator`; the interpreter line `#!/usr/bin/env pwsh`; comment-based help; `param()` at the script level; `$MyInvocation.MyCommand.Path` |
| Jobs | `Start-Job` (a child process of the interpreter), `Start-ThreadJob`, `ForEach-Object -Parallel -ThrottleLimit`, `Receive-Job`, `Wait-Job`, `Get-Job`, `Remove-Job`, `[runspacefactory]::CreateRunspace`, `[powershell]::Create` with `AddScript` and `Invoke` |

## .NET types

Scripts see a subset of the .NET Base Class Library, emulated in Rust under
the .NET names. A type or a member outside the subset raises the terminating
error `E_DOTNET_UNAVAILABLE`, which names the type or the member. `Add-Type` with C#
source code or an assembly, Windows Forms, WPF and COM classes beyond the
emulated ones run in a helper process on the .NET of the system: an installed
.NET SDK or, on Windows, .NET Framework 4. The interpreter starts the process at
the first use and forwards the calls, properties and events to it. The subset is
chosen by the usage statistics of the corpus (`tools/ps-usage/scan.ps1`): at
least 95 percent of the type references of layer T3 resolve without that error.
The interface `TypeProvider` of the runtime allows a second provider, for
example a bridge to an installed .NET runtime, without a change of the language
layer.

## Native programs

| Element | Behaviour |
|---|---|
| Lookup | the directories of `$env:PATH`; the extensions of `$env:PATHEXT` on Windows; a program in the current directory needs the prefix `./` |
| Arguments | `$PSNativeCommandArgumentPassing` is `Standard` on Linux and macOS and `Windows` on Windows; with `Windows`, the arguments for `.bat`, `.cmd`, `.js`, `.vbs`, `.wsf`, `cmd.exe`, `cscript.exe`, `wscript.exe` and `msiexec.exe` are passed literally; `--%` stops the parsing |
| Output | standard output is split into lines and written to the success stream as strings; standard error becomes error records only with `2>&1`; redirection to a file and a pipe to another program carry the bytes unchanged |
| Exit code | `$LASTEXITCODE` holds the code; `$?` is `$true` when the code is 0; `$PSNativeCommandUseErrorActionPreference` turns a non-zero code into an error |
| Encoding | `[Console]::OutputEncoding` and `$OutputEncoding` are UTF-8 without a byte order mark on every system; `Out-File` and `Set-Content` write `utf8NoBOM` |
| Scripts as programs | `./script.ps1` runs the script in a new scope |

## Streams, errors and exit codes

| Event | Result |
|---|---|
| Terminating error (`throw`, a syntax error, an exception of an emulated type) | ends the statement; in `try` it reaches `catch`; otherwise it is written in the concise view and, with `-File` or `-Command`, the process ends with code 1 |
| Non-terminating error (`Write-Error`, `WriteError` of a cmdlet) | is added to `$Error`, written to stream 2, and the execution continues; `-ErrorAction Stop` makes it terminating |
| `exit N` | with `-File`, the process ends with code N |
| `-Command` | code 0 when `$?` of the last statement is `$true`, code 1 otherwise; the value of `$LASTEXITCODE` becomes the code only after an explicit `exit` or when the last statement is a native program |
| Unsupported feature | a terminating error with a Nurt code (below); the message names the type or the file and states an alternative |

There are six streams (success, error, warning, verbose, debug, information)
and the progress stream. The preference variables and the common parameters
select what each stream does.

## Modules

| Element | Behaviour |
|---|---|
| Search path | `$env:PSModulePath`, separated by `;` on Windows and `:` elsewhere; the default has the user directory (`~/.local/share/powershell/Modules` on Linux and macOS, `Documents\PowerShell\Modules` on Windows), the shared directory (`/usr/local/share/powershell/Modules`, `C:\Program Files\PowerShell\Modules`) and `$PSHOME/Modules`, which holds the modules built into Nurt |
| Layout | `<Name>/<Version>/<Name>.psd1` and `<Name>/<Name>.psd1`, `<Name>/<Name>.psm1`; the newest version is chosen, as `Import-Module` chooses it |
| `Import-Module` | name, path to a `.psd1` or `.psm1` file, or directory; `-Force -Prefix -Function -Cmdlet -Variable -Alias -PassThru -Global -MinimumVersion -MaximumVersion -RequiredVersion -DisableNameChecking` |
| Manifest | a data file `.psd1` holding one hashtable; keys `RootModule ModuleVersion GUID Author CompanyName Copyright Description PowerShellVersion CompatiblePSEditions RequiredModules NestedModules ScriptsToProcess TypesToProcess FormatsToProcess FunctionsToExport CmdletsToExport VariablesToExport AliasesToExport FileList PrivateData`; only literals are allowed (strings, numbers, `$true`, `$false`, `$null`, arrays, hashtables); other expressions are errors, as in `Test-ModuleManifest` |
| Script module | a `.psm1` runs in the scope of the module; `Export-ModuleMember` selects the exports; without it and without a manifest every function is exported |
| Scope | private functions are invisible after the import; `$script:` variables belong to the module; `$PSScriptRoot` is the directory of the module |
| Commands | `Get-Module -ListAvailable`, `Remove-Module`, `Get-Command -Module`, `using module`, `#requires -Modules` |
| Gallery | `Find-Module`, `Install-Module` and `Save-Module` use the PowerShell Gallery API version 2 (`https://www.powershellgallery.com/api/v2/`); a package is a `.nupkg` archive extracted into a module directory |
| Binary modules | a module with a `.dll` root or nested module fails with `E_BINARY_MODULE` |
| Built into Nurt | `Microsoft.PowerShell.Management`, `Microsoft.PowerShell.Utility`, `Microsoft.PowerShell.Security` (a subset), `Microsoft.PowerShell.Host`, `Microsoft.PowerShell.Diagnostics`, `Microsoft.PowerShell.Archive`, `Microsoft.PowerShell.LocalAccounts`, `PSReadLine` (options objects without effect), `ThreadJob`, `CimCmdlets` (Windows) and the administration modules |

## Execution policy and privileges

`Get-ExecutionPolicy` returns `Bypass` on every system. `Set-ExecutionPolicy`
is accepted and has no effect; `-ExecutionPolicy` on the command line is
accepted and ignored. A script runs with the privileges of the account.
`Start-Process -Verb RunAs` uses the privilege mechanism of Nurt.

## Command line

| Option | Value | Effect |
|---|---|---|
| `-Command`, `-c` | text or `-` | runs the text; the rest of the line is joined with spaces; `-` reads standard input |
| `-File`, `-f` | path and arguments | runs the script and binds the arguments to its `param()`; without `-File`, the first argument that is not an option is the script path |
| `-EncodedCommand`, `-e`, `-ec` | Base64 of UTF-16LE text | decodes and runs |
| `-NoProfile`, `-NoLogo`, `-NonInteractive`, `-NoExit` | none | as in `pwsh`; the profile is read only by an interactive session without `-NoProfile` |
| `-ExecutionPolicy`, `-ep` | policy | accepted and ignored |
| `-WorkingDirectory`, `-wd` | path | sets the working directory |
| `-InputFormat`, `-OutputFormat` | `Text`, `XML` | `XML` reads and writes CLIXML |
| `-Version`, `-v` | none | prints `PowerShell 7.5.0` |
| `-Interactive`, `-STA`, `-MTA`, `-ConfigurationName`, `-SettingsFile`, `-WindowStyle`, `-CustomPipeName` | value | accepted; an option without an effect writes a warning to stream 3 |
| `-SSHServerMode`, `-ServerMode` | none | serves the PowerShell remoting protocol on standard input and output |
| `-?` | none | prints the help text of `pwsh` |

The profile is `~/.config/powershell/Microsoft.PowerShell_profile.ps1` on Linux
and macOS and `Documents\PowerShell\Microsoft.PowerShell_profile.ps1` on
Windows. Exit codes: 0 success; 1 a terminating error, or `$?` is `$false` for
the last statement of `-Command`; N after `exit N`; 64 an invalid option.

## Output and formatting

1. `Out-Default` formats the objects of the default types with views:
   `FileInfo` and `DirectoryInfo` (`Mode LastWriteTime Length Name`),
   `Process`, `ServiceController`, `PSCustomObject`, `Hashtable` (`Name Value`),
   `DateTime` and `TimeSpan`.
2. Objects of up to four properties are written as a table, objects of five or
   more as a list, when no view applies.
3. The width is the value of `COLUMNS`, the width of the terminal, or 120
   characters when the output is not a terminal.
4. `Format-Table` (`-AutoSize -Wrap -Property -GroupBy -HideTableHeaders`),
   `Format-List`, `Format-Wide`, `Format-Custom` (a subset) and `Out-String`
   (`-Stream -Width`) are provided.
5. ANSI sequences of `$PSStyle` are written only to a terminal.

## Nurt error codes

Each code is carried by a terminating error whose message names the cause.

| Code | Raised when |
|---|---|
| `E_DOTNET_UNAVAILABLE` | a script uses a .NET type or member that is neither emulated nor available from the .NET of the system |
| `E_BINARY_MODULE` | a module has a `.dll` as root module or nested module |
| `E_ADD_TYPE_UNSUPPORTED` | `Add-Type` receives source code and the system has no C# compiler |
| `E_PSRP_UNSUPPORTED` | a cmdlet of CIM or Hyper-V names a remote computer, which only `Invoke-Command` reaches |
| `E_PLATFORM` | a command or member exists only on another operating system |
| `E_NOT_IMPLEMENTED` | a cmdlet is declared, but its native Nurt command is not available |
| `E_COM_UNSUPPORTED` | `New-Object -ComObject` names a class that is neither emulated nor registered in the system, or a script calls a member that an emulated class does not have |

## Exclusions

| Element | Reason |
|---|---|
| Windows PowerShell 5.1 as a separate product | it stays a component of Windows; the name `powershell` selects the PowerShell 7 mode |
| Binary modules (`.dll`) | need the .NET runtime (`E_BINARY_MODULE`) |
| `Add-Type` with F# or Visual Basic | only C# is compiled |
| `Add-Type` with C# on Linux and macOS without a .NET SDK | needs the compiler of the SDK (`E_ADD_TYPE_UNSUPPORTED`) |
| Windows Forms, WPF and COM objects outside Windows | parts of Windows |
| Workflows with checkpoints, suspension or a computer name; configurations with other resources than `File`, `Script`, `Log` and `Environment` | rejected with the name of the unsupported element |
| Basic over WSMan on plain HTTP | Basic uses HTTPS (port 5986), because it does not encrypt the messages; NTLM, CredSSP and Kerberos encrypt them and use HTTP (port 5985) unless `-UseSSL` is given (the static build for musl reaches Kerberos through `curl` and HTTPS); `-HostName` uses SSH |
| PowerShell Editor Services | a .NET program |
| `System.Reflection` beyond `GetType()`, `Name`, `FullName` and `GetMembers` on emulated types, `System.Data`, `System.DirectoryServices`, `System.Management` | replaced by cmdlets of the same task |

## Conformance corpus

The corpus has five layers. Its layout is described in `tests/ps/README.md`.

| Layer | Source | License | Use |
|---|---|---|---|
| T1 | the `test/powershell` tests of `PowerShell/PowerShell` at the tag `v7.5.0`: `Language/Parser`, `Language/Operators`, `Language/Scripting`, `Language/Classes`, `Language/Interop` (without `DotNet`), `Modules/Microsoft.PowerShell.Utility`, `Modules/Microsoft.PowerShell.Management`, `Modules/Microsoft.PowerShell.Core`, `engine/Basic` | MIT | downloaded in continuous integration, never copied into the repository, run unchanged by the built-in Pester subset; every skipped test is listed with a reason in `tests/ps/xfail.toml` |
| T2 | scripts of the project (about 1500 cases for the tokenizer, operators, conversions, formatting and errors) and every file of T1 and T3 | Apache-2.0 | recordings of PowerShell 7.5 (syntax tree as JSON, output, streams, exit code) kept as `.golden` files |
| T3 | scripts of open projects listed in `tests/ps/t3-sources.toml` and the PowerShell scripts of this repository | licenses in that file | run with `-File` and stubs for external tools; the result is compared with the recording |
| T4 | the Pester project | Apache-2.0, to be confirmed | an optional stage: the genuine Pester 5 module under the interpreter; it is not a release gate, because Pester uses internal interfaces of `ScriptBlock` and `SessionState` |
| T5 | the examples of the PowerShell documentation | CC BY 4.0 | input data in continuous integration only; not stored in the repository |

Tests of T1 with these tags are excluded before the gates are computed:
`RequireAdminOnWindows`, `RequireSudoOnUnix`, `Slow`, and the tests that use
`Add-Type`, COM, `System.Reflection`, remoting or the mode of Windows
PowerShell 5.1.

| Gate | Condition |
|---|---|
| G1 | 70 percent of the tests of `Language/Parser`, `Language/Operators` and `Language/Scripting` pass |
| G2 | 90 percent of the tests of T1 in the listed directories pass |
| G3 | 100 percent of the tests in `tests/ps/must-pass.toml` pass; every other failing test is in `tests/ps/xfail.toml` with a reason |

A change from `xfail` to a passing test removes the entry from
`tests/ps/xfail.toml` in the same pull request.

## Oracle tools

| Tool | Task |
|---|---|
| `tools/ps-oracle/record-output.ps1` | runs a script in PowerShell 7.5 and writes the output, the streams and the exit code to a `.golden` file |
| `tools/ps-usage/scan.ps1` | walks the syntax trees of the scripts of the corpus and counts the .NET types and members they use; the result is the list of the types to emulate, ordered by use |
| `.github/workflows/ps-oracle.yml` | runs the recording on Linux, macOS and Windows runners with a preinstalled PowerShell and uploads the recordings as an artifact |

## Related documents

`tests/ps/README.md` describes the layout of the
corpus, `tools/ps-oracle/README.md` the
recording tool.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
