# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ps-usage/scan.ps1
# Responsibility:   Counts the .NET types and members used by PowerShell scripts.
# Dependencies:     pwsh 7.5 or newer, or the interpreter of Danaco Nurt
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Inventories the use of .NET types in PowerShell scripts through their syntax
trees.

.DESCRIPTION
The tool parses every script with System.Management.Automation.Language.Parser
and counts these references:

  TypeExpressionAst           [type] used as a value or as the target of ::
  TypeConstraintAst           [type] on a parameter, a variable or in catch
  ConvertExpressionAst        [type]expression
  InvokeMemberExpressionAst   [type]::Method() and $x.Method() on a known type
  MemberExpressionAst         [type]::Property
  CommandAst                  New-Object -TypeName and New-Object type

The result is one JSON document: type name, number of references, and the
members used with their counts. The types are ordered by count; the order is
the order in which the types are emulated. A file that does not parse is
listed in "errors" and does not stop the scan.

.PARAMETER Path
Script files, module files (.psm1) or directories searched recursively.

.PARAMETER OutputFile
File that receives the JSON document. Without it the document is written to
the success stream.

.PARAMETER Top
Number of types kept in the result. The default is 0, which keeps all.

.EXAMPLE
pwsh -NoProfile -File tools/ps-usage/scan.ps1 -Path ./corpus -OutputFile usage.json

.NOTES
The result has the shape:
{
  "files": 120,
  "references": 3400,
  "errors": [ { "file": "a.ps1", "message": "..." } ],
  "types": [
    { "type": "System.IO.Path", "count": 210,
      "members": { "Combine": 120, "GetFileName": 40 } }
  ]
}
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory, Position = 0)]
    [string[]] $Path,

    [string] $OutputFile,

    [ValidateRange(0, 100000)]
    [int] $Top = 0
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$Accelerators = @{
    'string' = 'System.String'; 'char' = 'System.Char'; 'byte' = 'System.Byte'
    'sbyte' = 'System.SByte'; 'int' = 'System.Int32'; 'int32' = 'System.Int32'
    'uint32' = 'System.UInt32'; 'int16' = 'System.Int16'; 'uint16' = 'System.UInt16'
    'long' = 'System.Int64'; 'int64' = 'System.Int64'; 'uint64' = 'System.UInt64'
    'ulong' = 'System.UInt64'; 'float' = 'System.Single'; 'single' = 'System.Single'
    'double' = 'System.Double'; 'decimal' = 'System.Decimal'; 'bool' = 'System.Boolean'
    'datetime' = 'System.DateTime'; 'timespan' = 'System.TimeSpan'; 'guid' = 'System.Guid'
    'version' = 'System.Version'; 'uri' = 'System.Uri'; 'regex' = 'System.Text.RegularExpressions.Regex'
    'array' = 'System.Array'; 'hashtable' = 'System.Collections.Hashtable'
    'ordered' = 'System.Collections.Specialized.OrderedDictionary'
    'pscustomobject' = 'System.Management.Automation.PSCustomObject'
    'psobject' = 'System.Management.Automation.PSObject'
    'scriptblock' = 'System.Management.Automation.ScriptBlock'
    'switch' = 'System.Management.Automation.SwitchParameter'
    'type' = 'System.Type'; 'void' = 'System.Void'; 'object' = 'System.Object'
    'xml' = 'System.Xml.XmlDocument'; 'math' = 'System.Math'; 'convert' = 'System.Convert'
    'environment' = 'System.Environment'; 'console' = 'System.Console'
    'bigint' = 'System.Numerics.BigInteger'; 'securestring' = 'System.Security.SecureString'
    'pscredential' = 'System.Management.Automation.PSCredential'
    'datetimeoffset' = 'System.DateTimeOffset'; 'ipaddress' = 'System.Net.IPAddress'
    'wmi' = 'System.Management.ManagementObject'
}

function Resolve-TypeName {
    param([System.Management.Automation.Language.ITypeName] $TypeName)

    if ($TypeName.IsArray) {
        return (Resolve-TypeName $TypeName.ElementType) + '[]'
    }
    $name = $TypeName.Name
    $generic = $TypeName -as [System.Management.Automation.Language.GenericTypeName]
    if ($generic) {
        $name = $generic.TypeName.Name
        $arguments = @($generic.GenericArguments | ForEach-Object { Resolve-TypeName $_ })
        $base = $name
        if ($Accelerators.ContainsKey($base.ToLowerInvariant())) { $base = $Accelerators[$base.ToLowerInvariant()] }
        return "$base[$($arguments -join ',')]"
    }
    $key = $name.ToLowerInvariant()
    if ($Accelerators.ContainsKey($key)) { return $Accelerators[$key] }
    return $name
}

$counts = @{}

function Add-Reference {
    param([string] $Type, [string] $Member)

    if (-not $counts.ContainsKey($Type)) {
        $counts[$Type] = [pscustomobject]@{
            type = $Type
            count = 0
            members = [ordered]@{}
        }
    }
    $entry = $counts[$Type]
    $entry.count++
    if ($Member) {
        if ($entry.members.Contains($Member)) {
            $entry.members[$Member]++
        } else {
            $entry.members[$Member] = 1
        }
    }
}

function Get-ScriptFile {
    param([string[]] $Location)

    foreach ($item in $Location) {
        $resolved = (Resolve-Path -LiteralPath $item).Path
        if (Test-Path -LiteralPath $resolved -PathType Container) {
            Get-ChildItem -LiteralPath $resolved -Recurse -File |
                Where-Object { $_.Extension -in '.ps1', '.psm1' } |
                Sort-Object FullName
        } else {
            Get-Item -LiteralPath $resolved
        }
    }
}

$ast = [System.Management.Automation.Language.Ast]
$errors = [System.Collections.Generic.List[object]]::new()
$fileCount = 0

foreach ($file in Get-ScriptFile -Location $Path) {
    $fileCount++
    $tokens = $null
    $parseErrors = $null
    $tree = [System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref] $tokens, [ref] $parseErrors)
    if ($parseErrors -and $parseErrors.Count -gt 0) {
        $errors.Add([pscustomobject]@{ file = $file.FullName; message = $parseErrors[0].Message })
    }

    $nodes = $tree.FindAll({ param($node) $true }, $true)
    foreach ($node in $nodes) {
        switch ($node.GetType().Name) {
            'InvokeMemberExpressionAst' {
                $target = $node.Expression -as [System.Management.Automation.Language.TypeExpressionAst]
                if ($target -and $node.Member -is [System.Management.Automation.Language.StringConstantExpressionAst]) {
                    Add-Reference -Type (Resolve-TypeName $target.TypeName) -Member $node.Member.Value
                }
            }
            'MemberExpressionAst' {
                $target = $node.Expression -as [System.Management.Automation.Language.TypeExpressionAst]
                if ($target -and $node.Member -is [System.Management.Automation.Language.StringConstantExpressionAst]) {
                    Add-Reference -Type (Resolve-TypeName $target.TypeName) -Member $node.Member.Value
                }
            }
            'TypeExpressionAst' {
                $parent = $node.Parent
                $isMemberTarget = ($parent -is [System.Management.Automation.Language.MemberExpressionAst]) -and
                    ([object]::ReferenceEquals($parent.Expression, $node))
                if (-not $isMemberTarget) {
                    Add-Reference -Type (Resolve-TypeName $node.TypeName) -Member $null
                }
            }
            'TypeConstraintAst' {
                Add-Reference -Type (Resolve-TypeName $node.TypeName) -Member $null
            }
            'CommandAst' {
                $name = $node.GetCommandName()
                if ($name -and $name -ieq 'New-Object') {
                    $elements = $node.CommandElements
                    for ($index = 1; $index -lt $elements.Count; $index++) {
                        $element = $elements[$index]
                        $parameter = $element -as [System.Management.Automation.Language.CommandParameterAst]
                        if ($parameter -and $parameter.ParameterName -like 'T*' -and 'TypeName'.StartsWith($parameter.ParameterName, [System.StringComparison]::OrdinalIgnoreCase)) {
                            if ($index + 1 -lt $elements.Count) {
                                $value = $elements[$index + 1] -as [System.Management.Automation.Language.StringConstantExpressionAst]
                                if ($value) { Add-Reference -Type $value.Value -Member $null }
                            }
                            break
                        }
                        $constant = $element -as [System.Management.Automation.Language.StringConstantExpressionAst]
                        if ($constant -and -not $parameter) {
                            Add-Reference -Type $constant.Value -Member $null
                            break
                        }
                    }
                }
            }
        }
    }
}

$ordered = @($counts.Values | Sort-Object -Property @{ Expression = 'count'; Descending = $true }, 'type')
if ($Top -gt 0) {
    $ordered = @($ordered | Select-Object -First $Top)
}
$total = 0
foreach ($entry in $counts.Values) { $total += $entry.count }

$result = [ordered]@{
    files = $fileCount
    references = $total
    errors = @($errors)
    types = $ordered
}
$json = $result | ConvertTo-Json -Depth 6

if ($OutputFile) {
    [System.IO.File]::WriteAllText($OutputFile, $json + "`n", [System.Text.UTF8Encoding]::new($false))
} else {
    $json
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
