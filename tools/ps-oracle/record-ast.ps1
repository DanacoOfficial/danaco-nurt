# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ps-oracle/record-ast.ps1
# Responsibility:   Records the syntax tree PowerShell builds for the scripts of the AST corpus.
# Dependencies:     PowerShell 7.5
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

using namespace System.Management.Automation.Language
using namespace System.Text

<#
.SYNOPSIS
Writes the syntax tree of every corpus script to a JSON file next to it.

.DESCRIPTION
For every `NAME.ps1` in the corpus directory the script parses the file with
`[System.Management.Automation.Language.Parser]::ParseFile`, serializes the
tree and the identifiers of the parse errors in the format of
`nurt_ps_syntax::ast_to_json` and writes the result to `NAME.ast.json`.
The format is described in crates/nurt-ps-syntax/README.md: every node is an
object whose `Type` member names the class of the node, followed by the
properties of the class in a fixed order; positions are left out.

The test `tests/ast_oracle.rs` of the crate compares these files with the
output of the Rust parser. Run the script on a runner with PowerShell 7.5,
then remove the scripts it recorded from `pending.toml`.

.PARAMETER Corpus
Directory with the `.ps1` scripts. The default is the corpus of the crate.

.PARAMETER Name
File names (without the directory) to record. Without it every script is
recorded.

.PARAMETER Force
Overwrite the `.ast.json` files that exist. Without it the files that exist
are left alone.

.EXAMPLE
pwsh -File tools/ps-oracle/record-ast.ps1 -Name 036-number-suffixes.ps1
#>
[CmdletBinding()]
param(
    [string] $Corpus = (Join-Path $PSScriptRoot '../../crates/nurt-ps-syntax/tests/ps/ast'),
    [string[]] $Name = @(),
    [switch] $Force
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function ConvertTo-JsonText([string] $Text) {
    $builder = [StringBuilder]::new()
    [void] $builder.Append('"')
    foreach ($char in $Text.ToCharArray()) {
        switch ($char) {
            '"' { [void] $builder.Append('\"') }
            '\' { [void] $builder.Append('\\') }
            "`n" { [void] $builder.Append('\n') }
            "`r" { [void] $builder.Append('\r') }
            "`t" { [void] $builder.Append('\t') }
            default {
                if ([int] $char -lt 32) {
                    [void] $builder.Append(('\u{0:x4}' -f [int] $char))
                }
                else {
                    [void] $builder.Append($char)
                }
            }
        }
    }
    [void] $builder.Append('"')
    return $builder.ToString()
}

function ConvertTo-JsonBool([bool] $Value) {
    if ($Value) { return 'true' }
    return 'false'
}

function New-Member([string] $MemberName, [string] $Json) {
    return '"' + $MemberName + '":' + $Json
}

function New-Node([string] $TypeName, [string[]] $Members) {
    $text = '{"Type":' + (ConvertTo-JsonText $TypeName)
    foreach ($member in $Members) {
        $text += ',' + $member
    }
    return $text + '}'
}

function ConvertTo-JsonList($Items) {
    $parts = [System.Collections.Generic.List[string]]::new()
    foreach ($item in @($Items)) {
        if ($null -ne $item) {
            $parts.Add((Convert-Node $item))
        }
    }
    return '[' + ($parts -join ',') + ']'
}

function ConvertTo-OptionalNode($Item) {
    if ($null -eq $Item) { return 'null' }
    return Convert-Node $Item
}

function ConvertTo-Pair($First, $Second) {
    return '{"Item1":' + (Convert-Node $First) + ',"Item2":' + (Convert-Node $Second) + '}'
}

function ConvertTo-PairList($Pairs) {
    $parts = [System.Collections.Generic.List[string]]::new()
    foreach ($pair in @($Pairs)) {
        $parts.Add((ConvertTo-Pair $pair.Item1 $pair.Item2))
    }
    return '[' + ($parts -join ',') + ']'
}

function ConvertTo-OptionalText($Value) {
    if ($null -eq $Value) { return 'null' }
    return ConvertTo-JsonText ([string] $Value)
}

function Format-Constant($Value) {
    return [string]::Format([cultureinfo]::InvariantCulture, '{0}', $Value)
}

function Convert-Node($Ast) {
    $kind = $Ast.GetType().Name
    switch ($kind) {
        'ScriptBlockAst' {
            return New-Node $kind @(
                (New-Member 'UsingStatements' (ConvertTo-JsonList $Ast.UsingStatements)),
                (New-Member 'ParamBlock' (ConvertTo-OptionalNode $Ast.ParamBlock)),
                (New-Member 'DynamicParamBlock' (ConvertTo-OptionalNode $Ast.DynamicParamBlock)),
                (New-Member 'BeginBlock' (ConvertTo-OptionalNode $Ast.BeginBlock)),
                (New-Member 'ProcessBlock' (ConvertTo-OptionalNode $Ast.ProcessBlock)),
                (New-Member 'EndBlock' (ConvertTo-OptionalNode $Ast.EndBlock)),
                (New-Member 'CleanBlock' (ConvertTo-OptionalNode $Ast.CleanBlock))
            )
        }
        'ParamBlockAst' {
            return New-Node $kind @(
                (New-Member 'Attributes' (ConvertTo-JsonList $Ast.Attributes)),
                (New-Member 'Parameters' (ConvertTo-JsonList $Ast.Parameters))
            )
        }
        'ParameterAst' {
            return New-Node $kind @(
                (New-Member 'Name' (Convert-Node $Ast.Name)),
                (New-Member 'Attributes' (ConvertTo-JsonList $Ast.Attributes)),
                (New-Member 'DefaultValue' (ConvertTo-OptionalNode $Ast.DefaultValue))
            )
        }
        'NamedBlockAst' {
            return New-Node $kind @(
                (New-Member 'BlockKind' (ConvertTo-JsonText $Ast.BlockKind.ToString())),
                (New-Member 'Unnamed' (ConvertTo-JsonBool $Ast.Unnamed)),
                (New-Member 'Statements' (ConvertTo-JsonList $Ast.Statements)),
                (New-Member 'Traps' (ConvertTo-JsonList $Ast.Traps))
            )
        }
        'StatementBlockAst' {
            return New-Node $kind @(
                (New-Member 'Statements' (ConvertTo-JsonList $Ast.Statements)),
                (New-Member 'Traps' (ConvertTo-JsonList $Ast.Traps))
            )
        }
        'AttributeAst' {
            return New-Node $kind @(
                (New-Member 'TypeName' (ConvertTo-JsonText $Ast.TypeName.FullName)),
                (New-Member 'PositionalArguments' (ConvertTo-JsonList $Ast.PositionalArguments)),
                (New-Member 'NamedArguments' (ConvertTo-JsonList $Ast.NamedArguments))
            )
        }
        'NamedAttributeArgumentAst' {
            return New-Node $kind @(
                (New-Member 'ArgumentName' (ConvertTo-JsonText $Ast.ArgumentName)),
                (New-Member 'Argument' (Convert-Node $Ast.Argument)),
                (New-Member 'ExpressionOmitted' (ConvertTo-JsonBool $Ast.ExpressionOmitted))
            )
        }
        'TypeConstraintAst' {
            return New-Node $kind @(
                (New-Member 'TypeName' (ConvertTo-JsonText $Ast.TypeName.FullName))
            )
        }
        'PipelineAst' {
            return New-Node $kind @(
                (New-Member 'PipelineElements' (ConvertTo-JsonList $Ast.PipelineElements)),
                (New-Member 'Background' (ConvertTo-JsonBool $Ast.Background))
            )
        }
        'PipelineChainAst' {
            return New-Node $kind @(
                (New-Member 'LhsPipelineChain' (Convert-Node $Ast.LhsPipelineChain)),
                (New-Member 'RhsPipeline' (Convert-Node $Ast.RhsPipeline)),
                (New-Member 'Operator' (ConvertTo-JsonText $Ast.Operator.ToString())),
                (New-Member 'Background' (ConvertTo-JsonBool $Ast.Background))
            )
        }
        'AssignmentStatementAst' {
            return New-Node $kind @(
                (New-Member 'Left' (Convert-Node $Ast.Left)),
                (New-Member 'Operator' (ConvertTo-JsonText $Ast.Operator.ToString())),
                (New-Member 'Right' (Convert-Node $Ast.Right))
            )
        }
        'CommandAst' {
            return New-Node $kind @(
                (New-Member 'CommandElements' (ConvertTo-JsonList $Ast.CommandElements)),
                (New-Member 'InvocationOperator' (ConvertTo-JsonText $Ast.InvocationOperator.ToString())),
                (New-Member 'Redirections' (ConvertTo-JsonList $Ast.Redirections))
            )
        }
        'CommandExpressionAst' {
            return New-Node $kind @(
                (New-Member 'Expression' (Convert-Node $Ast.Expression)),
                (New-Member 'Redirections' (ConvertTo-JsonList $Ast.Redirections))
            )
        }
        'CommandParameterAst' {
            return New-Node $kind @(
                (New-Member 'ParameterName' (ConvertTo-JsonText $Ast.ParameterName)),
                (New-Member 'Argument' (ConvertTo-OptionalNode $Ast.Argument))
            )
        }
        'FileRedirectionAst' {
            return New-Node $kind @(
                (New-Member 'FromStream' (ConvertTo-JsonText $Ast.FromStream.ToString())),
                (New-Member 'Location' (Convert-Node $Ast.Location)),
                (New-Member 'Append' (ConvertTo-JsonBool $Ast.Append))
            )
        }
        'MergingRedirectionAst' {
            return New-Node $kind @(
                (New-Member 'FromStream' (ConvertTo-JsonText $Ast.FromStream.ToString())),
                (New-Member 'ToStream' (ConvertTo-JsonText $Ast.ToStream.ToString()))
            )
        }
        'IfStatementAst' {
            return New-Node $kind @(
                (New-Member 'Clauses' (ConvertTo-PairList $Ast.Clauses)),
                (New-Member 'ElseClause' (ConvertTo-OptionalNode $Ast.ElseClause))
            )
        }
        'SwitchStatementAst' {
            return New-Node $kind @(
                (New-Member 'Label' (ConvertTo-OptionalText $Ast.Label)),
                (New-Member 'Condition' (Convert-Node $Ast.Condition)),
                (New-Member 'Flags' (ConvertTo-JsonText $Ast.Flags.ToString())),
                (New-Member 'Clauses' (ConvertTo-PairList $Ast.Clauses)),
                (New-Member 'Default' (ConvertTo-OptionalNode $Ast.Default))
            )
        }
        'ForStatementAst' {
            return New-Node $kind @(
                (New-Member 'Label' (ConvertTo-OptionalText $Ast.Label)),
                (New-Member 'Initializer' (ConvertTo-OptionalNode $Ast.Initializer)),
                (New-Member 'Condition' (ConvertTo-OptionalNode $Ast.Condition)),
                (New-Member 'Iterator' (ConvertTo-OptionalNode $Ast.Iterator)),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        'ForEachStatementAst' {
            return New-Node $kind @(
                (New-Member 'Label' (ConvertTo-OptionalText $Ast.Label)),
                (New-Member 'Variable' (Convert-Node $Ast.Variable)),
                (New-Member 'Flags' (ConvertTo-JsonText $Ast.Flags.ToString())),
                (New-Member 'ThrottleLimit' (ConvertTo-OptionalNode $Ast.ThrottleLimit)),
                (New-Member 'Condition' (Convert-Node $Ast.Condition)),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        { $_ -in 'WhileStatementAst', 'DoWhileStatementAst', 'DoUntilStatementAst' } {
            return New-Node $kind @(
                (New-Member 'Label' (ConvertTo-OptionalText $Ast.Label)),
                (New-Member 'Condition' (Convert-Node $Ast.Condition)),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        'TryStatementAst' {
            return New-Node $kind @(
                (New-Member 'Body' (Convert-Node $Ast.Body)),
                (New-Member 'CatchClauses' (ConvertTo-JsonList $Ast.CatchClauses)),
                (New-Member 'Finally' (ConvertTo-OptionalNode $Ast.Finally))
            )
        }
        'CatchClauseAst' {
            return New-Node $kind @(
                (New-Member 'CatchTypes' (ConvertTo-JsonList $Ast.CatchTypes)),
                (New-Member 'IsCatchAll' (ConvertTo-JsonBool $Ast.IsCatchAll)),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        'TrapStatementAst' {
            return New-Node $kind @(
                (New-Member 'TrapType' (ConvertTo-OptionalNode $Ast.TrapType)),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        { $_ -in 'BreakStatementAst', 'ContinueStatementAst' } {
            return New-Node $kind @(
                (New-Member 'Label' (ConvertTo-OptionalNode $Ast.Label))
            )
        }
        { $_ -in 'ReturnStatementAst', 'ExitStatementAst' } {
            return New-Node $kind @(
                (New-Member 'Pipeline' (ConvertTo-OptionalNode $Ast.Pipeline))
            )
        }
        'ThrowStatementAst' {
            return New-Node $kind @(
                (New-Member 'Pipeline' (ConvertTo-OptionalNode $Ast.Pipeline)),
                (New-Member 'IsRethrow' (ConvertTo-JsonBool $Ast.IsRethrow))
            )
        }
        'FunctionDefinitionAst' {
            return New-Node $kind @(
                (New-Member 'Name' (ConvertTo-JsonText $Ast.Name)),
                (New-Member 'IsFilter' (ConvertTo-JsonBool $Ast.IsFilter)),
                (New-Member 'IsWorkflow' (ConvertTo-JsonBool $Ast.IsWorkflow)),
                (New-Member 'Parameters' (ConvertTo-JsonList $Ast.Parameters)),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        'TypeDefinitionAst' {
            return New-Node $kind @(
                (New-Member 'Name' (ConvertTo-JsonText $Ast.Name)),
                (New-Member 'Attributes' (ConvertTo-JsonList $Ast.Attributes)),
                (New-Member 'BaseTypes' (ConvertTo-JsonList $Ast.BaseTypes)),
                (New-Member 'Members' (ConvertTo-JsonList $Ast.Members)),
                (New-Member 'IsClass' (ConvertTo-JsonBool $Ast.IsClass)),
                (New-Member 'IsEnum' (ConvertTo-JsonBool $Ast.IsEnum)),
                (New-Member 'IsInterface' (ConvertTo-JsonBool $Ast.IsInterface))
            )
        }
        'PropertyMemberAst' {
            return New-Node $kind @(
                (New-Member 'Name' (ConvertTo-JsonText $Ast.Name)),
                (New-Member 'Attributes' (ConvertTo-JsonList $Ast.Attributes)),
                (New-Member 'PropertyType' (ConvertTo-OptionalNode $Ast.PropertyType)),
                (New-Member 'InitialValue' (ConvertTo-OptionalNode $Ast.InitialValue)),
                (New-Member 'IsHidden' (ConvertTo-JsonBool $Ast.IsHidden)),
                (New-Member 'IsStatic' (ConvertTo-JsonBool $Ast.IsStatic))
            )
        }
        'FunctionMemberAst' {
            return New-Node $kind @(
                (New-Member 'Name' (ConvertTo-JsonText $Ast.Name)),
                (New-Member 'ReturnType' (ConvertTo-OptionalNode $Ast.ReturnType)),
                (New-Member 'Attributes' (ConvertTo-JsonList $Ast.Attributes)),
                (New-Member 'Parameters' (ConvertTo-JsonList $Ast.Parameters)),
                (New-Member 'Body' (Convert-Node $Ast.Body)),
                (New-Member 'IsConstructor' (ConvertTo-JsonBool $Ast.IsConstructor)),
                (New-Member 'IsHidden' (ConvertTo-JsonBool $Ast.IsHidden)),
                (New-Member 'IsStatic' (ConvertTo-JsonBool $Ast.IsStatic))
            )
        }
        'UsingStatementAst' {
            return New-Node $kind @(
                (New-Member 'UsingStatementKind' (ConvertTo-JsonText $Ast.UsingStatementKind.ToString())),
                (New-Member 'Name' (ConvertTo-OptionalNode $Ast.Name)),
                (New-Member 'Alias' (ConvertTo-OptionalNode $Ast.Alias)),
                (New-Member 'ModuleSpecification' (ConvertTo-OptionalNode $Ast.ModuleSpecification))
            )
        }
        'DataStatementAst' {
            return New-Node $kind @(
                (New-Member 'Variable' (ConvertTo-OptionalText $Ast.Variable)),
                (New-Member 'CommandsAllowed' (ConvertTo-JsonList $Ast.CommandsAllowed)),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        'BlockStatementAst' {
            return New-Node $kind @(
                (New-Member 'Kind' (ConvertTo-JsonText $Ast.Kind.ToString())),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        'ConfigurationDefinitionAst' {
            return New-Node $kind @(
                (New-Member 'InstanceName' (Convert-Node $Ast.InstanceName)),
                (New-Member 'Body' (Convert-Node $Ast.Body))
            )
        }
        { $_ -in 'ErrorStatementAst', 'ErrorExpressionAst' } {
            return New-Node $kind @(
                (New-Member 'NestedAst' (ConvertTo-JsonList $Ast.NestedAst))
            )
        }
        'ConstantExpressionAst' {
            return New-Node $kind @(
                (New-Member 'StaticType' (ConvertTo-JsonText $Ast.StaticType.FullName)),
                (New-Member 'Value' (Format-Constant $Ast.Value))
            )
        }
        'StringConstantExpressionAst' {
            return New-Node $kind @(
                (New-Member 'StaticType' (ConvertTo-JsonText 'System.String')),
                (New-Member 'StringConstantType' (ConvertTo-JsonText $Ast.StringConstantType.ToString())),
                (New-Member 'Value' (ConvertTo-JsonText $Ast.Value))
            )
        }
        'ExpandableStringExpressionAst' {
            return New-Node $kind @(
                (New-Member 'StringConstantType' (ConvertTo-JsonText $Ast.StringConstantType.ToString())),
                (New-Member 'Value' (ConvertTo-JsonText $Ast.Value)),
                (New-Member 'NestedExpressions' (ConvertTo-JsonList $Ast.NestedExpressions))
            )
        }
        'VariableExpressionAst' {
            return New-Node $kind @(
                (New-Member 'VariablePath' (ConvertTo-JsonText $Ast.VariablePath.UserPath)),
                (New-Member 'Splatted' (ConvertTo-JsonBool $Ast.Splatted))
            )
        }
        'TypeExpressionAst' {
            return New-Node $kind @(
                (New-Member 'TypeName' (ConvertTo-JsonText $Ast.TypeName.FullName))
            )
        }
        'ConvertExpressionAst' {
            return New-Node $kind @(
                (New-Member 'TypeConstraint' (Convert-Node $Ast.Type)),
                (New-Member 'Child' (Convert-Node $Ast.Child))
            )
        }
        'AttributedExpressionAst' {
            return New-Node $kind @(
                (New-Member 'Attribute' (Convert-Node $Ast.Attribute)),
                (New-Member 'Child' (Convert-Node $Ast.Child))
            )
        }
        'BinaryExpressionAst' {
            return New-Node $kind @(
                (New-Member 'Operator' (ConvertTo-JsonText $Ast.Operator.ToString())),
                (New-Member 'Left' (Convert-Node $Ast.Left)),
                (New-Member 'Right' (Convert-Node $Ast.Right))
            )
        }
        'UnaryExpressionAst' {
            return New-Node $kind @(
                (New-Member 'TokenKind' (ConvertTo-JsonText $Ast.TokenKind.ToString())),
                (New-Member 'Child' (Convert-Node $Ast.Child))
            )
        }
        'TernaryExpressionAst' {
            return New-Node $kind @(
                (New-Member 'Condition' (Convert-Node $Ast.Condition)),
                (New-Member 'IfTrue' (Convert-Node $Ast.IfTrue)),
                (New-Member 'IfFalse' (Convert-Node $Ast.IfFalse))
            )
        }
        'MemberExpressionAst' {
            return New-Node $kind @(
                (New-Member 'Expression' (Convert-Node $Ast.Expression)),
                (New-Member 'Member' (Convert-Node $Ast.Member)),
                (New-Member 'Static' (ConvertTo-JsonBool $Ast.Static)),
                (New-Member 'NullConditional' (ConvertTo-JsonBool $Ast.NullConditional))
            )
        }
        'InvokeMemberExpressionAst' {
            $generic = [System.Collections.Generic.List[string]]::new()
            if ($null -ne $Ast.GenericTypeArguments) {
                foreach ($argument in $Ast.GenericTypeArguments) {
                    $generic.Add((ConvertTo-JsonText $argument.FullName))
                }
            }
            return New-Node $kind @(
                (New-Member 'Expression' (Convert-Node $Ast.Expression)),
                (New-Member 'Member' (Convert-Node $Ast.Member)),
                (New-Member 'Arguments' (ConvertTo-JsonList $Ast.Arguments)),
                (New-Member 'GenericTypeArguments' ('[' + ($generic -join ',') + ']')),
                (New-Member 'Static' (ConvertTo-JsonBool $Ast.Static)),
                (New-Member 'NullConditional' (ConvertTo-JsonBool $Ast.NullConditional))
            )
        }
        'IndexExpressionAst' {
            return New-Node $kind @(
                (New-Member 'Target' (Convert-Node $Ast.Target)),
                (New-Member 'Index' (Convert-Node $Ast.Index)),
                (New-Member 'NullConditional' (ConvertTo-JsonBool $Ast.NullConditional))
            )
        }
        { $_ -in 'ArrayExpressionAst', 'SubExpressionAst' } {
            return New-Node $kind @(
                (New-Member 'SubExpression' (Convert-Node $Ast.SubExpression))
            )
        }
        'ArrayLiteralAst' {
            return New-Node $kind @(
                (New-Member 'Elements' (ConvertTo-JsonList $Ast.Elements))
            )
        }
        'HashtableAst' {
            return New-Node $kind @(
                (New-Member 'KeyValuePairs' (ConvertTo-PairList $Ast.KeyValuePairs))
            )
        }
        'ScriptBlockExpressionAst' {
            return New-Node $kind @(
                (New-Member 'ScriptBlock' (Convert-Node $Ast.ScriptBlock))
            )
        }
        'ParenExpressionAst' {
            return New-Node $kind @(
                (New-Member 'Pipeline' (Convert-Node $Ast.Pipeline))
            )
        }
        'UsingExpressionAst' {
            return New-Node $kind @(
                (New-Member 'SubExpression' (Convert-Node $Ast.SubExpression))
            )
        }
        default {
            throw "The syntax tree node '$kind' is not supported by the recorder."
        }
    }
}

function Get-TreeDocument([string] $Path) {
    $tokens = $null
    $errors = $null
    $tree = [Parser]::ParseFile($Path, [ref] $tokens, [ref] $errors)
    $ids = [System.Collections.Generic.List[string]]::new()
    foreach ($error in $errors) {
        $ids.Add((ConvertTo-JsonText $error.ErrorId))
    }
    return '{"Ast":' + (Convert-Node $tree) + ',"Errors":[' + ($ids -join ',') + ']}'
}

$directory = (Resolve-Path -LiteralPath $Corpus).Path
$scripts = Get-ChildItem -LiteralPath $directory -Filter '*.ps1' | Sort-Object Name
$utf8 = [UTF8Encoding]::new($false)
$written = 0

foreach ($script in $scripts) {
    if ($Name.Count -gt 0 -and $Name -notcontains $script.Name) {
        continue
    }
    $target = [System.IO.Path]::ChangeExtension($script.FullName, '.ast.json')
    if ((Test-Path -LiteralPath $target) -and -not $Force) {
        continue
    }
    $document = Get-TreeDocument $script.FullName
    [System.IO.File]::WriteAllText($target, $document + "`n", $utf8)
    $written++
    Write-Verbose "Recorded $($script.Name)"
}

Write-Output "Recorded $written syntax trees in $directory."

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
