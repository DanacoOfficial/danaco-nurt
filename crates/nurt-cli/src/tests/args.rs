// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/tests/args.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (args).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn empty_command_line_starts_a_session() {
    assert_eq!(
        resolve(&[]),
        Invocation::Subcommand {
            name: "repl",
            args: Vec::new()
        }
    );
}

#[test]
fn options_stop_at_the_first_program_word() {
    let (flags, rest) = parse_flags(&words("--preview find --json"), EXEC_FLAGS, false).unwrap();
    assert!(flags.preview);
    assert_eq!(flags.format, None);
    assert_eq!(rest, words("find --json"));
}

#[test]
fn interleaved_options_follow_positional_arguments() {
    let (flags, rest) =
        parse_flags(&words("file.nurt --preview --limit=7"), SCRIPT_FLAGS, true).unwrap();
    assert!(flags.preview);
    assert_eq!(flags.limit, Some(7));
    assert_eq!(rest, words("file.nurt"));
}

#[test]
fn values_are_validated() {
    for bad in [
        "--limit x",
        "--variant d",
        "--format yaml",
        "--verbosity loud",
    ] {
        let error = parse_flags(&words(bad), EXEC_FLAGS, false).unwrap_err();
        assert!(matches!(error, CliError::Usage(_)), "{bad}");
    }
    let error = parse_flags(&words("--limit"), EXEC_FLAGS, false).unwrap_err();
    assert!(matches!(error, CliError::Usage(_)));
}

#[test]
fn unknown_and_misused_options_are_rejected() {
    assert!(parse_flags(&words("--bogus"), EXEC_FLAGS, false).is_err());
    assert!(parse_flags(&words("--preview=yes"), EXEC_FLAGS, false).is_err());
    assert!(parse_flags(&words("--approve=yes"), EXEC_FLAGS, false).is_err());
    assert!(parse_flags(&words("-e x"), EXEC_FLAGS, false).is_err());
}

#[test]
fn trace_is_an_option_without_a_value() {
    let (flags, rest) = parse_flags(&words("--trace find"), EXEC_FLAGS, false).unwrap();
    assert!(flags.trace);
    assert_eq!(rest, words("find"));
    assert!(parse_flags(&words("--trace=yes"), EXEC_FLAGS, false).is_err());
    assert!(parse_flags(&words("--trace"), FMT_FLAGS, false).is_err());
}

/// The option `--answer` takes no value and is accepted by the commands that run a program.
#[test]
fn answer_is_an_option_without_a_value() {
    let (flags, rest) = parse_flags(&words("--answer find"), EXEC_FLAGS, false).unwrap();
    assert!(flags.answer);
    assert_eq!(rest, words("find"));
    assert!(parse_flags(&words("--answer=yes"), EXEC_FLAGS, false).is_err());
    assert!(parse_flags(&words("--answer"), SCRIPT_FLAGS, false).is_ok());
    assert!(parse_flags(&words("--answer"), FMT_FLAGS, false).is_err());
}

#[test]
fn double_dash_ends_the_options() {
    let (flags, rest) = parse_flags(&words("-- --preview"), EXEC_FLAGS, true).unwrap();
    assert!(!flags.preview);
    assert_eq!(rest, words("--preview"));
}

#[test]
fn values_follow_an_equals_sign_or_the_next_word() {
    let (flags, rest) = parse_flags(
        &words("--variant=c --format=compact --limit=9 --verbosity=detailed find"),
        EXEC_FLAGS,
        false,
    )
    .unwrap();
    assert_eq!(flags.variant, Some(SyntaxVariant::C));
    assert_eq!(flags.format, Some(OutputFormat::Compact));
    assert_eq!(flags.limit, Some(9));
    assert_eq!(flags.verbosity, Some(Verbosity::Detailed));
    assert_eq!(rest, words("find"));
}

#[test]
fn json_and_format_set_the_same_option_and_the_last_wins() {
    let (flags, _) = parse_flags(&words("--format text --json"), EXEC_FLAGS, false).unwrap();
    assert_eq!(flags.format, Some(OutputFormat::Json));
    let (flags, _) = parse_flags(&words("--json --format markdown"), EXEC_FLAGS, false).unwrap();
    assert_eq!(flags.format, Some(OutputFormat::Markdown));
}

#[test]
fn check_options_take_the_program_text_and_a_file() {
    let (flags, rest) =
        parse_flags(&words("-e count --variant b file.nurt"), CHECK_FLAGS, true).unwrap();
    assert_eq!(flags.program.as_deref(), Some("count"));
    assert_eq!(flags.variant, Some(SyntaxVariant::B));
    assert_eq!(rest, words("file.nurt"));
    let (flags, _) = parse_flags(&words("-e=a=b"), CHECK_FLAGS, true).unwrap();
    assert_eq!(flags.program.as_deref(), Some("a=b"));
}

#[test]
fn ast_options_take_the_notations() {
    let (flags, rest) = parse_flags(&words("--from a --to=json -"), AST_FLAGS, true).unwrap();
    assert_eq!(flags.from.as_deref(), Some("a"));
    assert_eq!(flags.to.as_deref(), Some("json"));
    assert_eq!(rest, words("-"));
    assert!(parse_flags(&words("--variant a"), AST_FLAGS, true).is_err());
    assert!(parse_flags(&words("--from"), AST_FLAGS, true).is_err());
}

#[test]
fn options_of_other_subcommands_are_rejected() {
    for (flags, option) in [
        (SCRIPT_FLAGS, "--variant"),
        (SCRIPT_FLAGS, "--cursor"),
        (FMT_FLAGS, "--preview"),
        (FMT_FLAGS, "--approve"),
        (CHECK_FLAGS, "--limit"),
    ] {
        let error = parse_flags(&words(&format!("{option} x")), flags, true).unwrap_err();
        assert_eq!(
            error,
            CliError::Usage(format!("unknown option `{option}`")),
            "{option}"
        );
    }
}

#[test]
fn a_lone_dash_and_non_ascii_words_are_positional() {
    let (flags, rest) = parse_flags(&words("- \u{142}\u{f3}d\u{17a}"), EXEC_FLAGS, true).unwrap();
    assert_eq!(flags, Flags::default());
    assert_eq!(rest, words("- \u{142}\u{f3}d\u{17a}"));
}

#[test]
fn limit_must_be_a_number_that_fits_the_type() {
    for bad in [
        "--limit -1",
        "--limit 4294967296",
        "--limit 1.5",
        "--limit=",
    ] {
        assert!(
            parse_flags(&words(bad), EXEC_FLAGS, false).is_err(),
            "{bad}"
        );
    }
    let (flags, _) = parse_flags(&words("--limit 4294967295"), EXEC_FLAGS, false).unwrap();
    assert_eq!(flags.limit, Some(u32::MAX));
}

#[test]
fn version_and_help_options_resolve_before_subcommands() {
    assert_eq!(resolve(&words("-V")), Invocation::Version { full: false });
    assert_eq!(
        resolve(&words("--version x")),
        Invocation::Version { full: true }
    );
    assert_eq!(resolve(&words("-h")), Invocation::Help);
    assert_eq!(resolve(&words("--help check")), Invocation::Help);
}

#[test]
fn help_is_asked_by_the_first_argument_after_the_subcommand() {
    assert!(wants_help(&words("--help")));
    assert!(wants_help(&words("-h extra")));
    assert!(!wants_help(&words("")));
    assert!(!wants_help(&words("-e count --help")));
    assert!(!wants_help(&words("help")));
}

#[test]
fn subcommand_arguments_exclude_its_name() {
    assert_eq!(
        resolve(&words("check -e count")),
        Invocation::Subcommand {
            name: "check",
            args: words("-e count")
        }
    );
    assert_eq!(
        resolve(&words("count |> first")),
        Invocation::Program {
            args: words("count |> first")
        }
    );
}

#[test]
fn named_values_are_stored() {
    let (flags, _) = parse_flags(
        &words("--variant b --format markdown --verbosity quiet --cursor c_1"),
        EXEC_FLAGS,
        false,
    )
    .unwrap();
    assert_eq!(flags.variant, Some(SyntaxVariant::B));
    assert_eq!(flags.format, Some(OutputFormat::Markdown));
    assert_eq!(flags.verbosity, Some(Verbosity::Quiet));
    assert_eq!(flags.cursor.as_deref(), Some("c_1"));
}

#[test]
fn shell_options_select_the_shell_entry() {
    for text in [
        "-c x",
        "-l",
        "--login",
        "-lc x",
        "-i",
        "-",
        "--posix -c x",
        "-cl x",
    ] {
        assert_eq!(
            resolve(&words(text)),
            Invocation::Shell { args: words(text) },
            "{text}"
        );
    }
    for text in ["-x", "-lx", "--lc", "-cx"] {
        assert!(
            matches!(resolve(&words(text)), Invocation::Program { .. }),
            "{text}"
        );
    }
}

#[test]
fn an_existing_program_file_runs_as_a_file_with_its_arguments() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("clean.nurt");
    std::fs::write(&file, "#!/usr/bin/env nurt\ncount\n").unwrap();
    let mut args = vec![file.display().to_string()];
    args.extend(words("dir: /srv dry"));
    assert_eq!(
        resolve(&args),
        Invocation::Subcommand {
            name: RUN_FILE,
            args: args.clone()
        }
    );
    let missing = directory.path().join("absent.nurt").display().to_string();
    assert!(matches!(resolve(&[missing]), Invocation::Program { .. }));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
