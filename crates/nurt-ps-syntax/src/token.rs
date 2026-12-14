// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::token
// Responsibility:   Tokens of the PowerShell 7 language.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tokens of the PowerShell 7 language.
//!
//! The kinds follow the names of `System.Management.Automation.Language.TokenKind`
//! so that a token list can be compared with the one PowerShell produces. The
//! same text yields different tokens in command mode and in expression mode:
//! `-Path` is a [`TokenKind::Parameter`] after a command name and `-eq` is
//! [`TokenKind::Ieq`] between two expressions.

use crate::literal::{Constant, VariablePath};
use crate::position::Span;

/// Kind of a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// Text that is not a valid token.
    Unknown,
    /// A variable: `$x`, `${a b}`, `$env:PATH`.
    Variable,
    /// A splatted variable: `@params`.
    SplattedVariable,
    /// A parameter of a command: `-Path`, `-Path:`.
    Parameter,
    /// A number literal: `42`, `0x1F`, `1kb`, `1.5d`.
    Number,
    /// A loop label: `:outer`.
    Label,
    /// A simple name in expression mode, such as a member name.
    Identifier,
    /// A generic token in command mode: command names and bare arguments.
    Generic,
    /// A line break.
    NewLine,
    /// A backtick followed by a line break.
    LineContinuation,
    /// A comment: `# text` or `<# text #>`.
    Comment,
    /// End of the source.
    EndOfInput,
    /// A single-quoted string: `'text'`.
    StringLiteral,
    /// A double-quoted string: `"text $x"`.
    StringExpandable,
    /// A single-quoted here-string: `@'` … `'@`.
    HereStringLiteral,
    /// A double-quoted here-string: `@"` … `"@`.
    HereStringExpandable,
    /// `(`.
    LParen,
    /// `)`.
    RParen,
    /// `{`.
    LCurly,
    /// `}`.
    RCurly,
    /// `[`.
    LBracket,
    /// `]`.
    RBracket,
    /// `@(`.
    AtParen,
    /// `@{`.
    AtCurly,
    /// `$(`.
    DollarParen,
    /// `;`.
    Semi,
    /// `&&`.
    AndAnd,
    /// `||`.
    OrOr,
    /// `&`.
    Ampersand,
    /// `|`.
    Pipe,
    /// `,`.
    Comma,
    /// `--` (decrement).
    MinusMinus,
    /// `++` (increment).
    PlusPlus,
    /// `..` (range).
    DotDot,
    /// `::` (static member access).
    ColonColon,
    /// `.` (member access or dot-sourcing).
    Dot,
    /// `!` (logical not).
    Exclaim,
    /// `*`.
    Multiply,
    /// `/`.
    Divide,
    /// `%`.
    Rem,
    /// `+`.
    Plus,
    /// `-`.
    Minus,
    /// `=`.
    Equals,
    /// `+=`.
    PlusEquals,
    /// `-=`.
    MinusEquals,
    /// `*=`.
    MultiplyEquals,
    /// `/=`.
    DivideEquals,
    /// `%=`.
    RemainderEquals,
    /// An output redirection: `>`, `>>`, `2>`, `2>&1`, `*>`; details in
    /// [`TokenValue::Redirection`].
    Redirection,
    /// `<` (input redirection, rejected as in PowerShell).
    RedirectInStd,
    /// `-f`.
    Format,
    /// `-not`.
    Not,
    /// `-bnot`.
    Bnot,
    /// `-and`.
    And,
    /// `-or`.
    Or,
    /// `-xor`.
    Xor,
    /// `-band`.
    Band,
    /// `-bor`.
    Bor,
    /// `-bxor`.
    Bxor,
    /// `-join`.
    Join,
    /// `-eq` and `-ieq`.
    Ieq,
    /// `-ne` and `-ine`.
    Ine,
    /// `-ge` and `-ige`.
    Ige,
    /// `-gt` and `-igt`.
    Igt,
    /// `-lt` and `-ilt`.
    Ilt,
    /// `-le` and `-ile`.
    Ile,
    /// `-like` and `-ilike`.
    Ilike,
    /// `-notlike` and `-inotlike`.
    Inotlike,
    /// `-match` and `-imatch`.
    Imatch,
    /// `-notmatch` and `-inotmatch`.
    Inotmatch,
    /// `-replace` and `-ireplace`.
    Ireplace,
    /// `-contains` and `-icontains`.
    Icontains,
    /// `-notcontains` and `-inotcontains`.
    Inotcontains,
    /// `-in` and `-iin`.
    Iin,
    /// `-notin` and `-inotin`.
    Inotin,
    /// `-split` and `-isplit`.
    Isplit,
    /// `-ceq`.
    Ceq,
    /// `-cne`.
    Cne,
    /// `-cge`.
    Cge,
    /// `-cgt`.
    Cgt,
    /// `-clt`.
    Clt,
    /// `-cle`.
    Cle,
    /// `-clike`.
    Clike,
    /// `-cnotlike`.
    Cnotlike,
    /// `-cmatch`.
    Cmatch,
    /// `-cnotmatch`.
    Cnotmatch,
    /// `-creplace`.
    Creplace,
    /// `-ccontains`.
    Ccontains,
    /// `-cnotcontains`.
    Cnotcontains,
    /// `-cin`.
    Cin,
    /// `-cnotin`.
    Cnotin,
    /// `-csplit`.
    Csplit,
    /// `-is`.
    Is,
    /// `-isnot`.
    IsNot,
    /// `-as`.
    As,
    /// `-shl`.
    Shl,
    /// `-shr`.
    Shr,
    /// `?` (ternary operator).
    QuestionMark,
    /// `??`.
    QuestionQuestion,
    /// `??=`.
    QuestionQuestionEquals,
    /// `?.`.
    QuestionDot,
    /// `?[`.
    QuestionLBracket,
    /// `:` in a ternary expression or in `-Name:value`.
    Colon,
    /// Keyword `begin`.
    Begin,
    /// Keyword `break`.
    Break,
    /// Keyword `catch`.
    Catch,
    /// Keyword `class`.
    Class,
    /// Keyword `clean`.
    Clean,
    /// Keyword `continue`.
    Continue,
    /// Keyword `data`.
    Data,
    /// Keyword `define` (reserved).
    Define,
    /// Keyword `do`.
    Do,
    /// Keyword `dynamicparam`.
    Dynamicparam,
    /// Keyword `else`.
    Else,
    /// Keyword `elseif`.
    ElseIf,
    /// Keyword `end`.
    End,
    /// Keyword `exit`.
    Exit,
    /// Keyword `filter`.
    Filter,
    /// Keyword `finally`.
    Finally,
    /// Keyword `for`.
    For,
    /// Keyword `foreach`.
    Foreach,
    /// Keyword `from` (reserved).
    From,
    /// Keyword `function`.
    Function,
    /// Keyword `if`.
    If,
    /// Keyword `in`.
    In,
    /// Keyword `param`.
    Param,
    /// Keyword `process`.
    Process,
    /// Keyword `return`.
    Return,
    /// Keyword `switch`.
    Switch,
    /// Keyword `throw`.
    Throw,
    /// Keyword `trap`.
    Trap,
    /// Keyword `try`.
    Try,
    /// Keyword `until`.
    Until,
    /// Keyword `using`.
    Using,
    /// Keyword `var` (reserved).
    Var,
    /// Keyword `while`.
    While,
    /// Keyword `workflow`.
    Workflow,
    /// Keyword `parallel` (workflow only).
    Parallel,
    /// Keyword `sequence` (workflow only).
    Sequence,
    /// Keyword `inlinescript` (workflow only).
    InlineScript,
    /// Keyword `configuration` (desired state configuration, rejected).
    Configuration,
    /// Keyword `enum`.
    Enum,
    /// Keyword `interface` (reserved).
    Interface,
    /// Keyword `namespace` in `using namespace`.
    Namespace,
    /// Keyword `module` in `using module`.
    Module,
    /// Keyword `type` in `using type` (reserved).
    Type,
    /// Keyword `assembly` in `using assembly`.
    Assembly,
    /// Keyword `command` in `using command` (reserved).
    Command,
    /// Keyword `hidden` in a class member.
    Hidden,
    /// Keyword `static` in a class member.
    Static,
    /// Keyword `base` in a constructor call.
    Base,
    /// Keyword `public` (reserved).
    Public,
    /// Keyword `private` (reserved).
    Private,
    /// Keyword `default` in a `switch` statement.
    Default,
}

impl TokenKind {
    /// The keyword kind of `text`, compared without regard to case, or
    /// `None` when `text` is not a keyword.
    #[must_use]
    pub fn keyword(text: &str) -> Option<TokenKind> {
        let kind = match text.to_ascii_lowercase().as_str() {
            "begin" => TokenKind::Begin,
            "break" => TokenKind::Break,
            "catch" => TokenKind::Catch,
            "class" => TokenKind::Class,
            "clean" => TokenKind::Clean,
            "continue" => TokenKind::Continue,
            "data" => TokenKind::Data,
            "define" => TokenKind::Define,
            "do" => TokenKind::Do,
            "dynamicparam" => TokenKind::Dynamicparam,
            "else" => TokenKind::Else,
            "elseif" => TokenKind::ElseIf,
            "end" => TokenKind::End,
            "exit" => TokenKind::Exit,
            "filter" => TokenKind::Filter,
            "finally" => TokenKind::Finally,
            "for" => TokenKind::For,
            "foreach" => TokenKind::Foreach,
            "from" => TokenKind::From,
            "function" => TokenKind::Function,
            "if" => TokenKind::If,
            "in" => TokenKind::In,
            "param" => TokenKind::Param,
            "process" => TokenKind::Process,
            "return" => TokenKind::Return,
            "switch" => TokenKind::Switch,
            "throw" => TokenKind::Throw,
            "trap" => TokenKind::Trap,
            "try" => TokenKind::Try,
            "until" => TokenKind::Until,
            "using" => TokenKind::Using,
            "var" => TokenKind::Var,
            "while" => TokenKind::While,
            "workflow" => TokenKind::Workflow,
            "parallel" => TokenKind::Parallel,
            "sequence" => TokenKind::Sequence,
            "inlinescript" => TokenKind::InlineScript,
            "configuration" => TokenKind::Configuration,
            "enum" => TokenKind::Enum,
            "interface" => TokenKind::Interface,
            "namespace" => TokenKind::Namespace,
            "module" => TokenKind::Module,
            "type" => TokenKind::Type,
            "assembly" => TokenKind::Assembly,
            "command" => TokenKind::Command,
            "hidden" => TokenKind::Hidden,
            "static" => TokenKind::Static,
            "base" => TokenKind::Base,
            "public" => TokenKind::Public,
            "private" => TokenKind::Private,
            "default" => TokenKind::Default,
            _ => return None,
        };
        Some(kind)
    }

    /// The operator kind of a dash operator name without the dash (`eq`,
    /// `cmatch`, `f`), compared without regard to case, or `None` when the
    /// name is not an operator.
    #[must_use]
    pub fn dash_operator(name: &str) -> Option<TokenKind> {
        let kind = match name.to_ascii_lowercase().as_str() {
            "f" => TokenKind::Format,
            "not" => TokenKind::Not,
            "bnot" => TokenKind::Bnot,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "xor" => TokenKind::Xor,
            "band" => TokenKind::Band,
            "bor" => TokenKind::Bor,
            "bxor" => TokenKind::Bxor,
            "join" => TokenKind::Join,
            "eq" | "ieq" => TokenKind::Ieq,
            "ne" | "ine" => TokenKind::Ine,
            "ge" | "ige" => TokenKind::Ige,
            "gt" | "igt" => TokenKind::Igt,
            "lt" | "ilt" => TokenKind::Ilt,
            "le" | "ile" => TokenKind::Ile,
            "like" | "ilike" => TokenKind::Ilike,
            "notlike" | "inotlike" => TokenKind::Inotlike,
            "match" | "imatch" => TokenKind::Imatch,
            "notmatch" | "inotmatch" => TokenKind::Inotmatch,
            "replace" | "ireplace" => TokenKind::Ireplace,
            "contains" | "icontains" => TokenKind::Icontains,
            "notcontains" | "inotcontains" => TokenKind::Inotcontains,
            "in" | "iin" => TokenKind::Iin,
            "notin" | "inotin" => TokenKind::Inotin,
            "split" | "isplit" => TokenKind::Isplit,
            "ceq" => TokenKind::Ceq,
            "cne" => TokenKind::Cne,
            "cge" => TokenKind::Cge,
            "cgt" => TokenKind::Cgt,
            "clt" => TokenKind::Clt,
            "cle" => TokenKind::Cle,
            "clike" => TokenKind::Clike,
            "cnotlike" => TokenKind::Cnotlike,
            "cmatch" => TokenKind::Cmatch,
            "cnotmatch" => TokenKind::Cnotmatch,
            "creplace" => TokenKind::Creplace,
            "ccontains" => TokenKind::Ccontains,
            "cnotcontains" => TokenKind::Cnotcontains,
            "cin" => TokenKind::Cin,
            "cnotin" => TokenKind::Cnotin,
            "csplit" => TokenKind::Csplit,
            "is" => TokenKind::Is,
            "isnot" => TokenKind::IsNot,
            "as" => TokenKind::As,
            "shl" => TokenKind::Shl,
            "shr" => TokenKind::Shr,
            _ => return None,
        };
        Some(kind)
    }

    /// Whether the kind is a keyword.
    #[must_use]
    pub fn is_keyword(self) -> bool {
        (self as u16) >= (TokenKind::Begin as u16)
    }
}

/// Stream named on the left side of a redirection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RedirectionStream {
    /// `*`: every stream.
    All,
    /// `1` or no number: the success stream.
    Output,
    /// `2`: errors.
    Error,
    /// `3`: warnings.
    Warning,
    /// `4`: verbose messages.
    Verbose,
    /// `5`: debug messages.
    Debug,
    /// `6`: information messages.
    Information,
}

/// Details of a redirection token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Redirection {
    /// `n>` or `n>>`: the stream goes to a file named by the next element.
    File {
        /// Redirected stream.
        from: RedirectionStream,
        /// Whether the file is appended (`>>`).
        append: bool,
    },
    /// `n>&1`: the stream is merged into the success stream.
    Merge {
        /// Redirected stream.
        from: RedirectionStream,
        /// Target stream; PowerShell accepts only [`RedirectionStream::Output`].
        to: RedirectionStream,
    },
}

/// Value carried by a token besides its kind and text.
#[derive(Clone, Debug, PartialEq)]
pub enum TokenValue {
    /// The token carries no value.
    None,
    /// Value of a [`TokenKind::Number`].
    Number(Constant),
    /// Value of a string literal or of a generic token, after escapes are
    /// resolved (single-quoted: `''` becomes `'`; generic: backticks
    /// removed).
    Text(String),
    /// A double-quoted string or here-string: the value after escapes and the
    /// tokens of the embedded `$x`, `${…}` and `$( … )` parts, in order.
    Expandable {
        /// The text after escape sequences are resolved, with embedded parts
        /// left in their source form.
        value: String,
        /// Tokens of the embedded variables and subexpressions.
        nested: Vec<Token>,
    },
    /// Path of a [`TokenKind::Variable`] or [`TokenKind::SplattedVariable`].
    Variable(VariablePath),
    /// A [`TokenKind::Parameter`]: the name without the dash and whether a
    /// colon followed it (`-Name:value`).
    Parameter {
        /// Parameter name without the leading dash.
        name: String,
        /// Whether the parameter was written with a trailing colon.
        uses_colon: bool,
    },
    /// Label name without the colon.
    Label(String),
    /// A [`TokenKind::Redirection`].
    Redirection(Redirection),
}

/// Properties of a token that do not depend on its kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TokenFlags {
    /// The token was produced in command mode.
    pub command_mode: bool,
    /// Whitespace or a line continuation precedes the token.
    pub preceded_by_space: bool,
    /// The token contains an error reported in the error list.
    pub has_error: bool,
}

/// One token of the source.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// Kind of the token.
    pub kind: TokenKind,
    /// Extent of the token in the source.
    pub span: Span,
    /// Source text of the token, exactly as written.
    pub text: String,
    /// Value of the token.
    pub value: TokenValue,
    /// Mode and spacing of the token.
    pub flags: TokenFlags,
}

#[cfg(test)]
mod tests {
    use super::TokenKind;

    /// Covers the case: keywords ignore case.
    #[test]
    fn keywords_ignore_case() {
        assert_eq!(TokenKind::keyword("ForEach"), Some(TokenKind::Foreach));
        assert_eq!(
            TokenKind::keyword("DYNAMICPARAM"),
            Some(TokenKind::Dynamicparam)
        );
        assert_eq!(TokenKind::keyword("Get-Item"), None);
        assert!(TokenKind::Default.is_keyword());
        assert!(TokenKind::Begin.is_keyword());
        assert!(!TokenKind::Colon.is_keyword());
    }

    /// Covers the case: dash operators map case variants.
    #[test]
    fn dash_operators_map_case_variants() {
        assert_eq!(TokenKind::dash_operator("EQ"), Some(TokenKind::Ieq));
        assert_eq!(TokenKind::dash_operator("ieq"), Some(TokenKind::Ieq));
        assert_eq!(TokenKind::dash_operator("ceq"), Some(TokenKind::Ceq));
        assert_eq!(TokenKind::dash_operator("f"), Some(TokenKind::Format));
        assert_eq!(TokenKind::dash_operator("Path"), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
