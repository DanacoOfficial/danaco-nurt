// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::tests::parser
// Responsibility:   Parser tests: inputs with the expected shape of the tree or the expected errors.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parser tests. Every case names a source text, fragments that the compact
//! JSON of the tree must contain and the exact list of error identifiers.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

use nurt_ps_syntax::{TokenKind, ast_to_json, parse_file, parse_input, tokenize};

struct Case {
    source: &'static str,
    has: &'static [&'static str],
    errors: &'static [&'static str],
}

macro_rules! case {
    ($source:expr, [$($has:expr),* $(,)?], [$($error:expr),* $(,)?]) => {
        Case {
            source: $source,
            has: &[$($has),*],
            errors: &[$($error),*],
        }
    };
}

const COMMANDS: &[Case] = &[
    case!(
        "Get-ChildItem",
        [
            r#""Type":"CommandAst""#,
            r#""StringConstantType":"BareWord","Value":"Get-ChildItem""#,
            r#""InvocationOperator":"Unknown""#
        ],
        []
    ),
    case!(
        "Get-ChildItem -Path foo.txt",
        [
            r#""ParameterName":"Path","Argument":null"#,
            r#""StringConstantType":"BareWord","Value":"foo.txt""#
        ],
        []
    ),
    case!(
        "Get-Item -Name:x",
        [
            r#""ParameterName":"Name","Argument":{"Type":"StringConstantExpressionAst""#,
            r#""Value":"x""#
        ],
        []
    ),
    case!(
        "echo hello world",
        [r#""Value":"hello""#, r#""Value":"world""#],
        []
    ),
    case!(
        "echo 'a b'",
        [r#""StringConstantType":"SingleQuoted","Value":"a b""#],
        []
    ),
    case!(
        "echo \"a b\"",
        [r#""StringConstantType":"DoubleQuoted","Value":"a b""#],
        []
    ),
    case!(
        "echo \"x $y z\"",
        [
            r#""Type":"ExpandableStringExpressionAst""#,
            r#""Value":"x $y z""#,
            r#""NestedExpressions":[{"Type":"VariableExpressionAst","VariablePath":"y","Splatted":false}]"#
        ],
        []
    ),
    case!(
        "echo $a.Length",
        [r#""Type":"MemberExpressionAst""#, r#""Value":"Length""#],
        []
    ),
    case!(
        "git commit -m \"msg\"",
        [
            r#""ParameterName":"m""#,
            r#""StringConstantType":"DoubleQuoted","Value":"msg""#
        ],
        []
    ),
    case!(
        "& 'x.exe' /a",
        [
            r#""InvocationOperator":"Ampersand""#,
            r#""StringConstantType":"SingleQuoted","Value":"x.exe""#,
            r#""Value":"/a""#
        ],
        []
    ),
    case!(
        ". ./script.ps1",
        [r#""InvocationOperator":"Dot""#, r#""Value":"./script.ps1""#],
        []
    ),
    case!(
        "foo --% a b",
        [r#""ParameterName":"-%""#, r#""Value":"a b""#],
        []
    ),
    case!(
        "foo -Verbose:$false",
        [
            r#""ParameterName":"Verbose","Argument":{"Type":"VariableExpressionAst","VariablePath":"false""#
        ],
        []
    ),
    case!(
        "foo 1,2,3",
        [
            r#""Type":"ArrayLiteralAst""#,
            r#""StaticType":"System.Int32","Value":3"#
        ],
        []
    ),
    case!(
        "foo > out.txt",
        [
            r#""Type":"FileRedirectionAst","FromStream":"Output""#,
            r#""Append":false"#,
            r#""Value":"out.txt""#
        ],
        []
    ),
    case!(
        "foo 2>&1",
        [r#""Type":"MergingRedirectionAst","FromStream":"Error","ToStream":"Output""#],
        []
    ),
    case!(
        "foo *>> log",
        [r#""FromStream":"All""#, r#""Append":true"#],
        []
    ),
    case!(
        "foo @args",
        [r#""VariablePath":"args","Splatted":true"#],
        []
    ),
    case!("foo $(bar)", [r#""Type":"SubExpressionAst""#], []),
    case!(
        "foo (1+2)",
        [r#""Type":"ParenExpressionAst""#, r#""Operator":"Plus""#],
        []
    ),
    case!("foo { 1 }", [r#""Type":"ScriptBlockExpressionAst""#], []),
    case!("foo @{a=1}", [r#""Type":"HashtableAst""#], []),
    case!(
        "foo -a -b",
        [r#""ParameterName":"a""#, r#""ParameterName":"b""#],
        []
    ),
    case!(
        "foo [int]",
        [r#""Type":"TypeExpressionAst","TypeName":"int""#],
        []
    ),
    case!("foo a.b.c", [r#""Value":"a.b.c""#], []),
    case!("foo ~/x", [r#""Value":"~/x""#], []),
    case!("foo -5", [r#""StaticType":"System.Int32","Value":-5"#], []),
    case!("foo $a.b.c", [r#""Type":"MemberExpressionAst""#], []),
    case!("foo $a[0]", [r#""Type":"IndexExpressionAst""#], []),
    case!("foo; bar", [r#""Value":"foo""#, r#""Value":"bar""#], []),
    case!(
        "foo $HOME/x",
        [
            r#""Type":"ExpandableStringExpressionAst""#,
            r#""VariablePath":"HOME""#
        ],
        []
    ),
];

const OPERATORS: &[Case] = &[
    case!(
        "1 + 2",
        [
            r#""Operator":"Plus","Left":{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":1},"Right":{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":2}"#
        ],
        []
    ),
    case!("1 - 2", [r#""Operator":"Minus""#], []),
    case!("2 * 3", [r#""Operator":"Multiply""#], []),
    case!("6 / 3", [r#""Operator":"Divide""#], []),
    case!("7 % 4", [r#""Operator":"Rem""#], []),
    case!(
        "1 + 2 * 3",
        [
            r#""Operator":"Plus","Left":{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":1},"Right":{"Type":"BinaryExpressionAst","Operator":"Multiply""#
        ],
        []
    ),
    case!(
        "2 * 3 + 4",
        [r#""Operator":"Plus","Left":{"Type":"BinaryExpressionAst","Operator":"Multiply""#],
        []
    ),
    case!(
        "(1 + 2) * 3",
        [
            r#""Operator":"Multiply","Left":{"Type":"ParenExpressionAst","Pipeline":{"Type":"PipelineAst""#
        ],
        []
    ),
    case!("1 -eq 2", [r#""Operator":"Ieq""#], []),
    case!("1 -ne 2", [r#""Operator":"Ine""#], []),
    case!("1 -gt 2", [r#""Operator":"Igt""#], []),
    case!("1 -ge 2", [r#""Operator":"Ige""#], []),
    case!("1 -lt 2", [r#""Operator":"Ilt""#], []),
    case!("1 -le 2", [r#""Operator":"Ile""#], []),
    case!("$a -ceq 'x'", [r#""Operator":"Ceq""#], []),
    case!("$a -ieq 'x'", [r#""Operator":"Ieq""#], []),
    case!("'a' -like 'a*'", [r#""Operator":"Ilike""#], []),
    case!("'a' -notlike 'b*'", [r#""Operator":"Inotlike""#], []),
    case!("'a' -match 'a'", [r#""Operator":"Imatch""#], []),
    case!("'a' -notmatch 'b'", [r#""Operator":"Inotmatch""#], []),
    case!("'a' -cmatch 'A'", [r#""Operator":"Cmatch""#], []),
    case!(
        "'a' -replace 'a','b'",
        [
            r#""Operator":"Ireplace""#,
            r#""Right":{"Type":"ArrayLiteralAst""#
        ],
        []
    ),
    case!("1,2 -contains 1", [r#""Operator":"Icontains""#], []),
    case!("1,2 -notcontains 3", [r#""Operator":"Inotcontains""#], []),
    case!("1 -in 1,2", [r#""Operator":"Iin""#], []),
    case!("1 -notin 1,2", [r#""Operator":"Inotin""#], []),
    case!("'a,b' -split ','", [r#""Operator":"Isplit""#], []),
    case!("'a','b' -join ','", [r#""Operator":"Join""#], []),
    case!(
        "$a -is [int]",
        [
            r#""Operator":"Is""#,
            r#""Right":{"Type":"TypeExpressionAst","TypeName":"int"}"#
        ],
        []
    ),
    case!("$a -isnot [string]", [r#""Operator":"IsNot""#], []),
    case!("$a -as [int]", [r#""Operator":"As""#], []),
    case!("$a -and $b", [r#""Operator":"And""#], []),
    case!("$a -or $b", [r#""Operator":"Or""#], []),
    case!("$a -xor $b", [r#""Operator":"Xor""#], []),
    case!("$a -band 1", [r#""Operator":"Band""#], []),
    case!("$a -bor 1", [r#""Operator":"Bor""#], []),
    case!("$a -bxor 1", [r#""Operator":"Bxor""#], []),
    case!("1 -shl 2", [r#""Operator":"Shl""#], []),
    case!("8 -shr 2", [r#""Operator":"Shr""#], []),
    case!(
        "$a -and $b -or $c",
        [r#""Operator":"Or","Left":{"Type":"BinaryExpressionAst","Operator":"And""#],
        []
    ),
    case!(
        "1 + 2 -eq 3",
        [r#""Operator":"Ieq","Left":{"Type":"BinaryExpressionAst","Operator":"Plus""#],
        []
    ),
    case!(
        "-not $a",
        [r#""Type":"UnaryExpressionAst","TokenKind":"Not""#],
        []
    ),
    case!("!$a", [r#""TokenKind":"Exclaim""#], []),
    case!("-bnot 5", [r#""TokenKind":"Bnot""#], []),
    case!("+$a", [r#""TokenKind":"Plus""#], []),
    case!("-$a", [r#""TokenKind":"Minus""#], []),
    case!(
        "-not $a -eq $b",
        [r#""Operator":"Ieq","Left":{"Type":"UnaryExpressionAst","TokenKind":"Not""#],
        []
    ),
    case!("++$i", [r#""TokenKind":"PlusPlus""#], []),
    case!("--$i", [r#""TokenKind":"MinusMinus""#], []),
    case!("$i++", [r#""TokenKind":"PostfixPlusPlus""#], []),
    case!("$i--", [r#""TokenKind":"PostfixMinusMinus""#], []),
    case!(",1", [r#""TokenKind":"Comma""#], []),
    case!("-split 'a b'", [r#""TokenKind":"Isplit""#], []),
    case!(
        "-join 'a','b'",
        [
            r#""TokenKind":"Join""#,
            r#""Child":{"Type":"ArrayLiteralAst""#
        ],
        []
    ),
    case!(
        "1,2,3",
        [
            r#""Type":"ArrayLiteralAst","Elements":[{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":1},{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":2},{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":3}]"#
        ],
        []
    ),
    case!("1..5", [r#""Operator":"DotDot""#], []),
    case!("$a..$b", [r#""Operator":"DotDot""#], []),
    case!(
        "'{0:N2}' -f 3.14159",
        [
            r#""Operator":"Format""#,
            r#""StaticType":"System.Double","Value":3.14159"#
        ],
        []
    ),
    case!("$a ? 1 : 2", [r#""Type":"TernaryExpressionAst""#], []),
    case!(
        "$a ? 1 : $b ? 2 : 3",
        [r#""IfFalse":{"Type":"TernaryExpressionAst""#],
        []
    ),
    case!("$a ?? $b", [r#""Operator":"QuestionQuestion""#], []),
    case!(
        "$a ?? $b ?? $c",
        [
            r#""Operator":"QuestionQuestion","Left":{"Type":"VariableExpressionAst","VariablePath":"a","Splatted":false},"Right":{"Type":"BinaryExpressionAst","Operator":"QuestionQuestion""#
        ],
        []
    ),
    case!("1 +\n2", [r#""Operator":"Plus""#], []),
    case!("\"a\" + \"b\"", [r#""Operator":"Plus""#], []),
    case!("$a -eq $null", [r#""VariablePath":"null""#], []),
    case!(
        "1..3 | foo",
        [r#""Type":"CommandExpressionAst""#, r#""Type":"CommandAst""#],
        []
    ),
    case!("$a -lt 1 -and $a -gt 0", [r#""Operator":"And""#], []),
    case!("1 -eq 1 # comment", [r#""Operator":"Ieq""#], []),
    case!("[int]-1", [r#""Type":"ConvertExpressionAst""#], []),
];

const MEMBERS: &[Case] = &[
    case!(
        "$a.b",
        [
            r#""Type":"MemberExpressionAst","Expression":{"Type":"VariableExpressionAst","VariablePath":"a","Splatted":false},"Member":{"Type":"StringConstantExpressionAst","StaticType":"System.String","StringConstantType":"BareWord","Value":"b"},"Static":false,"NullConditional":false"#
        ],
        []
    ),
    case!(
        "$a.b.c",
        [r#""Expression":{"Type":"MemberExpressionAst""#],
        []
    ),
    case!(
        "$a.b()",
        [r#""Type":"InvokeMemberExpressionAst""#, r#""Arguments":[]"#],
        []
    ),
    case!(
        "$a.b(1, 2)",
        [r#""Arguments":[{"Type":"ConstantExpressionAst""#],
        []
    ),
    case!("$a::b", [r#""Static":true"#], []),
    case!(
        "[math]::Pi",
        [
            r#""Type":"TypeExpressionAst","TypeName":"math""#,
            r#""Static":true"#
        ],
        []
    ),
    case!(
        "[int]::MaxValue",
        [r#""Value":"MaxValue""#, r#""Static":true"#],
        []
    ),
    case!(
        "[math]::Max(1, 2)",
        [
            r#""Type":"InvokeMemberExpressionAst""#,
            r#""Static":true"#,
            r#""Value":2"#
        ],
        []
    ),
    case!(
        "[System.Collections.Generic.List[string]]::new()",
        [r#""TypeName":"System.Collections.Generic.List[string]""#],
        []
    ),
    case!(
        "$x.Method[string]($a)",
        [r#""GenericTypeArguments":["string"]"#],
        []
    ),
    case!("${a}?.Name", [r#""NullConditional":true"#], []),
    case!(
        "${a}?[0]",
        [
            r#""Type":"IndexExpressionAst""#,
            r#""NullConditional":true"#
        ],
        []
    ),
    case!(
        "$a[0]",
        [
            r#""Type":"IndexExpressionAst","Target":{"Type":"VariableExpressionAst","VariablePath":"a","Splatted":false},"Index":{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":0}"#
        ],
        []
    ),
    case!("$a[1,2]", [r#""Index":{"Type":"ArrayLiteralAst""#], []),
    case!(
        "$a[$i].Name",
        [r#""Expression":{"Type":"IndexExpressionAst""#],
        []
    ),
    case!("$h['k']", [r#""Value":"k""#], []),
    case!(
        "(1,2)[0]",
        [r#""Type":"IndexExpressionAst","Target":{"Type":"ParenExpressionAst""#],
        []
    ),
    case!(
        "$a.$b",
        [r#""Member":{"Type":"VariableExpressionAst","VariablePath":"b""#],
        []
    ),
    case!("$a.'b c'", [r#""Value":"b c""#], []),
    case!(
        "(Get-Date).Year",
        [r#""Type":"ParenExpressionAst""#, r#""Value":"Year""#],
        []
    ),
    case!(
        "$(1).ToString()",
        [r#""Type":"InvokeMemberExpressionAst""#],
        []
    ),
    case!("$a.class", [r#""Value":"class""#], []),
];

const CASTS: &[Case] = &[
    case!(
        "[int]'5'",
        [
            r#""Type":"ConvertExpressionAst","TypeConstraint":{"Type":"TypeConstraintAst","TypeName":"int"},"Child":{"Type":"StringConstantExpressionAst""#
        ],
        []
    ),
    case!("[int[]]$a", [r#""TypeName":"int[]""#], []),
    case!(
        "[string]$a + 1",
        [r#""Operator":"Plus","Left":{"Type":"ConvertExpressionAst""#],
        []
    ),
    case!(
        "[pscustomobject]@{a=1}",
        [r#""Child":{"Type":"HashtableAst""#],
        []
    ),
    case!(
        "[scriptblock]{ 1 }",
        [r#""Child":{"Type":"ScriptBlockExpressionAst""#],
        []
    ),
    case!(
        "[int][char]'a'",
        [r#""Child":{"Type":"ConvertExpressionAst""#],
        []
    ),
    case!(
        "[ValidateNotNull()][int]$x = 1",
        [
            r#""Type":"AttributedExpressionAst","Attribute":{"Type":"AttributeAst","TypeName":"ValidateNotNull""#
        ],
        []
    ),
    case!(
        "[int]$x = 5",
        [r#""Type":"AssignmentStatementAst","Left":{"Type":"ConvertExpressionAst""#],
        []
    ),
    case!("[string[]]$a", [r#""TypeName":"string[]""#], []),
    case!("[ordered]@{}", [r#""Type":"ConvertExpressionAst""#], []),
];

const NUMBERS: &[Case] = &[
    case!("42", [r#""StaticType":"System.Int32","Value":42"#], []),
    case!("0x1F", [r#""StaticType":"System.Int32","Value":31"#], []),
    case!(
        "0xFFFFFFFF",
        [r#""StaticType":"System.Int32","Value":-1"#],
        []
    ),
    case!("0b101", [r#""StaticType":"System.Int32","Value":5"#], []),
    case!("1kb", [r#""StaticType":"System.Int32","Value":1024"#], []),
    case!(
        "2mb",
        [r#""StaticType":"System.Int32","Value":2097152"#],
        []
    ),
    case!(
        "3gb",
        [r#""StaticType":"System.Int64","Value":3221225472"#],
        []
    ),
    case!(
        "2147483648",
        [r#""StaticType":"System.Int64","Value":2147483648"#],
        []
    ),
    case!("1.5", [r#""StaticType":"System.Double","Value":1.5"#], []),
    case!(".5", [r#""StaticType":"System.Double","Value":0.5"#], []),
    case!("1e3", [r#""StaticType":"System.Double","Value":1000"#], []),
    case!("1.5d", [r#""StaticType":"System.Decimal","Value":1.5"#], []),
    case!(
        "10n",
        [r#""StaticType":"System.Numerics.BigInteger","Value":10"#],
        []
    ),
    case!("5u", [r#""StaticType":"System.UInt32","Value":5"#], []),
    case!("7ul", [r#""StaticType":"System.UInt64","Value":7"#], []),
    case!("10l", [r#""StaticType":"System.Int64","Value":10"#], []),
    case!("1y", [r#""StaticType":"System.SByte","Value":1"#], []),
    case!("255uy", [r#""StaticType":"System.Byte","Value":255"#], []),
    case!("5s", [r#""StaticType":"System.Int16","Value":5"#], []),
    case!("5us", [r#""StaticType":"System.UInt16","Value":5"#], []),
    case!("-5", [r#""StaticType":"System.Int32","Value":-5"#], []),
    case!("-1kb", [r#""Value":-1024"#], []),
    case!(
        "-2147483648",
        [r#""StaticType":"System.Int32","Value":-2147483648"#],
        []
    ),
    case!(
        "1 -eq 1abc",
        [r#""Type":"ErrorExpressionAst""#],
        ["BadNumericConstant"]
    ),
    case!(
        "256uy -eq 1",
        [r#""Type":"ErrorExpressionAst""#],
        ["BadNumericConstant"]
    ),
];

const STRINGS: &[Case] = &[
    case!(
        "'it''s'",
        [r#""StringConstantType":"SingleQuoted","Value":"it's""#],
        []
    ),
    case!(
        "''",
        [r#""StringConstantType":"SingleQuoted","Value":"""#],
        []
    ),
    case!(
        "\"a`tb\"",
        [r#""StringConstantType":"DoubleQuoted","Value":"a\tb""#],
        []
    ),
    case!("\"a`nb\"", [r#""Value":"a\nb""#], []),
    case!("\"say \"\"hi\"\"\"", [r#""Value":"say \"hi\"""#], []),
    case!("\"`u{41}\"", [r#""Value":"A""#], []),
    case!(
        "\"cost `$5\"",
        [r#""StringConstantType":"DoubleQuoted","Value":"cost $5""#],
        []
    ),
    case!(
        "@'\nline1\nline2\n'@",
        [r#""StringConstantType":"SingleQuotedHereString","Value":"line1\nline2""#],
        []
    ),
    case!(
        "@\"\nHello $name\n\"@",
        [
            r#""Type":"ExpandableStringExpressionAst","StringConstantType":"DoubleQuotedHereString","Value":"Hello $name""#,
            r#""VariablePath":"name""#
        ],
        []
    ),
    case!(
        "\"$(1+2)\"",
        [r#""NestedExpressions":[{"Type":"SubExpressionAst""#],
        []
    ),
    case!("\"${a b}\"", [r#""VariablePath":"a b""#], []),
    case!(
        "\"a $x b $y\"",
        [r#""VariablePath":"x""#, r#""VariablePath":"y""#],
        []
    ),
    case!("\"$env:HOME/x\"", [r#""VariablePath":"env:HOME""#], []),
    case!("'a' + 'b'", [r#""Operator":"Plus""#], []),
    case!(
        "@'\n'@",
        [r#""StringConstantType":"SingleQuotedHereString","Value":"""#],
        []
    ),
    case!(
        "\u{2018}a\u{2019}",
        [r#""StringConstantType":"SingleQuoted","Value":"a""#],
        []
    ),
    case!(
        "\u{201C}a\u{201D}",
        [r#""StringConstantType":"DoubleQuoted","Value":"a""#],
        []
    ),
    case!("1 \u{2013}eq 1", [r#""Operator":"Ieq""#], []),
];

const VARIABLES: &[Case] = &[
    case!(
        "$x",
        [r#""Type":"VariableExpressionAst","VariablePath":"x","Splatted":false"#],
        []
    ),
    case!("$env:PATH", [r#""VariablePath":"env:PATH""#], []),
    case!("$global:x", [r#""VariablePath":"global:x""#], []),
    case!("$script:y", [r#""VariablePath":"script:y""#], []),
    case!("${a b}", [r#""VariablePath":"a b""#], []),
    case!("$$", [r#""VariablePath":"$""#], []),
    case!("$?", [r#""VariablePath":"?""#], []),
    case!("$^", [r#""VariablePath":"^""#], []),
    case!("$_", [r#""VariablePath":"_""#], []),
    case!("$true", [r#""VariablePath":"true""#], []),
    case!("$using:x", [r#""Type":"UsingExpressionAst""#], []),
    case!("@args", [r#""Splatted":true"#], []),
    case!(
        "$x = 5",
        [
            r#""Type":"AssignmentStatementAst","Left":{"Type":"VariableExpressionAst","VariablePath":"x","Splatted":false},"Operator":"Equals","Right":{"Type":"PipelineAst""#
        ],
        []
    ),
    case!("$x += 1", [r#""Operator":"PlusEquals""#], []),
    case!("$x -= 1", [r#""Operator":"MinusEquals""#], []),
    case!("$x *= 2", [r#""Operator":"MultiplyEquals""#], []),
    case!("$x /= 2", [r#""Operator":"DivideEquals""#], []),
    case!("$x %= 2", [r#""Operator":"RemainderEquals""#], []),
    case!("$x ??= 2", [r#""Operator":"QuestionQuestionEquals""#], []),
    case!("$a, $b = 1, 2", [r#""Left":{"Type":"ArrayLiteralAst""#], []),
    case!(
        "$x = $y = 1",
        [r#""Right":{"Type":"AssignmentStatementAst""#],
        []
    ),
    case!(
        "$x = Get-Date | foo",
        [r#""Right":{"Type":"PipelineAst""#, r#""Type":"CommandAst""#],
        []
    ),
    case!(
        "$x = if ($c) { 1 } else { 2 }",
        [r#""Right":{"Type":"IfStatementAst""#],
        []
    ),
    case!("$a.b = 1", [r#""Left":{"Type":"MemberExpressionAst""#], []),
    case!("$a[0] = 1", [r#""Left":{"Type":"IndexExpressionAst""#], []),
    case!("$x = @(1, 2)", [r#""Type":"ArrayExpressionAst""#], []),
    case!("$x = { 1 }", [r#""Type":"ScriptBlockExpressionAst""#], []),
];

const COLLECTIONS: &[Case] = &[
    case!(
        "@()",
        [
            r#""Type":"ArrayExpressionAst","SubExpression":{"Type":"StatementBlockAst","Statements":[],"Traps":[]}"#
        ],
        []
    ),
    case!(
        "@(1,2)",
        [
            r#""Type":"ArrayExpressionAst""#,
            r#""Type":"ArrayLiteralAst""#
        ],
        []
    ),
    case!("@{}", [r#""Type":"HashtableAst","KeyValuePairs":[]"#], []),
    case!(
        "@{a=1;b=2}",
        [
            r#""Type":"HashtableAst","KeyValuePairs":[{"Item1":{"Type":"StringConstantExpressionAst","StaticType":"System.String","StringConstantType":"BareWord","Value":"a"},"Item2":{"Type":"PipelineAst""#
        ],
        []
    ),
    case!(
        "@{ a = 1; 'b c' = 2; \"d\" = 3 }",
        [r#""Value":"b c""#, r#""Value":"d""#],
        []
    ),
    case!(
        "@{ 1 = 'x' }",
        [r#""Item1":{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":1}"#],
        []
    ),
    case!(
        "@{\n  a = 1\n  b = 2\n}",
        [r#""Value":"a""#, r#""Value":"b""#],
        []
    ),
    case!(
        "@{ a = if ($x) { 1 } else { 2 } }",
        [r#""Item2":{"Type":"IfStatementAst""#],
        []
    ),
    case!(
        "@{ a = @{ b = 1 } }",
        [r#""Item2":{"Type":"PipelineAst""#, r#""Value":"b""#],
        []
    ),
    case!(
        "@{ $k = 1 }",
        [r#""Item1":{"Type":"VariableExpressionAst","VariablePath":"k""#],
        []
    ),
    case!(
        "{ param($a) $a }",
        [
            r#""Type":"ScriptBlockExpressionAst""#,
            r#""ParamBlock":{"Type":"ParamBlockAst""#
        ],
        []
    ),
    case!("$(1; 2)", [r#""Type":"SubExpressionAst""#], []),
    case!("(1)", [r#""Type":"ParenExpressionAst""#], []),
    case!(
        "(Get-Date)",
        [r#""Type":"ParenExpressionAst""#, r#""Type":"CommandAst""#],
        []
    ),
    case!("( $a -eq 1 )", [r#""Operator":"Ieq""#], []),
];

const STATEMENTS: &[Case] = &[
    case!(
        "if ($a) { 1 } elseif ($b) { 2 } else { 3 }",
        [
            r#""Type":"IfStatementAst""#,
            r#""ElseClause":{"Type":"StatementBlockAst""#,
            r#""Item1":{"Type":"PipelineAst""#
        ],
        []
    ),
    case!(
        "if ($a) { 1 }\nelse { 2 }",
        [r#""ElseClause":{"Type":"StatementBlockAst""#],
        []
    ),
    case!(
        "if ($a)\n{\n  1\n}",
        [
            r#""Type":"IfStatementAst","Clauses":[{"Item1""#,
            r#""ElseClause":null"#
        ],
        []
    ),
    case!(
        "while ($i -lt 3) { $i++ }",
        [r#""Type":"WhileStatementAst","Label":null"#],
        []
    ),
    case!(
        "do { $i++ } while ($i -lt 3)",
        [r#""Type":"DoWhileStatementAst""#],
        []
    ),
    case!(
        "do { $i++ } until ($i -ge 3)",
        [r#""Type":"DoUntilStatementAst""#],
        []
    ),
    case!(
        "for ($i = 0; $i -lt 3; $i++) { $i }",
        [
            r#""Type":"ForStatementAst""#,
            r#""Initializer":{"Type":"AssignmentStatementAst""#
        ],
        []
    ),
    case!(
        "for (;;) { break }",
        [r#""Initializer":null,"Condition":null,"Iterator":null"#],
        []
    ),
    case!(
        "foreach ($x in 1..3) { $x }",
        [
            r#""Type":"ForEachStatementAst""#,
            r#""Variable":{"Type":"VariableExpressionAst","VariablePath":"x""#,
            r#""Operator":"DotDot""#
        ],
        []
    ),
    case!(
        ":outer foreach ($i in 1..2) { break outer }",
        [
            r#""Label":"outer""#,
            r#""Type":"BreakStatementAst","Label":{"Type":"StringConstantExpressionAst""#
        ],
        []
    ),
    case!(
        "switch ($x) { 1 { 'a' } default { 'b' } }",
        [
            r#""Type":"SwitchStatementAst""#,
            r#""Flags":"None""#,
            r#""Item1":{"Type":"ConstantExpressionAst""#,
            r#""Default":{"Type":"StatementBlockAst""#
        ],
        []
    ),
    case!(
        "switch -regex ($x) { 'a' { 1 } }",
        [r#""Flags":"Regex""#],
        []
    ),
    case!(
        "switch -wildcard -casesensitive ($x) { 'a*' { 1 } }",
        [r#""Flags":"Wildcard, CaseSensitive""#],
        []
    ),
    case!(
        "switch -file $f { default { 1 } }",
        [r#""Flags":"File""#],
        []
    ),
    case!(
        "switch ($x)\n{\n  'a' { 1 }\n  'b' { 2 }\n}",
        [r#""Value":"a""#, r#""Value":"b""#],
        []
    ),
    case!(
        "try { 1 } catch [System.IO.IOException] { 2 } catch { 3 } finally { 4 }",
        [
            r#""Type":"TryStatementAst""#,
            r#""CatchTypes":[{"Type":"TypeConstraintAst","TypeName":"System.IO.IOException"}],"IsCatchAll":false"#,
            r#""CatchTypes":[],"IsCatchAll":true"#,
            r#""Finally":{"Type":"StatementBlockAst""#
        ],
        []
    ),
    case!("try { 1 }\ncatch { 2 }", [r#""Type":"CatchClauseAst""#], []),
    case!("try { 1 } finally { 2 }", [r#""CatchClauses":[]"#], []),
    case!(
        "trap { 1 }",
        [r#""Statements":[],"Traps":[{"Type":"TrapStatementAst","TrapType":null"#],
        []
    ),
    case!(
        "trap [Exception] { 1 }",
        [r#""TrapType":{"Type":"TypeConstraintAst","TypeName":"Exception"}"#],
        []
    ),
    case!(
        "function Get-Foo { param($a) $a }",
        [
            r#""Type":"FunctionDefinitionAst","Name":"Get-Foo","IsFilter":false"#,
            r#""ParamBlock":{"Type":"ParamBlockAst""#
        ],
        []
    ),
    case!(
        "function f($x, $y = 2) { }",
        [
            r#""Parameters":[{"Type":"ParameterAst""#,
            r#""DefaultValue":{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":2}"#
        ],
        []
    ),
    case!("filter f { $_ }", [r#""IsFilter":true"#], []),
    case!(
        "function f { begin { 1 } process { 2 } end { 3 } }",
        [
            r#""BeginBlock":{"Type":"NamedBlockAst","BlockKind":"Begin","Unnamed":false"#,
            r#""ProcessBlock":{"Type":"NamedBlockAst","BlockKind":"Process""#,
            r#""EndBlock":{"Type":"NamedBlockAst","BlockKind":"End","Unnamed":false"#
        ],
        []
    ),
    case!(
        "return 1",
        [r#""Type":"ReturnStatementAst","Pipeline":{"Type":"PipelineAst""#],
        []
    ),
    case!(
        "return",
        [r#""Type":"ReturnStatementAst","Pipeline":null"#],
        []
    ),
    case!(
        "throw 'x'",
        [r#""Type":"ThrowStatementAst""#, r#""IsRethrow":false"#],
        []
    ),
    case!("throw", [r#""IsRethrow":true"#], []),
    case!("exit 3", [r#""Type":"ExitStatementAst""#], []),
    case!("break", [r#""Type":"BreakStatementAst","Label":null"#], []),
    case!(
        "continue",
        [r#""Type":"ContinueStatementAst","Label":null"#],
        []
    ),
    case!(
        "param([string]$Name = 'x', [int]$Count)",
        [
            r#""ParamBlock":{"Type":"ParamBlockAst","Attributes":[],"Parameters":[{"Type":"ParameterAst","Name":{"Type":"VariableExpressionAst","VariablePath":"Name","Splatted":false},"Attributes":[{"Type":"TypeConstraintAst","TypeName":"string"}],"DefaultValue":{"Type":"StringConstantExpressionAst","StaticType":"System.String","StringConstantType":"SingleQuoted","Value":"x"}}"#,
            r#""VariablePath":"Count""#
        ],
        []
    ),
    case!(
        "[CmdletBinding()]param($a)",
        [
            r#""Attributes":[{"Type":"AttributeAst","TypeName":"CmdletBinding","PositionalArguments":[],"NamedArguments":[]}]"#
        ],
        []
    ),
    case!(
        "param([Parameter(Mandatory=$true, Position=0)][string]$a)",
        [
            r#""ArgumentName":"Mandatory""#,
            r#""ExpressionOmitted":false"#,
            r#""ArgumentName":"Position""#
        ],
        []
    ),
    case!(
        "param([Parameter(Mandatory)]$a)",
        [r#""ExpressionOmitted":true"#],
        []
    ),
    case!(
        "param([ValidateSet('a','b')]$a)",
        [r#""PositionalArguments":[{"Type":"StringConstantExpressionAst""#],
        []
    ),
    case!(
        "param([string[]]$a = 'x','y')",
        [r#""DefaultValue":{"Type":"ArrayLiteralAst""#],
        []
    ),
    case!(
        "begin { 1 } process { 2 } end { 3 }",
        [
            r#""BeginBlock":{"Type":"NamedBlockAst""#,
            r#""EndBlock":{"Type":"NamedBlockAst""#
        ],
        []
    ),
    case!(
        "a && b",
        [r#""Type":"PipelineChainAst""#, r#""Operator":"AndAnd""#],
        []
    ),
    case!("a || b", [r#""Operator":"OrOr""#], []),
    case!(
        "a && b || c",
        [r#""LhsPipelineChain":{"Type":"PipelineChainAst""#],
        []
    ),
    case!("a &", [r#""Background":true"#], []),
    case!("a | b", [r#""Background":false"#], []),
    case!(
        "1; 2\n3",
        [r#""Value":1"#, r#""Value":2"#, r#""Value":3"#],
        []
    ),
    case!("# comment\nGet-Date", [r#""Value":"Get-Date""#], []),
    case!(
        "<# block\ncomment #> Get-Date",
        [r#""Value":"Get-Date""#],
        []
    ),
    case!(
        "data d { 'x' }",
        [r#""Type":"DataStatementAst","Variable":"d""#],
        []
    ),
    case!(
        "using namespace System.Collections.Generic",
        [
            r#""UsingStatements":[{"Type":"UsingStatementAst","UsingStatementKind":"Namespace""#,
            r#""Value":"System.Collections.Generic""#
        ],
        []
    ),
    case!(
        "using module Foo\nGet-Date",
        [r#""UsingStatementKind":"Module""#],
        []
    ),
    case!("foo `\n  -a 1", [r#""ParameterName":"a""#], []),
    case!(
        "if ($a) { if ($b) { 1 } }",
        [r#""Type":"IfStatementAst""#],
        []
    ),
    case!(
        "if ($a) { 1 } else { if ($b) { 2 } }",
        [r#""ElseClause""#],
        []
    ),
    case!(
        "function f { return 1 }",
        [r#""Type":"ReturnStatementAst""#],
        []
    ),
    case!(
        "foreach ($i in 1..3) { if ($i -eq 2) { continue } }",
        [r#""Type":"ContinueStatementAst""#],
        []
    ),
    case!(
        "'a' | % { $_ }",
        [r#""Value":"%""#, r#""VariablePath":"_""#],
        []
    ),
    case!("1 | foreach { $_ }", [r#""Value":"foreach""#], []),
];

const CLASSES: &[Case] = &[
    case!(
        "class A { [int]$X = 1; [string] Name() { return 'a' } }",
        [
            r#""Type":"TypeDefinitionAst","Name":"A""#,
            r#""IsClass":true"#,
            r#""Type":"PropertyMemberAst","Name":"X""#,
            r#""Type":"FunctionMemberAst","Name":"Name""#,
            r#""IsConstructor":false"#
        ],
        []
    ),
    case!("class A { A() { } }", [r#""IsConstructor":true"#], []),
    case!(
        "class B : A { B() : base() { } }",
        [
            r#""BaseTypes":[{"Type":"TypeConstraintAst","TypeName":"A"}]"#,
            r#""IsConstructor":true"#
        ],
        []
    ),
    case!(
        "class A { static [int] $S = 1; hidden $H }",
        [r#""IsStatic":true"#, r#""IsHidden":true"#],
        []
    ),
    case!(
        "class A {\n  [int]$X\n  [void] Do([int]$a) { }\n}",
        [
            r#""Type":"FunctionMemberAst","Name":"Do""#,
            r#""Type":"ParameterAst""#
        ],
        []
    ),
    case!(
        "class A : IComparable { }",
        [r#""TypeName":"IComparable""#],
        []
    ),
    case!(
        "enum Color { Red; Green = 2 }",
        [
            r#""Type":"TypeDefinitionAst","Name":"Color""#,
            r#""IsEnum":true"#,
            r#""Type":"PropertyMemberAst","Name":"Red""#,
            r#""InitialValue":{"Type":"ConstantExpressionAst","StaticType":"System.Int32","Value":2}"#
        ],
        []
    ),
    case!(
        "enum E : int { A\nB }",
        [
            r#""Name":"A""#,
            r#""Name":"B""#,
            r#""BaseTypes":[{"Type":"TypeConstraintAst","TypeName":"int"}]"#
        ],
        []
    ),
    case!(
        "[Flags()] enum E { A }",
        [r#""Attributes":[{"Type":"AttributeAst","TypeName":"Flags""#],
        []
    ),
    case!(
        "[Flags()]\nenum E { A = 1; B = 2 }",
        [r#""IsEnum":true"#],
        []
    ),
];

const FAILURES: &[Case] = &[
    case!("if ($x) {", [], ["MissingEndCurlyBrace"]),
    case!("\"abc", [], ["TerminatorExpectedAtEndOfString"]),
    case!("'abc", [], ["TerminatorExpectedAtEndOfString"]),
    case!("@'\nabc", [], ["IncompleteHereString"]),
    case!("<# abc", [], ["IncompleteComment"]),
    case!("1 +", [], ["MissingExpressionAfterOperator"]),
    case!("'a' -replace", [], ["MissingExpressionAfterOperator"]),
    case!("(1", [], ["MissingEndParenthesisInExpression"]),
    case!("$(1", [], ["MissingEndParenthesisInSubexpression"]),
    case!("@(1", [], ["MissingEndParenthesisInExpression"]),
    case!("@{a=1", [], ["MissingEndCurlyBrace"]),
    case!("{ 1", [], ["MissingEndCurlyBrace"]),
    case!("1 2", [], ["UnexpectedToken"]),
    case!(")", [], ["UnexpectedToken"]),
    case!("}", [], ["UnexpectedToken"]),
    case!("else { 1 }", [], ["UnexpectedToken"]),
    case!("$x = ", [], ["MissingExpressionAfterOperator"]),
    case!("1 = 2", [], ["InvalidLeftHandSide"]),
    case!("foo |", [], ["EmptyPipeElement"]),
    case!("[int", [], ["EndSquareBracketExpectedAtEndOfType"]),
    case!("try { 1 }", [], ["MissingCatchOrFinally"]),
    case!("function { }", [], ["MissingNameAfterKeyword"]),
    case!("foreach ($x) { }", [], ["MissingInInForeach"]),
    case!("if { }", [], ["MissingOpenParenthesisInIfStatement"]),
    case!("while ($true)", [], ["MissingStatementBlock"]),
    case!("do { }", [], ["MissingWhileOrUntilInDoWhile"]),
    case!("$a.", [], ["MissingPropertyName"]),
    case!("$a[]", [], ["MissingArrayIndexExpression"]),
    case!("@{ a }", [], ["MissingEqualsInHashLiteral"]),
    case!("foo > ", [], ["MissingFileSpecification"]),
    case!("echo 1 | 2", [], ["ExpressionsMustBeFirstInPipeline"]),
    case!("switch ($x) { 1 }", [], ["MissingStatementBlock"]),
    case!(
        "workflow w { }",
        [],
        ["WorkflowNotSupportedInPowerShellCore"]
    ),
    case!("1 }\n2", [], ["UnexpectedToken"]),
    case!("foo -Name:", [], ["ParameterRequiresArgument"]),
    case!("$x = 1; $y = ", [], ["MissingExpressionAfterOperator"]),
    case!("if ($a) { 1 } else", [], ["MissingStatementBlock"]),
    case!("class { }", [], ["MissingNameAfterKeyword"]),
    case!("using foo", [], ["InvalidUsingStatement"]),
    case!("param(", [], ["MissingEndParenthesisInParamBlock"]),
];

fn json(source: &str) -> String {
    ast_to_json(&parse_input(source))
}

fn error_ids(source: &str) -> Vec<String> {
    parse_input(source)
        .errors
        .iter()
        .map(|error| error.id.clone())
        .collect()
}

fn run(cases: &[Case]) -> bool {
    for case in cases {
        let text = json(case.source);
        for fragment in case.has {
            assert!(
                text.contains(fragment),
                "source {:?}: fragment {fragment} is missing from {text}",
                case.source
            );
        }
        let expected: Vec<String> = case.errors.iter().map(|id| (*id).to_owned()).collect();
        assert_eq!(error_ids(case.source), expected, "source {:?}", case.source);
    }
    true
}

#[test]
fn commands() {
    assert!(run(COMMANDS));
}

#[test]
fn operators() {
    assert!(run(OPERATORS));
}

#[test]
fn members_and_indexes() {
    assert!(run(MEMBERS));
}

#[test]
fn casts() {
    assert!(run(CASTS));
}

#[test]
fn numbers() {
    assert!(run(NUMBERS));
}

#[test]
fn strings() {
    assert!(run(STRINGS));
}

#[test]
fn variables_and_assignments() {
    assert!(run(VARIABLES));
}

#[test]
fn collections() {
    assert!(run(COLLECTIONS));
}

#[test]
fn statements() {
    assert!(run(STATEMENTS));
}

#[test]
fn classes_and_enums() {
    assert!(run(CLASSES));
}

#[test]
fn failures() {
    assert!(run(FAILURES));
}

#[test]
fn case_count_is_large_enough() {
    let total = COMMANDS.len()
        + OPERATORS.len()
        + MEMBERS.len()
        + CASTS.len()
        + NUMBERS.len()
        + STRINGS.len()
        + VARIABLES.len()
        + COLLECTIONS.len()
        + STATEMENTS.len()
        + CLASSES.len()
        + FAILURES.len();
    assert!(total >= 150, "only {total} cases");
}

#[test]
fn pipeline_elements_are_counted() {
    let text = json("foo | bar | baz");
    assert_eq!(text.matches("\"Type\":\"CommandAst\"").count(), 3);
    let text = json("1..3 | foo");
    assert_eq!(text.matches("\"Type\":\"CommandExpressionAst\"").count(), 1);
    assert_eq!(text.matches("\"Type\":\"CommandAst\"").count(), 1);
}

#[test]
fn if_clauses_are_counted() {
    let text = json("if ($a) { 1 } elseif ($b) { 2 } elseif ($c) { 3 } else { 4 }");
    assert_eq!(text.matches("\"Item1\"").count(), 3);
}

#[test]
fn incomplete_input_is_flagged() {
    for source in [
        "if ($x) {",
        "\"abc",
        "'abc",
        "@'\nabc",
        "<# abc",
        "1 +",
        "(1",
        "$(1",
        "@{a=1",
        "function f {",
    ] {
        let script = parse_input(source);
        assert!(script.is_incomplete(), "{source}");
        assert!(!script.is_valid(), "{source}");
    }
    for source in ["1 2", ")", "1 = 2", "else { }"] {
        let script = parse_input(source);
        assert!(!script.is_incomplete(), "{source}");
        assert!(!script.is_valid(), "{source}");
    }
    assert!(parse_input("Get-Date").is_valid());
}

#[test]
fn tokens_cover_the_source() {
    let script = parse_input("# c\nGet-Date -Format x # tail\n");
    let kinds: Vec<TokenKind> = script.tokens.iter().map(|token| token.kind).collect();
    assert_eq!(kinds.last(), Some(&TokenKind::EndOfInput));
    assert!(kinds.contains(&TokenKind::Comment));
    assert!(kinds.contains(&TokenKind::Parameter));
    let mut previous = 0u32;
    for token in &script.tokens {
        assert!(token.span.start.offset >= previous);
        previous = token.span.start.offset;
    }
}

#[test]
fn node_extents_are_exact() {
    let source = "  Get-Date -Format x ; $a = 1 + 2";
    let script = parse_input(source);
    let end = script.ast.end_block.as_ref();
    let statements = end.map(|block| block.statements.as_slice()).unwrap_or(&[]);
    assert_eq!(statements.len(), 2);
    assert_eq!(statements[0].span().text(source), "Get-Date -Format x");
    assert_eq!(statements[1].span().text(source), "$a = 1 + 2");
}

#[test]
fn columns_count_utf16_units() {
    let source = "'\u{1F600}' ; foo";
    let script = parse_input(source);
    let end = script.ast.end_block.as_ref();
    let statements = end.map(|block| block.statements.as_slice()).unwrap_or(&[]);
    assert_eq!(statements.len(), 2);
    assert_eq!(statements[1].span().start.column, 8);
    assert_eq!(statements[1].span().start.line, 1);
}

#[test]
fn lines_are_numbered_from_one() {
    let script = parse_input("a\nb\r\nc");
    let end = script.ast.end_block.as_ref();
    let statements = end.map(|block| block.statements.as_slice()).unwrap_or(&[]);
    let lines: Vec<u32> = statements.iter().map(|s| s.span().start.line).collect();
    assert_eq!(lines, vec![1, 2, 3]);
}

#[test]
fn requires_comments_are_read() {
    let script = parse_input(
        "#requires -Version 5.1\n#requires -Modules Pester, PSReadLine\n#requires -RunAsAdministrator\nGet-Date",
    );
    let requirements = script.ast.script_requirements.as_ref();
    assert_eq!(
        requirements.and_then(|r| r.required_version.as_deref()),
        Some("5.1")
    );
    assert_eq!(
        requirements.map(|r| r.required_modules.clone()),
        Some(vec!["Pester".to_owned(), "PSReadLine".to_owned()])
    );
    assert_eq!(requirements.map(|r| r.is_elevation_required), Some(true));
}

#[test]
fn file_name_is_recorded() {
    let script = parse_file("a/b.ps1", "1");
    assert_eq!(
        script.file.as_deref(),
        Some(std::path::Path::new("a/b.ps1"))
    );
}

#[test]
fn byte_order_mark_is_skipped() {
    let script = parse_input("\u{feff}Get-Date");
    assert!(script.is_valid());
}

#[test]
fn deep_nesting_does_not_overflow_the_stack() {
    let worker = std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let source = format!("{}1{}", "(".repeat(5000), ")".repeat(5000));
            let script = parse_input(&source);
            assert!(!script.is_valid());
            let source = format!("{}1{}", "{ ".repeat(3000), " }".repeat(3000));
            let _ = parse_input(&source);
            let source = "if ($a) { ".repeat(2000);
            let _ = parse_input(&source);
        });
    if let Ok(handle) = worker {
        assert!(handle.join().is_ok());
    }
}

#[test]
fn hostile_input_terminates() {
    let inputs = [
        "\\ ~ ^ \u{0} \u{2603} ` $ @ 0x 1e ... ?. ?[ -- :",
        "@{ @{ @{",
        "$( $( $(",
        "\"$(\"$(\"$(",
        "[[[[ ]]]]",
        "foo -",
        "foo --%",
        "1..",
        "`",
        "<#",
        "@\"",
        "'\u{2018}",
        "class",
        "enum E {",
        "switch",
        "foreach (",
        "$a.b.",
        "&",
        "&&",
        "||",
        "|",
        ";;;",
        "}{",
    ];
    for source in inputs {
        let script = parse_input(source);
        assert_eq!(
            script.tokens.last().map(|token| token.kind),
            Some(TokenKind::EndOfInput),
            "{source}"
        );
        let _ = ast_to_json(&script);
        let _ = tokenize(source);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
