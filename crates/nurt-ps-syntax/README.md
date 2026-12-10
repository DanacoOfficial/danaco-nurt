<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           crates/nurt-ps-syntax/README.md -->
<!-- Responsibility:   Documents README.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# nurt-ps-syntax

Tokenizer, parser and syntax tree of the PowerShell 7 language for Danaco
Nurt. The crate has no dependencies, no `unsafe` code and no access to the
system. It is written from the documented behaviour of PowerShell 7.5
(about_Parsing, about_Quoting_Rules, about_Special_Characters,
about_Operators, about_Numeric_Literals and the PowerShell language
specification), without code taken from the PowerShell sources.

## Entry points

| Function | Result |
|---|---|
| `parse_input(source)` | `ParsedScript`: tree, tokens and errors of a source text |
| `parse_file(path, source)` | the same, with the path of the file recorded |
| `tokenize(source)` | `(Vec<Token>, Vec<ParseError>)` from the tokenizer alone |
| `ast_to_json(&ParsedScript)` | the tree as JSON, in the format below |
| `parse_data(source)` | the literal value of a data file such as a module manifest |

The parser never stops at the first error. It records the error with the
identifier PowerShell uses (`MissingEndCurlyBrace`, `UnexpectedToken`,
`MissingExpressionAfterOperator`, `TerminatorExpectedAtEndOfString`,
`IncompleteHereString`, `IncompleteComment` and others), skips to the end of
the statement and goes on. An error caused by input that ends too early has
`incomplete_input` set, so an interactive session can read another line.

Positions are byte offsets together with 1-based lines and columns counted
in UTF-16 code units. The characters U+2013 to U+2015 count as a dash and
U+2018 to U+201E count as quotes, as in PowerShell.

## Tokenizer

The tokenizer scans one token at a time in a mode chosen by the caller:
`Statement` (first token of a statement), `Command` (arguments of a
command), `Expression` (operands and operators) and `Member` (the name after
`.`, `::` or `?.`, and hashtable keys). The same text gives different
tokens in different modes: `-Path` is a parameter in `Command` mode and
`-eq` is an operator in `Expression` mode. `tokenize` chooses the modes with
a heuristic that follows the usual shape of a script; the parser chooses
them itself.

Number literals follow PowerShell: suffixes `y uy s us u l ul d n`,
multipliers `kb mb gb tb pb`, hexadecimal `0x` and binary `0b` forms,
exponents, and the type order int, long, decimal, double for decimal
integers.

## JSON format of the tree

`ast_to_json` returns a compact JSON document with two members:

* `Ast`: the tree, rooted in a `ScriptBlockAst`;
* `Errors`: the `ErrorId` of every parse error, in source order.

Every node is an object. The member `Type` holds the name of the class in
`System.Management.Automation.Language`; the other members are the
properties of that class under their .NET names, in the order of the table
below. Positions are not part of the output. The rules:

* a missing node is `null`; a list is an array, empty when it has no
  element;
* an enumeration value is the name of the member (`Ieq`, `BareWord`,
  `Ampersand`, `Output`);
* a type is its text (`int`, `System.Collections.Generic.List[string]`);
* a variable is its `UserPath` (`x`, `env:PATH`, `a b` for `${a b}`);
* a pair of a hashtable, an `if` clause and a `switch` clause is an object
  with the members `Item1` and `Item2`, as the tuples of PowerShell are;
* a number keeps its value; `StaticType` names the .NET type of a constant.

A program that compares two documents has to read them as data: the order
of members and white space carry no meaning, and numbers are equal when
their values are equal. `tests/ast_oracle.rs` does so.

| Node | Members after `Type` |
|---|---|
| `ScriptBlockAst` | `UsingStatements`, `ParamBlock`, `DynamicParamBlock`, `BeginBlock`, `ProcessBlock`, `EndBlock`, `CleanBlock` |
| `ParamBlockAst` | `Attributes`, `Parameters` |
| `ParameterAst` | `Name`, `Attributes`, `DefaultValue` |
| `NamedBlockAst` | `BlockKind`, `Unnamed`, `Statements`, `Traps` |
| `StatementBlockAst` | `Statements`, `Traps` |
| `AttributeAst` | `TypeName`, `PositionalArguments`, `NamedArguments` |
| `NamedAttributeArgumentAst` | `ArgumentName`, `Argument`, `ExpressionOmitted` |
| `TypeConstraintAst` | `TypeName` |
| `PipelineAst` | `PipelineElements`, `Background` |
| `PipelineChainAst` | `LhsPipelineChain`, `RhsPipeline`, `Operator`, `Background` |
| `AssignmentStatementAst` | `Left`, `Operator`, `Right` |
| `CommandAst` | `CommandElements`, `InvocationOperator`, `Redirections` |
| `CommandExpressionAst` | `Expression`, `Redirections` |
| `CommandParameterAst` | `ParameterName`, `Argument` |
| `FileRedirectionAst` | `FromStream`, `Location`, `Append` |
| `MergingRedirectionAst` | `FromStream`, `ToStream` |
| `IfStatementAst` | `Clauses`, `ElseClause` |
| `SwitchStatementAst` | `Label`, `Condition`, `Flags`, `Clauses`, `Default` |
| `ForStatementAst` | `Label`, `Initializer`, `Condition`, `Iterator`, `Body` |
| `ForEachStatementAst` | `Label`, `Variable`, `Flags`, `ThrottleLimit`, `Condition`, `Body` |
| `WhileStatementAst`, `DoWhileStatementAst`, `DoUntilStatementAst` | `Label`, `Condition`, `Body` |
| `TryStatementAst` | `Body`, `CatchClauses`, `Finally` |
| `CatchClauseAst` | `CatchTypes`, `IsCatchAll`, `Body` |
| `TrapStatementAst` | `TrapType`, `Body` |
| `BreakStatementAst`, `ContinueStatementAst` | `Label` |
| `ReturnStatementAst`, `ExitStatementAst` | `Pipeline` |
| `ThrowStatementAst` | `Pipeline`, `IsRethrow` |
| `FunctionDefinitionAst` | `Name`, `IsFilter`, `IsWorkflow`, `Parameters`, `Body` |
| `TypeDefinitionAst` | `Name`, `Attributes`, `BaseTypes`, `Members`, `IsClass`, `IsEnum`, `IsInterface` |
| `PropertyMemberAst` | `Name`, `Attributes`, `PropertyType`, `InitialValue`, `IsHidden`, `IsStatic` |
| `FunctionMemberAst` | `Name`, `ReturnType`, `Attributes`, `Parameters`, `Body`, `IsConstructor`, `IsHidden`, `IsStatic` |
| `UsingStatementAst` | `UsingStatementKind`, `Name`, `Alias`, `ModuleSpecification` |
| `DataStatementAst` | `Variable`, `CommandsAllowed`, `Body` |
| `ConstantExpressionAst` | `StaticType`, `Value` |
| `StringConstantExpressionAst` | `StaticType`, `StringConstantType`, `Value` |
| `ExpandableStringExpressionAst` | `StringConstantType`, `Value`, `NestedExpressions` |
| `VariableExpressionAst` | `VariablePath`, `Splatted` |
| `TypeExpressionAst` | `TypeName` |
| `ConvertExpressionAst` | `TypeConstraint`, `Child` |
| `AttributedExpressionAst` | `Attribute`, `Child` |
| `BinaryExpressionAst` | `Operator`, `Left`, `Right` |
| `UnaryExpressionAst` | `TokenKind`, `Child` |
| `TernaryExpressionAst` | `Condition`, `IfTrue`, `IfFalse` |
| `MemberExpressionAst` | `Expression`, `Member`, `Static`, `NullConditional` |
| `InvokeMemberExpressionAst` | `Expression`, `Member`, `Arguments`, `GenericTypeArguments`, `Static`, `NullConditional` |
| `IndexExpressionAst` | `Target`, `Index`, `NullConditional` |
| `ArrayExpressionAst`, `SubExpressionAst` | `SubExpression` |
| `ArrayLiteralAst` | `Elements` |
| `HashtableAst` | `KeyValuePairs` |
| `ScriptBlockExpressionAst` | `ScriptBlock` |
| `ParenExpressionAst` | `Pipeline` |
| `UsingExpressionAst` | `SubExpression` |
| `ErrorStatementAst`, `ErrorExpressionAst` | `NestedAst` |

Differences from the object model of PowerShell, made so that both sides
produce the same document:

* `ConvertExpressionAst.Type` is named `TypeConstraint`, because `Type` is
  the member that names the node class;
* the attributes before `param` are in `ParamBlockAst.Attributes`, as in
  PowerShell; `ScriptBlockAst` has no attribute list;
* the base constructor call of a class constructor (`: base(1)`) is kept in
  the tree of this crate but is not part of the document;
* `ScriptRequirements`, `Extent`, `Parent` and the static types of
  parameters and variables are not part of the document.

## Module manifests

`parse_data` reads a `.psd1` file without running code. It accepts a
hashtable, an array, strings, numbers and `$true`, `$false`, `$null`, and
rejects every other construct with the error identifier
`InvalidManifestExpression`.

## Tests

* unit tests in each module;
* `tests/parser.rs`: inputs with the expected shape of the tree or the
  expected error identifiers;
* `tests/ast_oracle.rs`: pairs `tests/ps/ast/*.ps1` and `*.ast.json`, the
  tree PowerShell builds for the script, compared with `ast_to_json`. The
  expected files are written by `tools/ps-oracle/record-ast.ps1`; scripts
  without an expected file are listed in `tests/ps/ast/pending.toml`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
