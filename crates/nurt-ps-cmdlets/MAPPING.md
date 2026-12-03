<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!--  -->
<!-- Module:           crates/nurt-ps-cmdlets/MAPPING.md -->
<!-- Responsibility:   Mapping of the cmdlets of nurt-ps-cmdlets to the commands of the Nurt language. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Mapping of cmdlets to Nurt commands

The table lists every cmdlet of the crate, the command of the Nurt language
it runs through the gateway, the parameters it handles and the parameters it
does not handle. A cmdlet marked "interpreter" works on the objects of the
pipeline and does not reach the system. Names of commands and parameters come
from `catalog/*.toml` and `docs/commands/`.

A change goes through the gateway with `ShouldProcess` first. Under
`-WhatIf` the interpreter prints the line of PowerShell and the cmdlet then
runs the same program with the call option `preview`, so that the engine
computes the effect and changes nothing. A declined `-Confirm` runs nothing.
Relative paths are resolved by the session (`~` expanded) and sent as
absolute paths; the call option `base` is the location of the session.

## Utility cmdlets (pull request W15.10)

| Cmdlet (aliases) | Nurt command | Handled | Missing |
|---|---|---|---|
| `Select-Object` (`select`) | interpreter | `-Property` (names, wildcards, `@{n=;e=}`, `@{l=;e=}`), `-ExcludeProperty`, `-ExpandProperty`, `-Unique`, `-First` (stops the upstream), `-Last`, `-Skip`, `-SkipLast`, `-Index` | `-Wait`; `-ExpandProperty` together with `-Property` does not copy the properties to the expanded value |
| `Sort-Object` (`sort`, Windows) | interpreter | `-Property` (names, script blocks, `@{e=;d=;a=}`), `-Descending`, `-Unique`, `-Top`, `-Bottom`, `-CaseSensitive`, `-Stable` (the sort is always stable) | `-Culture` |
| `Group-Object` (`group`) | interpreter | `-Property`, `-NoElement`, `-AsHashTable`, `-AsString`, `-CaseSensitive` | `-Culture` |
| `Measure-Object` (`measure`) | interpreter | `-Property`, `-Sum`, `-Average`, `-Maximum`, `-Minimum`, `-StandardDeviation`, `-AllStats`, `-Line`, `-Word`, `-Character`, `-IgnoreWhiteSpace` | `-Maximum` and `-Minimum` of values that are not numbers (dates, strings) |
| `Compare-Object` (`compare` and `diff`, Windows) | interpreter | `-ReferenceObject`, `-DifferenceObject` (parameter or pipeline), `-Property`, `-IncludeEqual`, `-ExcludeDifferent`, `-PassThru`, `-SyncWindow`, `-CaseSensitive` | `-Culture` |
| `Tee-Object` (`tee`, Windows) | `write` (`mode: overwrite`, `append`) | `-FilePath`, `-LiteralPath`, `-Append`, `-Variable` | |
| `Get-Unique` (`gu`) | interpreter | `-AsString`, `-CaseInsensitive`, `-OnType` | |
| `ConvertTo-Json` | interpreter | `-Depth` (2, with the warning of PowerShell), `-Compress`, `-AsArray`, `-EnumsAsStrings`, `-EscapeHandling` | |
| `ConvertFrom-Json` | interpreter | `-AsHashtable`, `-NoEnumerate`; `Int64`, `Double`, `BigInteger`, ISO 8601 dates as `DateTime` | `-Depth` (accepted, no limit is applied) |
| `ConvertTo-Csv`, `ConvertFrom-Csv` | interpreter | `-Delimiter`, `-UseCulture`, `-IncludeTypeInformation`, `-NoTypeInformation`, `-QuoteFields`, `-UseQuotes`, `-NoHeader`, `-Header` | |
| `Export-Csv`, `Import-Csv` | `write`, `read` | as above, `-Path`, `-LiteralPath`, `-Append`, `-NoClobber`, `-Encoding` | `-Force` has no effect |
| `ConvertTo-Xml` | interpreter | `-Depth`, `-NoTypeInformation`, `-As Stream`; `-As String` and `-As Document` write the text of the document | an `XmlDocument` object (the facade has none) |
| `Export-Clixml`, `Import-Clixml` | `write`, `read` | `-Path`, `-LiteralPath`, `-Depth`, `-NoClobber`, `-Encoding`, `-Skip`, `-First`; format in `src/clixml.rs` | objects of emulated .NET types are written as text |
| `ConvertFrom-StringData` | interpreter | `-StringData`, `-Delimiter` | backslash escapes other than `\\`, `\n`, `\r`, `\t` are kept |
| `ConvertTo-Html` | interpreter | `-Property`, `-Head`, `-Title`, `-Body`, `-PreContent`, `-PostContent`, `-As Table, List`, `-Fragment`, `-CssUri` | `-Meta`, `-Charset`, `-Transitional` are accepted and ignored |
| `ConvertFrom-Markdown`, `Show-Markdown` | `read` for files | `-Path`, `-LiteralPath`, `-InputObject`; headings, paragraphs, lists, quotes, code blocks, rules, bold, italic, code, links | `-AsVT100EncodedString`, `-UseBrowser`; `Tokens` is empty |
| `Select-String` (`sls`) | `search` for one pattern; `read` and the interpreter for `-NotMatch` and several patterns | `-Pattern`, `-Path`, `-LiteralPath`, `-InputObject` (strings and files), `-SimpleMatch`, `-CaseSensitive`, `-Quiet`, `-List`, `-Include`, `-Exclude`, `-NotMatch`, `-AllMatches`, `-Context`, `-Raw`, `-Encoding` (through `read`) | `-Culture`, `-NoEmphasis` |
| `Get-Date` | interpreter | `-Date`, `-Year` to `-Millisecond`, `-Format` (.NET), `-UFormat`, `-AsUTC` | `-DisplayHint` has no effect |
| `Set-Date` | `clock.set` | `-Date`, `-Adjust`, `-WhatIf` | |
| `New-TimeSpan` | interpreter | `-Start`, `-End`, `-Days`, `-Hours`, `-Minutes`, `-Seconds` | |
| `Start-Sleep` (`sleep`, Windows) | interpreter (in slices of 50 ms, stops with the pipeline) | `-Seconds`, `-Milliseconds`, `-Duration` | the command `sleep` is not used: the interpreter must stay interruptible |
| `Get-Random` | interpreter | `-Minimum`, `-Maximum`, `-Count`, `-SetSeed`, `-InputObject`, `-Shuffle` | sequences of `-SetSeed` differ from .NET |
| `New-Guid` | interpreter | `System.Guid` of the type registry, otherwise the text | |
| `New-Object` | interpreter (`TypeRegistry`) | `-TypeName` (generic `List[int]`), `-ArgumentList`, `-Property`, `-ComObject` (`resolve_prog_id`) | `-Strict` |
| `Get-FileHash` | `hash` | `-Path`, `-LiteralPath`, `-Algorithm` (`SHA1`, `SHA256`, `SHA512`, `MD5`) | `SHA384` (the engine has no such algorithm), `-InputStream` |
| `Read-Host`, `Get-Host` | interpreter (`PsHost`) | `-Prompt`, `-AsSecureString`, `-MaskInput` | |
| `Get-Culture`, `Get-UICulture` | interpreter | current culture (`$PSCulture`, `en-US` without it), `-Name` | `-ListAvailable` |
| `Get-Uptime` | `host` | the default and `-Since` | |
| `Join-String` | interpreter | `-Property`, `-Separator` (`$OFS`, then empty), `-OutputPrefix`, `-OutputSuffix`, `-SingleQuote`, `-DoubleQuote`, `-FormatString` (`{0}`) | `-UseCulture` |
| `Get-Error` | interpreter (`$Error`) | `-Newest` | the detailed view of an error record (formatting) |
| `Get-TypeData`, `Update-TypeData` | interpreter (a table in the session) | `-TypeName`, `-MemberType`, `-MemberName`, `-Value`, `-SecondValue`, `-DefaultDisplayPropertySet` | `-AppendPath`, `-PrependPath`, `-TypeData`; the table is not used by the member lookup |
| `Get-FormatData` | interpreter | the type names of the views of the facade | the view definitions |
| `Invoke-WebRequest` (`iwr`), `Invoke-RestMethod` (`irm`) | `http.request`; `http.download` for `-OutFile` of a plain `GET` | `-Uri`, `-Method` (`Get`, `Head`, `Post`, `Put`, `Delete`, `Patch`, `Options`), `-Headers`, `-Body` (text, hashtable as a form, objects as JSON), `-ContentType`, `-InFile`, `-OutFile`, `-PassThru`, `-UserAgent`, `-TimeoutSec`, `-SkipCertificateCheck`, `-SkipHttpErrorCheck`, `-Credential` (Basic), `-Authentication Bearer`, `-Token`, `-MaximumRedirection`, `-StatusCodeVariable`, `-ResponseHeadersVariable` | `-Form`, `-Proxy`, `-WebSession`, `-SessionVariable`, `-Resume`, `-Method Trace` and `Merge`, `-UseDefaultCredentials`; `Invoke-RestMethod` returns XML as text unless the session has `System.Xml.XmlDocument` |
| `Out-File` | `write` | `-FilePath`, `-LiteralPath`, `-Encoding`, `-Append`, `-NoClobber`, `-Width`, `-NoNewline` | `-Force` has no effect |
| `Get-Content` (`gc`, `type`; `cat` on Windows) | `read`, `read … last:`, `lines … \|> first` | `-Path`, `-LiteralPath`, `-Raw`, `-Tail`, `-TotalCount`, `-ReadCount`, `-Delimiter`, `-Encoding`, `-AsByteStream`, `-Wait` (polls once per second), `-Filter`, `-Include`, `-Exclude` | `-Stream`, `-Credential`; the lines are not decorated with `PSPath`, `ReadCount` |
| `Set-Content` (`sc`), `Add-Content` (`ac`, Windows) | `write` (`mode: overwrite`, `append`) | `-Path`, `-LiteralPath`, `-Value` (parameter or pipeline), `-Encoding`, `-NoNewline`, `-PassThru`, `-Filter`, `-Include`, `-Exclude` | `-Stream`, `-Force` has no effect |
| `Clear-Content` (`clc`) | `write … ""` | `-Path`, `-LiteralPath`, `-Filter`, `-Include`, `-Exclude` | `-Stream` |
| `ConvertTo-SecureString`, `ConvertFrom-SecureString` | interpreter | `-AsPlainText`, `-Force`, `-Key` (16, 24 or 32 bytes), `-SecureKey` | DPAPI; AES: the text is a keyed stream cipher on SHA-256 prefixed `nurt-ss1\|`, not portable to Windows PowerShell |
| `Get-ExecutionPolicy`, `Set-ExecutionPolicy` | interpreter | `Bypass`, `-List`; the setter accepts the names and does nothing | |

## Encodings

`-Encoding` becomes the options `encoding` and (for `write`) `bom`: `utf8`
and `utf8NoBOM` give `encoding: "utf-8" bom: false`, `utf8BOM` gives
`bom: true`, `ascii` gives `us-ascii`, `unicode` gives `utf-16le` with a
byte order mark, `bigendianunicode` gives `utf-16be`, `utf32` gives
`utf-32le`, `oem` and `default` give `auto`, a number gives `cp<number>`.
`utf7` is not available.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
