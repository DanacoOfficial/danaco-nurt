// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash
// Responsibility:   Translation of commands written in bash notation into Nurt programs.
// Dependencies:     lex, nurt_contracts, params, table
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of commands written in bash notation into Nurt programs.
//!
//! A statement whose first word belongs to the habit word set and which
//! shows a feature found only in the shell (a dashed flag, `&&`, `;`, a
//! redirection, `$`, a backtick, an assignment, an unquoted pattern) is read
//! with the POSIX lexer and translated by the bash translation table. Every
//! translation is reported as a correction with its rule (`B01` to `B40`)
//! and certainty class. A translation either keeps the meaning of the
//! command (class `C`) or names its assumption (class `P`); a probable
//! translation of a changing program is not applied and yields
//! `E_AMBIGUOUS` with ranked candidates. Targets of changes (working
//! directory, `base`, paths, privileges) are never guessed: commands that
//! cannot be translated yield an error with a ready fix where one exists.
//!
//! # Examples
//!
//! ```
//! use nurt_correct::bash;
//!
//! let translation = bash::translate("rm -rf /srv/app/build").expect("a bash habit");
//! assert_eq!(translation.text(), "remove \"/srv/app/build\"");
//! assert_eq!(translation.rules[0].rule.to_string(), "B01");
//! assert!(bash::translate("remove \"/srv/app/build\"").is_none());
//! ```

mod admin;
mod awk;
mod brace;
mod catalog;
mod compound;
mod construct;
mod cut;
mod detect;
mod engine;
mod find;
mod lex;
mod params;
mod pattern;
mod produce;
mod program;
mod protect;
mod runfilter;
mod sed;
mod session;
mod syntax;
mod table;
mod template;
mod tr;
mod tree;
mod value;

use nurt_contracts::ast::AstDocument;
use nurt_contracts::error::Error;

use crate::record::Correction;

pub use lex::{
    HereDoc, LexError, Operator, PosixToken, PosixTokenKind, Quoting, Redirect, RedirectOp, Word,
    WordPart, lex,
};
pub use params::{ParamKind, Rewritten, ScriptParam, rewrite_positionals};
pub use table::{BashTable, TABLE_FORMAT, TableError};

pub(crate) use program::split_run_options;

/// How the translated text is executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Mode {
    /// One call: `let` statements and one pipeline; a probable translation
    /// of a changing program yields `E_AMBIGUOUS`, and two statements joined
    /// by `&&` or `;` yield their separate programs as next steps.
    #[default]
    Live,
    /// A script: every statement becomes its own pipeline and the script
    /// stops at the first error; probable translations are applied with
    /// their assumptions. The caller states that the text is a script in the
    /// language of the translator, so a statement is not checked for being a
    /// habit of that language; `nurt migrate` is the caller and it refuses
    /// program files (`.nurt`) before any translation.
    Script,
}

/// Lookup of the programs of the system, so that a command whose flag has no
/// equivalent in Nurt can run as the program.
pub trait ProgramFinder: std::fmt::Debug {
    /// Whether the system has a program of that name.
    fn is_program(&self, name: &str) -> bool;
}

/// A fixed set of program names, for tests and for callers that must not
/// depend on the machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedPrograms(pub Vec<String>);

impl ProgramFinder for NamedPrograms {
    /// Reports whether the name is a known program.
    fn is_program(&self, name: &str) -> bool {
        self.0.iter().any(|known| known == name)
    }
}

/// A function defined earlier in the script, so that a call of it is a call
/// and not a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionSignature {
    /// Name of the function.
    pub name: String,
    /// Number of its parameters.
    pub params: usize,
}

/// Context of a translation.
#[derive(Debug, Clone, Copy, Default)]
pub struct TranslateContext<'a> {
    /// Call parameter `base`: the directory relative paths are resolved
    /// against. Without it a relative path is an error.
    pub base: Option<&'a str>,
    /// Names of results bound with `let` earlier in the program or script.
    pub lets: &'a [String],
    /// Functions defined earlier in the script.
    pub functions: &'a [FunctionSignature],
    /// Execution mode.
    pub mode: Mode,
}

/// Result of a translation.
#[derive(Debug, Clone, PartialEq)]
pub struct Translation {
    /// The translated program as a surface tree; spans point into the input.
    pub tree: AstDocument,
    /// Corrections applied, in source order.
    pub rules: Vec<Correction>,
    /// Assumptions of probable translations.
    pub assumptions: Vec<Assumption>,
    /// Other interpretations of a probable translation, the likeliest first;
    /// at most three.
    pub alternatives: Vec<AstDocument>,
}

impl Translation {
    /// Returns the canonical text of every alternative, in rank order.
    ///
    /// # Examples
    ///
    /// ```
    /// let translation = nurt_correct::bash::translate("grep -rl \"oldName(\" /srv/app").expect("a bash habit");
    /// assert_eq!(translation.text(), "search \"oldName(\" \"/srv/app\" output: files");
    /// assert_eq!(translation.alternative_texts(), vec!["search /oldName\\(/ \"/srv/app\" output: files".to_owned()]);
    /// ```
    /// The example shows the use of `alternative_texts`.
    #[must_use]
    pub fn alternative_texts(&self) -> Vec<String> {
        self.alternatives.iter().map(tree::print_document).collect()
    }

    /// Returns the canonical text of the translated program.
    ///
    /// # Examples
    ///
    /// ```
    /// let translation = nurt_correct::bash::translate("mkdir -p /srv/out").expect("a bash habit");
    /// assert_eq!(translation.text(), "create \"/srv/out\" type: directory");
    /// ```
    /// The example shows the use of `text`.
    #[must_use]
    pub fn text(&self) -> String {
        tree::print_document(&self.tree)
    }
}

/// An assumption made by a probable translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assumption {
    /// Rule of the translation, for example `B15`.
    pub rule: String,
    /// The assumption in English.
    pub text: String,
}

/// Whether the text is a command written in bash notation rather than a
/// Nurt program.
///
/// # Examples
///
/// ```
/// use nurt_correct::bash::detect;
///
/// assert!(detect("find /a -name \"*.go\""));
/// assert!(!detect("find \"/a\" glob: \"*.go\""));
/// assert!(!detect("cat /a/b"));
/// ```
/// The example shows the use of `detect`.
#[must_use]
pub fn detect(input: &str) -> bool {
    let Ok(table) = BashTable::embedded() else {
        return false;
    };
    lex(input).is_ok_and(|tokens| detect::is_habit(table, &tokens))
}

/// Whether the reading command `word` of the shell means, without its
/// options, something other than the Nurt command of the same meaning: an
/// option of the table gives the default of Nurt (`default`) and names other
/// arguments for the call without it (`absent`). `ls` without `-a` hides the
/// entries whose name starts with a dot, `list` shows them. Such a word is
/// translated by the table also without a feature of the shell, so that the
/// arguments are not lost.
///
/// The word reads when no stage of its templates in the table is a command
/// that changes the world or runs a program (`[effects]` of the table, which
/// lists the commands of Nurt, not the words of the shell). Of the entries
/// with such an option (`rm`, `cp`, `mkdir`, `ls`, `curl`, `gzip`, `gunzip`,
/// `xz`, `bzip2`) only `ls` reads: its templates are `list` and `find`. The
/// others keep the translation of their name, as do `head` and `tail`, whose
/// option names a number of lines for the call without `-n`, which is no
/// default of Nurt.
///
/// # Examples
///
/// ```
/// use nurt_correct::bash::default_differs;
///
/// assert!(default_differs("ls"));
/// assert!(!default_differs("cat"));
/// assert!(!default_differs("head"));
/// for changing in ["rm", "cp", "mkdir", "curl", "gzip", "gunzip", "xz", "bzip2"] {
///     assert!(!default_differs(changing), "{changing}");
/// }
/// ```
/// The example shows the use of `default_differs`.
#[must_use]
pub fn default_differs(word: &str) -> bool {
    let Ok(table) = BashTable::embedded() else {
        return false;
    };
    table.command(&[word.to_owned()]).is_some_and(|entry| {
        // The effects of the table are names of commands of Nurt, so the
        // stages of the templates are asked, never the word of the shell.
        let mut stages = entry
            .template
            .iter()
            .chain(entry.forms.iter().map(|form| &form.template))
            .flat_map(|template| &template.stages)
            .peekable();
        stages.peek().is_some()
            && !stages.any(|stage| table.has_effect(&stage.name))
            && entry
                .options
                .iter()
                .any(|option| option.default && !option.absent.is_empty())
    })
}

/// Whether the text starts with a word of the habit word set and shows no
/// Nurt notation, whether or not it shows a feature of the shell.
///
/// For a first word that has a meaning in Nurt, such as `cat`, this is not
/// enough to tell a habit from a program: use [`detect`]. For a word that
/// has none, such as `touch`, it is.
///
/// # Examples
///
/// ```
/// use nurt_correct::bash::{detect, detect_by_word};
///
/// assert!(detect_by_word("touch /srv/app/a.txt"));
/// assert!(!detect("touch /srv/app/a.txt"));
/// assert!(!detect_by_word("touch /srv/app/a.txt glob: \"*\""));
/// ```
/// The example shows the use of `detect_by_word`.
#[must_use]
pub fn detect_by_word(input: &str) -> bool {
    let Ok(table) = BashTable::embedded() else {
        return false;
    };
    lex(input).is_ok_and(|tokens| detect::is_habit_by_word(table, &tokens))
}

/// Translates a statement that [`detect_by_word`] recognizes, with the
/// embedded table.
///
/// Returns `None` when the text does not start with a habit word.
///
/// # Errors
///
/// As [`translate_with`].
///
/// # Examples
///
/// ```
/// use nurt_correct::bash::{TranslateContext, translate_by_word};
///
/// let translation = translate_by_word("touch /srv/app/a.txt", &TranslateContext::default())
///     .expect("a habit word")
///     .expect("a translation");
/// assert_eq!(translation.text(), "create \"/srv/app/a.txt\" type: file on_exists: touch");
/// ```
/// The example shows the use of `translate_by_word`.
#[must_use]
pub fn translate_by_word(
    input: &str,
    context: &TranslateContext<'_>,
) -> Option<Result<Translation, Error>> {
    match BashTable::embedded() {
        Ok(table) => session::translate_by_word(input, context, table, None),
        Err(error) => Some(Err(Error::new(
            nurt_contracts::error::ErrorCode::InternalCorrection,
            format!("invalid bash translation table: {error}"),
        ))),
    }
}

/// Translates a Nurt line that starts with a program of the system, written
/// like a shell command, with the embedded table.
///
/// `make test -j4` is `run ["make", "test", "-j4"]`, in the directory of
/// the call. The prefix `^` runs the program although Nurt has a command or a
/// translation of the same name: `^sort -u` is `run ["sort", "-u"]`. Returns
/// `None` when the text holds no word.
///
/// # Errors
///
/// As [`translate_with`].
///
/// # Examples
///
/// ```
/// use nurt_correct::bash::{TranslateContext, translate_program};
///
/// let translation = translate_program("make test -j4", &TranslateContext::default())
///     .expect("a word")
///     .expect("a translation");
/// assert_eq!(translation.text(), "run [\"make\", \"test\", \"-j4\"]");
/// let forced = translate_program("^sort -u", &TranslateContext::default())
///     .expect("a word")
///     .expect("a translation");
/// assert_eq!(forced.text(), "run [\"sort\", \"-u\"]");
/// ```
/// The example shows the use of `translate_program`.
#[must_use]
pub fn translate_program(
    input: &str,
    context: &TranslateContext<'_>,
) -> Option<Result<Translation, Error>> {
    match BashTable::embedded() {
        Ok(table) => session::translate_program(input, context, table),
        Err(error) => Some(Err(Error::new(
            nurt_contracts::error::ErrorCode::InternalCorrection,
            format!("invalid bash translation table: {error}"),
        ))),
    }
}

/// Translates a bash command in a live call without `base` and without
/// known `let` names.
///
/// Returns `None` when the text is not a bash habit or when the translation
/// ends with an error; [`translate_with`] returns the error.
///
/// # Examples
///
/// ```
/// let translation = nurt_correct::bash::translate("cd /srv/app && go test ./...").expect("a bash habit");
/// assert_eq!(translation.text(), "run [\"go\", \"test\", \"./...\"] cwd: \"/srv/app\"");
/// ```
/// The example shows the use of `translate`.
#[must_use]
pub fn translate(input: &str) -> Option<Translation> {
    translate_with(input, &TranslateContext::default()).and_then(Result::ok)
}

/// Translates a bash command with the embedded table.
///
/// Returns `None` when the text is not a bash habit; in script mode every
/// statement is translated.
///
/// # Errors
///
/// The inner result is an [`Error`] with the code `E_UNCORRECTABLE`,
/// `E_ONE_EFFECT`, `E_AMBIGUOUS` or `E_PATH_RELATIVE`, with ready fixes,
/// next steps or candidates where they exist. An invalid embedded table
/// yields `E_INTERNAL_CORRECTION`.
///
/// # Examples
///
/// ```
/// use nurt_contracts::error::ErrorCode;
/// use nurt_correct::bash::{TranslateContext, translate_with};
///
/// let translation = translate_with("sudo rm -f /etc/x", &TranslateContext::default())
///     .expect("a bash habit")
///     .expect("sudo is translated");
/// assert_eq!(translation.text(), "remove \"/etc/x\" privilege: elevated");
///
/// let error = translate_with("sudo -i", &TranslateContext::default())
///     .expect("a bash habit")
///     .expect_err("an elevated session is not a command");
/// assert_eq!(error.code(), ErrorCode::Ambiguous);
/// ```
/// The example shows the use of `translate_with`.
#[must_use]
pub fn translate_with(
    input: &str,
    context: &TranslateContext<'_>,
) -> Option<Result<Translation, Error>> {
    match BashTable::embedded() {
        Ok(table) => translate_with_table(input, context, table),
        Err(error) => Some(Err(Error::new(
            nurt_contracts::error::ErrorCode::InternalCorrection,
            format!("invalid bash translation table: {error}"),
        ))),
    }
}

/// Translates a bash command with the given table.
///
/// Returns `None` when the text is not a bash habit.
///
/// # Errors
///
/// As [`translate_with`].
#[must_use]
pub fn translate_with_table(
    input: &str,
    context: &TranslateContext<'_>,
    table: &BashTable,
) -> Option<Result<Translation, Error>> {
    session::translate(input, context, table, None)
}

/// Translates a bash command like [`translate_with`], and lets a command
/// whose flag has no equivalent in Nurt run as the program, where `programs`
/// has it.
///
/// The program runs as written, without a shell, and the translation reports
/// the correction `B61` and the assumption `fallback: run`. Where `programs`
/// does not have the program, the error of [`translate_with`] stays.
///
/// # Errors
///
/// As [`translate_with`].
///
/// # Examples
///
/// ```
/// use nurt_correct::bash::{NamedPrograms, TranslateContext, translate_with_programs};
///
/// let programs = NamedPrograms(vec!["grep".to_owned()]);
/// let translation = translate_with_programs(
///     "grep --null-data a /srv/app/a.txt",
///     &TranslateContext::default(),
///     &programs,
/// )
/// .expect("a bash habit")
/// .expect("a translation");
/// assert_eq!(translation.text(), "run [\"grep\", \"--null-data\", \"a\", \"/srv/app/a.txt\"]");
/// assert_eq!(translation.rules[0].rule.to_string(), "B61");
/// ```
/// The example shows the use of `translate_with_programs`.
#[must_use]
pub fn translate_with_programs(
    input: &str,
    context: &TranslateContext<'_>,
    programs: &dyn ProgramFinder,
) -> Option<Result<Translation, Error>> {
    match BashTable::embedded() {
        Ok(table) => session::translate(input, context, table, Some(programs)),
        Err(error) => Some(Err(Error::new(
            nurt_contracts::error::ErrorCode::InternalCorrection,
            format!("invalid bash translation table: {error}"),
        ))),
    }
}

/// Translates a statement that [`detect_by_word`] recognizes like
/// [`translate_by_word`], with the program fallback of
/// [`translate_with_programs`].
///
/// # Errors
///
/// As [`translate_with`].
#[must_use]
pub fn translate_by_word_with_programs(
    input: &str,
    context: &TranslateContext<'_>,
    programs: &dyn ProgramFinder,
) -> Option<Result<Translation, Error>> {
    match BashTable::embedded() {
        Ok(table) => session::translate_by_word(input, context, table, Some(programs)),
        Err(error) => Some(Err(Error::new(
            nurt_contracts::error::ErrorCode::InternalCorrection,
            format!("invalid bash translation table: {error}"),
        ))),
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::error::ErrorCode;

    use super::*;

    /// Returns the error of the translation of the input for the tests.
    fn failure(input: &str) -> Error {
        translate_with(input, &TranslateContext::default())
            .expect("a bash habit")
            .expect_err("an error")
    }

    /// Covers the case: of the words of the table only ls reads and means another thing without its options.
    #[test]
    fn only_ls_reads_and_differs_from_its_nurt_command_without_options() {
        let table = BashTable::embedded().expect("the embedded table");
        let differing: Vec<&str> = table
            .commands
            .iter()
            .filter_map(|entry| match entry.words.as_slice() {
                [word] => Some(word.as_str()),
                _ => None,
            })
            .filter(|word| default_differs(word))
            .collect();
        assert_eq!(differing, ["ls"]);
        // The entries with the same kind of option that change the world.
        for word in ["rm", "cp", "mkdir", "curl", "gzip", "gunzip", "xz", "bzip2"] {
            let entry = table.command(&[word.to_owned()]).expect("an entry");
            assert!(
                entry
                    .options
                    .iter()
                    .any(|option| option.default && !option.absent.is_empty()),
                "{word}"
            );
            assert!(!default_differs(word), "{word}");
        }
    }

    /// Covers the case: sed with several expressions is not translated.
    #[test]
    fn sed_with_several_expressions_is_not_translated() {
        assert_eq!(
            failure("sed -i -e 's/a/b/' -e 's/c/d/' /srv/f").code(),
            ErrorCode::Uncorrectable
        );
        assert!(translate("sed -i -e 's/a/b/' /srv/f").is_some());
    }

    /// Covers the case: sed replacement with case conversion is not translated.
    #[test]
    fn sed_replacement_with_case_conversion_is_not_translated() {
        assert_eq!(
            failure(r"sed -i 's/a/\U&/' /srv/f").code(),
            ErrorCode::Uncorrectable
        );
    }

    /// Covers the case: env prefix keeps the text of a quoted value.
    #[test]
    fn env_prefix_keeps_the_text_of_a_quoted_value() {
        let translation = translate("cd /srv/app && env FOO=\"a b\" make").expect("a bash habit");
        assert_eq!(
            translation.text(),
            "run [\"make\"] cwd: \"/srv/app\" env: {\"FOO\": \"a b\"}"
        );
    }

    /// Covers the case: environment values with expansions are rejected.
    #[test]
    fn environment_values_with_expansions_are_rejected() {
        for input in [
            "cd /srv/app && export PATH=$PATH:/opt/bin && make",
            "cd /srv/app && FOO=$BAR make",
        ] {
            assert_eq!(failure(input).code(), ErrorCode::Uncorrectable, "{input}");
        }
    }

    /// Covers the case: deeply nested prefixes are an error not a stack overflow.
    #[test]
    fn deeply_nested_prefixes_are_an_error_not_a_stack_overflow() {
        let nested = format!("cd /srv/app && {}make", "time ".repeat(200));
        assert_eq!(failure(&nested).code(), ErrorCode::Uncorrectable);
        assert!(translate("cd /srv/app && time time make").is_some());
    }

    /// Covers the case: remote name of a download ignores the query.
    #[test]
    fn remote_name_of_a_download_ignores_the_query() {
        let context = TranslateContext {
            base: Some("/srv/dl"),
            ..TranslateContext::default()
        };
        let translation =
            translate_with("curl -O 'https://example.com/a.tar.gz?token=1'", &context)
                .expect("a bash habit")
                .expect("a translation");
        assert!(translation.text().contains("save: \"/srv/dl/a.tar.gz\""));
    }

    /// Covers the case: multibyte text is kept in a translation.
    #[test]
    fn multibyte_text_is_kept_in_a_translation() {
        let translation = translate("rm -rf \"/srv/zażółć\"").expect("a bash habit");
        assert_eq!(translation.text(), "remove \"/srv/zażółć\"");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
