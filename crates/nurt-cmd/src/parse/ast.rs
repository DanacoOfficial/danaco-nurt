// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::parse::ast
// Responsibility:   Syntax tree of a cmd.exe command line after phase 2.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Syntax tree of a `cmd.exe` command line after phase 2.
//!
//! The parser turns one logical line (see [`crate::reader`]) that has been
//! through percent expansion into a [`Line`]. The tree keeps the text of
//! commands as `cmd.exe` sees it after phase 2:
//!
//! * the escape character `^` outside double quotes has been removed and the
//!   character after it is literal, so `a^&b` is the text `a&b` and `^^` is
//!   `^`;
//! * double quotes are kept, and everything inside them, including `^`, `&`,
//!   `|`, `<`, `>` and `)`, is literal text;
//! * redirections are not part of the text; they are listed in the
//!   `redirections` of the command, and the text before and after a
//!   redirection is joined without the redirection, so that
//!   `echo hi >nul` has the arguments ` hi ` with the space before `>` kept;
//! * the text that phase 3 reads (`!`, and the `^` that a double `^^` left in
//!   front of it) is kept as it is: phase 3 removes a `^` before `!` only when
//!   delayed expansion is on, so the tree does not decide it.
//!
//! The command name and the arguments of a [`SimpleCommand`] are kept
//! literally. The internal commands of `cmd.exe` read their own arguments
//! from that text, and an external program receives it as its command line
//! ([`SimpleCommand::command_line`]).
//!
//! # Operators and their priority
//!
//! From the strongest to the weakest binding: `|`, then `&&` and `||` (equal
//! priority, left to right), then `&`. All operators are left associative.
//! The body of `if` and `for`, and the branch after `else`, extend as far to
//! the right as possible and so take every operator that follows them:
//! `if a==a echo 1 & echo 2` is one `if` whose body is `echo 1 & echo 2`.
//!
//! # Examples
//!
//! ```
//! use nurt_cmd::parse::{Line, ParseOptions, parse_line};
//! use nurt_cmd::parse::ast::CommandKind;
//!
//! let line = parse_line("@echo a^&b >out.txt", &ParseOptions::default()).unwrap();
//! let Line::Command(command) = line else { panic!("not a command") };
//! assert!(command.silent);
//! let CommandKind::Simple(simple) = command.kind else { panic!("not a simple command") };
//! assert_eq!(simple.name, "echo");
//! assert_eq!(simple.arguments, " a&b ");
//! assert_eq!(simple.redirections.len(), 1);
//! ```

/// A parsed logical line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// A line that is empty or holds only blanks.
    Blank,
    /// A label line `:name`. The text after the name is ignored by
    /// `cmd.exe` and is not kept.
    Label(String),
    /// A comment line that starts with `::`. The text is what follows the two
    /// colons.
    Comment(String),
    /// A command line.
    Command(Command),
}

/// A command with its `@` prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Whether the command begins with `@`, which keeps the command from
    /// being echoed when echo is on. Several `@` count as one.
    pub silent: bool,
    /// What the command is.
    pub kind: CommandKind,
}

/// The kinds of command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandKind {
    /// A command name with its arguments: an internal command, a batch file
    /// or an external program.
    Simple(SimpleCommand),
    /// `rem`: the text after the word `rem` up to the end of the line,
    /// without any analysis. The operators `&`, `|`, `<`, `>` and `)` in it
    /// are not special.
    Rem(String),
    /// A group of commands in parentheses: `( ... )`.
    Block(Block),
    /// An `if` command.
    If(IfCommand),
    /// A `for` command.
    For(ForCommand),
    /// Two commands joined by an operator.
    Compound(Compound),
}

/// A command name with its arguments and redirections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimpleCommand {
    /// The first word of the command, as written (with quotes, if any, and
    /// with `^` escapes resolved). It ends at a blank or at `,`, `;` or `=`,
    /// or at an operator or a redirection, so that `dir/w`, `cd..` and
    /// `echo.` are each one name; the interpreter splits the name of an
    /// internal command from the text that follows it.
    pub name: String,
    /// The text after the name up to the end of the command, redirections
    /// removed, blanks kept. It begins with the character that ended the
    /// name, which is usually a blank.
    pub arguments: String,
    /// The redirections of the command in the order in which they were
    /// written, wherever they stood in the command.
    pub redirections: Vec<Redirection>,
}

impl SimpleCommand {
    /// The command line that an external program receives: the name followed
    /// by the arguments.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_cmd::parse::ast::SimpleCommand;
    ///
    /// let command = SimpleCommand {
    ///     name: "tool.exe".to_owned(),
    ///     arguments: " -a \"b c\"".to_owned(),
    ///     redirections: Vec::new(),
    /// };
    /// assert_eq!(command.command_line(), "tool.exe -a \"b c\"");
    /// ```
    /// The example shows the use of `command_line`.
    #[must_use]
    pub fn command_line(&self) -> String {
        format!("{}{}", self.name, self.arguments)
    }
}

/// A group of commands in parentheses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The commands of the group in order: those separated by a line break,
    /// each of which may itself use operators. Label and comment lines inside
    /// the group are dropped.
    pub commands: Vec<Command>,
    /// Redirections written after the closing parenthesis; they apply to the
    /// whole group.
    pub redirections: Vec<Redirection>,
}

/// An operator that joins two commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    /// `&`: run the left command, then the right one.
    Sequence,
    /// `&&`: run the right command when the left one succeeds.
    And,
    /// `||`: run the right command when the left one fails.
    Or,
    /// `|`: connect the standard output of the left command to the standard
    /// input of the right one.
    Pipe,
}

impl Operator {
    /// The operator as written.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_cmd::parse::ast::Operator;
    ///
    /// assert_eq!(Operator::And.symbol(), "&&");
    /// ```
    /// The example shows the use of `symbol`.
    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Sequence => "&",
            Self::And => "&&",
            Self::Or => "||",
            Self::Pipe => "|",
        }
    }
}

/// Two commands joined by an operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compound {
    /// The operator.
    pub operator: Operator,
    /// The command on the left.
    pub left: Box<Command>,
    /// The command on the right.
    pub right: Box<Command>,
}

/// The operators of a comparison in an `if` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOperator {
    /// `==`: text comparison.
    StringEqual,
    /// `EQU`: equal.
    Equal,
    /// `NEQ`: not equal.
    NotEqual,
    /// `LSS`: less than.
    Less,
    /// `LEQ`: less than or equal.
    LessOrEqual,
    /// `GTR`: greater than.
    Greater,
    /// `GEQ`: greater than or equal.
    GreaterOrEqual,
}

impl CompareOperator {
    /// The operator as written in lower case.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_cmd::parse::ast::CompareOperator;
    ///
    /// assert_eq!(CompareOperator::StringEqual.symbol(), "==");
    /// assert_eq!(CompareOperator::GreaterOrEqual.symbol(), "geq");
    /// ```
    /// The example shows the use of `symbol`.
    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            Self::StringEqual => "==",
            Self::Equal => "equ",
            Self::NotEqual => "neq",
            Self::Less => "lss",
            Self::LessOrEqual => "leq",
            Self::Greater => "gtr",
            Self::GreaterOrEqual => "geq",
        }
    }
}

/// The condition of an `if` command. Operands are kept as written, with
/// quotes, after phase 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// `left op right`, including `left==right`. With a numeric operator
    /// and operands that are both numbers the comparison is numeric,
    /// otherwise it compares text; `==` always compares text.
    Compare {
        /// The left operand.
        left: String,
        /// The operator.
        operator: CompareOperator,
        /// The right operand.
        right: String,
    },
    /// `exist name`: the file or directory exists. The operand may hold
    /// wildcards.
    Exist(String),
    /// `defined name`: the variable is defined.
    Defined(String),
    /// `errorlevel n`: ERRORLEVEL is `n` or more.
    ErrorLevel(String),
    /// `cmdextversion n`: the version of command extensions is `n` or more.
    CmdExtVersion(String),
}

/// An `if` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfCommand {
    /// `/I`: compare text without regard to case.
    pub case_insensitive: bool,
    /// `not`: the branch runs when the condition is false.
    pub negated: bool,
    /// The condition.
    pub condition: Condition,
    /// The command that runs when the condition holds, which is every
    /// operator and command to the end of the line or of the enclosing group.
    pub then_branch: Box<Command>,
    /// The command after `else`. It is recognized only after a parenthesized
    /// group: `if a==a (x) else (y)` and `if a==a (x) else y`, but not
    /// `if a==a x else y`, where `else` is part of the arguments of `x`.
    pub else_branch: Option<Box<Command>>,
}

/// The form of a `for` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForKind {
    /// `for %v in (set)`: each item of the set.
    Items,
    /// `for /d %v in (set)`: directories that match the items.
    Directories,
    /// `for /r [root] %v in (set)`: files that match the items, searched in
    /// the tree under `root`.
    Recursive {
        /// The root of the search as written, or `None` for the current
        /// directory.
        root: Option<String>,
    },
    /// `for /l %v in (start,step,end)`: a counting loop.
    Numeric,
    /// `for /f ["options"] %v in (set)`: the lines or the output of a
    /// command.
    Lines {
        /// The options string as written, with its quotes, or `None`.
        options: Option<String>,
    },
}

/// A `for` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForCommand {
    /// The form of the loop.
    pub kind: ForKind,
    /// The name of the loop variable, the character after the percent sign.
    /// A loop variable is case sensitive.
    pub variable: char,
    /// The text between the parentheses after `in`, as written, with `^`
    /// and quotes untouched. Its meaning depends on [`ForCommand::kind`].
    pub set: String,
    /// The command that runs for each item, which is every operator and
    /// command to the end of the line or of the enclosing group.
    pub body: Box<Command>,
}

/// A redirection of one handle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirection {
    /// The handle that is redirected, 0 to 9. It is 0 for `<` and 1 for `>`
    /// when no number precedes the operator.
    pub handle: u8,
    /// What the handle is connected to.
    pub kind: RedirectionKind,
}

/// The targets of a redirection. File names are kept as written, with
/// quotes, after phase 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedirectionKind {
    /// `< file`: read from the file.
    Read(String),
    /// `> file`: write to the file, replacing its content.
    Write(String),
    /// `>> file`: append to the file.
    Append(String),
    /// `n>&m`: the output handle `n` goes where handle `m` goes.
    DuplicateOutput(u8),
    /// `n<&m`: the input handle `n` comes from where handle `m` comes.
    DuplicateInput(u8),
    /// `n>&-` or `n<&-`: close the handle.
    Close,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
