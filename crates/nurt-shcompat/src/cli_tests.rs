// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-shcompat/src/cli_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (cli_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::{CommandLine, parse_command_line};
use crate::dialect::Dialect;
use crate::request::Source;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn request(args: &[&str]) -> crate::request::Request {
    match parse_command_line(Dialect::Bash, "bash", &strings(args)).unwrap() {
        CommandLine::Run(request) => request,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn reads_command_string_with_name_and_arguments() {
    let request = request(&["-c", "echo hi", "me", "a", "b"]);
    assert_eq!(request.source, Source::Command("echo hi".to_owned()));
    assert_eq!(request.arg0, "me");
    assert_eq!(request.args, ["a", "b"]);
}

#[test]
fn reads_scripts_and_standard_input() {
    let request = request(&["script.sh", "x"]);
    assert!(matches!(request.source, Source::Script(_)));
    assert_eq!(request.arg0, "script.sh");
    assert_eq!(request.args, ["x"]);
    let request = request_stdin();
    assert_eq!(request.source, Source::Stdin);
}

fn request_stdin() -> crate::request::Request {
    request(&["-s", "p"])
}

#[test]
fn reads_options_and_named_options() {
    let request = request(&[
        "-eux", "-o", "pipefail", "-O", "extglob", "+O", "nullglob", "-c", "x",
    ]);
    assert!(request.options.errexit && request.options.nounset && request.options.xtrace);
    assert!(request.options.pipefail);
    assert_eq!(
        request.options.shopt,
        [("extglob".to_owned(), true), ("nullglob".to_owned(), false)]
    );
}

#[test]
fn reads_login_names_and_long_options() {
    let line =
        parse_command_line(Dialect::Bash, "-bash", &strings(&["--norc", "--posix"])).unwrap();
    let CommandLine::Run(request) = line else {
        panic!("expected a request")
    };
    assert!(request.options.login && request.options.posix);
    assert!(matches!(
        parse_command_line(Dialect::Bash, "bash", &strings(&["--version"])).unwrap(),
        CommandLine::Print { status: 0, .. }
    ));
}

#[test]
fn rejects_long_options_after_short_ones() {
    let error = parse_command_line(Dialect::Bash, "bash", &strings(&["-i", "--norc"])).unwrap_err();
    assert!(error.starts_with("--: invalid option\nUsage:\tbash "));
}

#[test]
fn lists_the_options_when_the_name_is_missing() {
    assert_eq!(request(&["-o"]).options.list_options, Some(true));
    assert_eq!(request(&["+o"]).options.list_options, Some(false));
    assert_eq!(request(&["-c", "x"]).options.list_options, None);
}

#[test]
fn takes_the_shell_name_from_the_program() {
    let line = parse_command_line(Dialect::Bash, "-rbash", &strings(&["-c", "x"])).unwrap();
    let CommandLine::Run(request) = line else {
        panic!("expected a request")
    };
    assert_eq!(request.arg0, "rbash");
    assert_eq!(request.options.program, "rbash");
    assert!(request.options.login && request.options.restricted);
}

#[test]
fn reports_errors() {
    assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["-c"])).is_err());
    assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["-Z"])).is_err());
    assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["--nonesuch"])).is_err());
    assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["-o", "nonesuch"])).is_err());
    assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["-O"])).is_err());
}

#[test]
fn double_dash_ends_the_options() {
    let request = request(&["--", "-x"]);
    assert!(matches!(request.source, Source::Script(_)));
    assert!(!request.options.xtrace);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
