// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::ast
// Responsibility:   Syntax tree of POSIX sh and bash programs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Syntax tree of POSIX sh and bash programs.
//!
//! The tree keeps words unexpanded: every expansion is a [`WordPart`] that the
//! interpreter evaluates when the command runs.

use std::cell::RefCell;
use std::rc::Rc;

/// A parsed program: the complete commands of a text in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// The items of the top-level list.
    pub items: Vec<ListItem>,
}

/// A sequence of items separated by `;`, `&` or line breaks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct List {
    /// The items in order of appearance.
    pub items: Vec<ListItem>,
}

/// One and-or list with its terminator.
#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    /// The and-or list.
    pub and_or: AndOr,
    /// Whether the item ends with `&` and runs asynchronously.
    pub background: bool,
    /// Line of the first word, counted from 1.
    pub line: u32,
}

/// A pipeline followed by pipelines joined with `&&` and `||`.
#[derive(Debug, Clone, PartialEq)]
pub struct AndOr {
    /// The first pipeline.
    pub first: Pipeline,
    /// The operators and pipelines that follow, left to right.
    pub rest: Vec<(AndOrOp, Pipeline)>,
}

/// Operator between two pipelines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndOrOp {
    /// `&&`: run the next pipeline when the status is 0.
    And,
    /// `||`: run the next pipeline when the status is not 0.
    Or,
}

/// Commands joined with `|` and `|&`.
#[derive(Debug, Clone, PartialEq)]
pub struct Pipeline {
    /// Whether the pipeline starts with `!`.
    pub negated: bool,
    /// Whether the pipeline starts with `time`.
    pub timed: bool,
    /// Whether `time` has the option `-p`.
    pub time_posix: bool,
    /// The commands of the pipeline.
    pub commands: Vec<Command>,
    /// For each connection between two commands, whether it is `|&`.
    pub stderr_pipes: Vec<bool>,
}

/// A command.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// A simple command.
    Simple(SimpleCommand),
    /// A compound command with its redirections.
    Compound(Box<CompoundCommand>),
    /// A function definition.
    Function(FunctionDef),
}

/// Assignments, words and redirections of a simple command.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SimpleCommand {
    /// Assignments before the command name.
    pub assignments: Vec<Assignment>,
    /// The command name and its arguments.
    pub words: Vec<Word>,
    /// Redirections in order of appearance.
    pub redirects: Vec<Redirect>,
    /// Line of the command, counted from 1.
    pub line: u32,
    /// The command as it was written, for `BASH_COMMAND`.
    pub text: String,
}

/// An assignment `name=value`, `name+=value`, `name[i]=value` or `name=(...)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    /// Variable name.
    pub name: String,
    /// Subscript of an element assignment.
    pub index: Option<Word>,
    /// Whether the operator is `+=`.
    pub append: bool,
    /// The assigned value.
    pub value: AssignValue,
}

/// Value of an assignment.
#[derive(Debug, Clone, PartialEq)]
pub enum AssignValue {
    /// A scalar word, possibly empty.
    Scalar(Word),
    /// A compound array assignment `(...)`.
    Array(Vec<ArrayElement>),
}

/// An element of a compound array assignment.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrayElement {
    /// The key of `[key]=value`; `None` for a positional element.
    pub key: Option<Word>,
    /// The value word.
    pub value: Word,
}

/// A function definition.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDef {
    /// Function name.
    pub name: String,
    /// The body, shared with the table of functions.
    pub body: Rc<Command>,
    /// The text of the body as it was written.
    pub source: String,
    /// Line of the definition, counted from 1.
    pub line: u32,
}

/// A compound command with its redirections.
#[derive(Debug, Clone, PartialEq)]
pub struct CompoundCommand {
    /// The command.
    pub kind: Compound,
    /// Redirections that apply to the whole command.
    pub redirects: Vec<Redirect>,
    /// Line of the first word, counted from 1.
    pub line: u32,
}

/// A compound command.
#[derive(Debug, Clone, PartialEq)]
pub enum Compound {
    /// `{ list; }`
    Group(List),
    /// `( list )`
    Subshell(List),
    /// `if`, `elif`, `else`
    If(IfClause),
    /// `while` and `until`
    While {
        /// Whether the loop is `until`.
        until: bool,
        /// The condition.
        condition: List,
        /// The body.
        body: List,
    },
    /// `for name in words; do list; done`
    For {
        /// Loop variable.
        variable: String,
        /// The words; `None` iterates over the positional parameters.
        words: Option<Vec<Word>>,
        /// The body.
        body: List,
    },
    /// `for (( init; condition; step )); do list; done`
    ArithFor {
        /// Initialization expression.
        init: Word,
        /// Condition expression.
        condition: Word,
        /// Step expression.
        step: Word,
        /// The body.
        body: List,
    },
    /// `select name in words; do list; done`
    Select {
        /// Selection variable.
        variable: String,
        /// The words; `None` selects among the positional parameters.
        words: Option<Vec<Word>>,
        /// The body.
        body: List,
    },
    /// `case word in clauses esac`
    Case {
        /// The subject word.
        word: Word,
        /// The clauses in order.
        clauses: Vec<CaseClause>,
    },
    /// `[[ expression ]]`
    Cond(CondExpr),
    /// `(( expression ))`
    Arith(Word),
    /// `coproc [name] command`
    Coproc {
        /// Name of the coprocess; `COPROC` when `None`.
        name: Option<String>,
        /// The command.
        body: Box<Command>,
    },
}

/// The branches of an `if` command.
#[derive(Debug, Clone, PartialEq)]
pub struct IfClause {
    /// Pairs of condition and body for `if` and each `elif`.
    pub branches: Vec<(List, List)>,
    /// The body of `else`.
    pub else_body: Option<List>,
}

/// A clause of a `case` command.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseClause {
    /// The patterns separated by `|`.
    pub patterns: Vec<Word>,
    /// The commands of the clause.
    pub body: List,
    /// How the clause ends.
    pub end: CaseEnd,
}

/// Terminator of a `case` clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseEnd {
    /// `;;`: leave the command.
    Break,
    /// `;&`: run the next body without testing its patterns.
    FallThrough,
    /// `;;&`: test the patterns of the next clause.
    TestNext,
}

/// An expression of `[[ ... ]]`.
#[derive(Debug, Clone, PartialEq)]
pub enum CondExpr {
    /// A unary operator such as `-f`, `-z` or `-v`.
    Unary {
        /// The operator including the leading `-`.
        op: String,
        /// The operand.
        arg: Word,
    },
    /// A binary operator such as `==`, `=~`, `-eq` or `<`.
    Binary {
        /// The operator.
        op: String,
        /// The left operand.
        lhs: Word,
        /// The right operand.
        rhs: Word,
    },
    /// A word alone: true when it is not empty.
    Word(Word),
    /// `! expression`
    Not(Box<CondExpr>),
    /// `a && b`
    And(Box<CondExpr>, Box<CondExpr>),
    /// `a || b`
    Or(Box<CondExpr>, Box<CondExpr>),
    /// `( expression )`
    Group(Box<CondExpr>),
}

/// A redirection.
#[derive(Debug, Clone, PartialEq)]
pub struct Redirect {
    /// The descriptor that the redirection applies to.
    pub fd: RedirFd,
    /// The kind and the operand.
    pub kind: RedirKind,
}

/// Descriptor of a redirection.
#[derive(Debug, Clone, PartialEq)]
pub enum RedirFd {
    /// The default descriptor of the operator.
    Default,
    /// An explicit number.
    Number(i32),
    /// `{name}`: allocate a descriptor and store its number in the variable.
    Variable(String),
}

/// Kind of a redirection with its operand.
#[derive(Debug, Clone, PartialEq)]
pub enum RedirKind {
    /// `<`
    Input(Word),
    /// `>`
    Output(Word),
    /// `>|`
    Clobber(Word),
    /// `>>`
    Append(Word),
    /// `<>`
    ReadWrite(Word),
    /// `<&`
    DupInput(Word),
    /// `>&`
    DupOutput(Word),
    /// `<<` and `<<-`
    HereDoc(HereDoc),
    /// `<<<`
    HereString(Word),
    /// `&>`
    OutputAndError(Word),
    /// `&>>`
    AppendOutputAndError(Word),
}

/// A here-document.
#[derive(Debug, Clone, PartialEq)]
pub struct HereDoc {
    /// Whether the operator is `<<-`, which removes leading tabs.
    pub strip_tabs: bool,
    /// Whether the delimiter was quoted, which turns expansion off.
    pub quoted: bool,
    /// The delimiter text after quote removal.
    pub delimiter: String,
    /// The body; filled when the parser reads the lines that follow.
    pub body: Rc<RefCell<Word>>,
    /// The text of the body as it was written, without the delimiter line.
    pub raw: Rc<RefCell<String>>,
    /// The delimiter as it was written, with its quotes.
    pub raw_delimiter: String,
}

/// A word: a sequence of parts that expand to zero or more fields.
#[derive(Debug, Clone, Default)]
pub struct Word {
    /// The parts in order.
    pub parts: Vec<WordPart>,
    /// The text of the word as it was written, when the parser kept it; the
    /// listing of a function uses it.
    pub raw: Option<String>,
}

impl PartialEq for Word {
    /// Compares two words by their parts.
    fn eq(&self, other: &Self) -> bool {
        self.parts == other.parts
    }
}

impl Word {
    /// Creates a word from `parts`.
    #[must_use]
    pub const fn new(parts: Vec<WordPart>) -> Self {
        Self { parts, raw: None }
    }

    /// Keeps the text that the word was written as.
    #[must_use]
    pub fn with_raw(mut self, raw: impl Into<String>) -> Self {
        self.raw = Some(raw.into());
        self
    }

    /// Creates a word of one unquoted literal.
    #[must_use]
    pub fn literal(text: impl Into<String>) -> Self {
        Self {
            parts: vec![WordPart::Literal(text.into())],
            raw: None,
        }
    }

    /// Returns whether the word has no parts.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// Returns the text of a word that has no expansions, with quotes removed,
    /// and `None` when the word contains an expansion.
    #[must_use]
    pub fn static_text(&self) -> Option<String> {
        let mut text = String::new();
        for part in &self.parts {
            match part {
                WordPart::Literal(s)
                | WordPart::SingleQuoted(s)
                | WordPart::Escaped(s)
                | WordPart::AnsiC(s) => text.push_str(s),
                WordPart::DoubleQuoted(inner) => {
                    text.push_str(&Self::new(inner.clone()).static_text()?);
                }
                _ => return None,
            }
        }
        Some(text)
    }

    /// Returns the word as it was written, as far as the tree keeps it: the
    /// text of the error messages that name a word, such as `ambiguous redirect`.
    #[must_use]
    pub fn source_text(&self) -> String {
        let mut text = String::new();
        for part in &self.parts {
            match part {
                WordPart::Literal(s) => text.push_str(s),
                WordPart::SingleQuoted(s) => {
                    text.push('\'');
                    text.push_str(s);
                    text.push('\'');
                }
                WordPart::Escaped(s) => {
                    text.push('\\');
                    text.push_str(s);
                }
                WordPart::AnsiC(s) => {
                    text.push_str("$'");
                    text.push_str(s);
                    text.push('\'');
                }
                WordPart::DoubleQuoted(inner) => {
                    text.push('"');
                    text.push_str(&Self::new(inner.clone()).source_text());
                    text.push('"');
                }
                WordPart::Param(expansion) => {
                    if matches!(expansion.op, ParamOp::Value) && expansion.subscript.is_none() {
                        text.push('$');
                        text.push_str(&expansion.name);
                    } else {
                        text.push_str("${");
                        text.push_str(&expansion.name);
                        text.push('}');
                    }
                }
                WordPart::CommandSub(_) => text.push_str("$(...)"),
                WordPart::Arith(_) => text.push_str("$((...))"),
                WordPart::ProcessSub { output, .. } => {
                    text.push_str(if *output { ">(...)" } else { "<(...)" });
                }
                WordPart::Tilde(prefix) => {
                    text.push('~');
                    text.push_str(prefix);
                }
                WordPart::ArrayLiteral { name, .. } => text.push_str(name),
                WordPart::BadSubstitution(source) => text.push_str(source),
            }
        }
        text
    }

    /// Returns the text of a word made of unquoted literals only.
    #[must_use]
    pub fn plain_text(&self) -> Option<&str> {
        match self.parts.as_slice() {
            [WordPart::Literal(s)] => Some(s),
            _ => None,
        }
    }

    /// Returns whether any part of the word is quoted.
    #[must_use]
    pub fn has_quotes(&self) -> bool {
        self.parts.iter().any(|part| {
            matches!(
                part,
                WordPart::SingleQuoted(_)
                    | WordPart::DoubleQuoted(_)
                    | WordPart::Escaped(_)
                    | WordPart::AnsiC(_)
            )
        })
    }
}

/// A part of a word.
#[derive(Debug, Clone, PartialEq)]
pub enum WordPart {
    /// Unquoted text; `*`, `?` and `[` in it are pattern characters.
    Literal(String),
    /// Text in single quotes.
    SingleQuoted(String),
    /// A backslash-escaped character.
    Escaped(String),
    /// A `$'...'` string already decoded.
    AnsiC(String),
    /// Parts in double quotes.
    DoubleQuoted(Vec<WordPart>),
    /// A parameter expansion.
    Param(Box<ParamExp>),
    /// `$( list )` or backquotes.
    CommandSub(List),
    /// `$(( expression ))`; the expression is a word that expands first.
    Arith(Word),
    /// `<( list )` or `>( list )`.
    ProcessSub {
        /// Whether the form is `>( list )`.
        output: bool,
        /// The commands.
        list: List,
    },
    /// `~` or `~user`: the text after the tilde.
    Tilde(String),
    /// A compound array assignment given as an argument of `declare` and
    /// the commands of its kind.
    ArrayLiteral {
        /// Variable name.
        name: String,
        /// Whether the operator is `+=`.
        append: bool,
        /// The elements.
        elements: Vec<ArrayElement>,
    },
    /// A `${...}` expression that is not valid. Bash reports it when the word
    /// is expanded, not when the text is read; the field is the source text.
    BadSubstitution(String),
}

/// A parameter expansion `$name` or `${...}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamExp {
    /// Name of the parameter: an identifier, digits or one of `@ * # ? - $ ! 0`.
    pub name: String,
    /// Subscript `[...]`.
    pub subscript: Option<Subscript>,
    /// Whether the form is `${!name}`.
    pub indirect: bool,
    /// Whether the parameter was written in braces; it decides the text of
    /// the error for an unbound positional parameter.
    pub braced: bool,
    /// The operation.
    pub op: ParamOp,
}

/// A subscript of a parameter.
#[derive(Debug, Clone, PartialEq)]
pub enum Subscript {
    /// `[@]`
    At,
    /// `[*]`
    Star,
    /// `[expression]` or `[key]`
    Index(Word),
}

/// Operation of a parameter expansion.
#[derive(Debug, Clone, PartialEq)]
pub enum ParamOp {
    /// No operation: the value.
    Value,
    /// `${#name}`
    Length,
    /// `${name:-word}` and `${name-word}`
    Default {
        /// Whether the operator has the colon.
        colon: bool,
        /// The word used when the parameter is unset or empty.
        word: Word,
    },
    /// `${name:=word}` and `${name=word}`
    Assign {
        /// Whether the operator has the colon.
        colon: bool,
        /// The word assigned when the parameter is unset or empty.
        word: Word,
    },
    /// `${name:?word}` and `${name?word}`
    Error {
        /// Whether the operator has the colon.
        colon: bool,
        /// The message when the parameter is unset or empty.
        word: Word,
    },
    /// `${name:+word}` and `${name+word}`
    Alternative {
        /// Whether the operator has the colon.
        colon: bool,
        /// The word used when the parameter is set and not empty.
        word: Word,
    },
    /// `${name#pattern}` and `${name##pattern}`
    TrimPrefix {
        /// Whether the longest match is removed.
        longest: bool,
        /// The pattern.
        pattern: Word,
    },
    /// `${name%pattern}` and `${name%%pattern}`
    TrimSuffix {
        /// Whether the longest match is removed.
        longest: bool,
        /// The pattern.
        pattern: Word,
    },
    /// `${name/pattern/replacement}` and its variants
    Replace {
        /// Whether every match is replaced.
        all: bool,
        /// Where the match is anchored.
        anchor: ReplaceAnchor,
        /// The pattern.
        pattern: Word,
        /// The replacement; empty when `None`.
        replacement: Option<Word>,
    },
    /// `${name:offset}` and `${name:offset:length}`
    Substring {
        /// The offset expression.
        offset: Word,
        /// The length expression.
        length: Option<Word>,
    },
    /// `${name~}` and `${name~~}`: swaps the case of the first or of every
    /// character.
    ToggleCase {
        /// Whether every character is changed.
        all: bool,
        /// Restricts the change to characters that match.
        pattern: Option<Word>,
    },
    /// `${name^}`, `${name^^}`, `${name,}` and `${name,,}`
    CaseChange {
        /// Whether the case is changed to upper.
        upper: bool,
        /// Whether every character is changed.
        all: bool,
        /// Restricts the change to characters that match.
        pattern: Option<Word>,
    },
    /// `${name@X}`
    Transform(char),
    /// `${!prefix*}` and `${!prefix@}`
    NamesWithPrefix {
        /// Whether the form ends with `@`.
        at: bool,
    },
    /// `${!name[@]}` and `${!name[*]}`
    Keys {
        /// Whether the subscript is `@`.
        at: bool,
    },
}

/// Anchor of the pattern of `${name/pattern/replacement}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceAnchor {
    /// The match may be anywhere.
    None,
    /// `/#`: the match is at the start.
    Start,
    /// `/%`: the match is at the end.
    End,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
