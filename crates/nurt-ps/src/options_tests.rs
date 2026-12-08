// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-ps/src/options_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (options_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn no_arguments_start_the_interactive_session() {
    let options = parse(&[]).unwrap();
    assert_eq!(options.source, Source::Interactive);
    assert_eq!(options.output_format, Format::Text);
}

#[test]
fn command_takes_the_rest_of_the_line_joined_with_spaces() {
    let options = parse(&strings(&["-NoProfile", "-c", "Get-Date", "-Format", "o"])).unwrap();
    assert!(options.no_profile);
    assert_eq!(
        options.source,
        Source::Command("Get-Date -Format o".to_owned())
    );
}

#[test]
fn command_dash_reads_the_standard_input() {
    let options = parse(&strings(&["-Command", "-"])).unwrap();
    assert_eq!(options.source, Source::CommandFromStdin);
    let options = parse(&strings(&["-"])).unwrap();
    assert_eq!(options.source, Source::CommandFromStdin);
}

#[test]
fn command_without_text_is_an_error() {
    assert!(parse(&strings(&["-Command"])).is_err());
}

#[test]
fn file_takes_the_path_and_the_arguments() {
    let options = parse(&strings(&["-File", "run.ps1", "-Name", "x", "y"])).unwrap();
    assert_eq!(
        options.source,
        Source::File {
            path: "run.ps1".to_owned(),
            args: strings(&["-Name", "x", "y"]),
        }
    );
}

#[test]
fn a_bare_path_is_a_script() {
    let options = parse(&strings(&["script.ps1", "one"])).unwrap();
    assert_eq!(
        options.source,
        Source::File {
            path: "script.ps1".to_owned(),
            args: strings(&["one"]),
        }
    );
}

#[test]
fn option_names_are_case_insensitive_and_may_be_abbreviated() {
    let options = parse(&strings(&["-NOLOGO", "-nonint", "-noe"])).unwrap();
    assert!(options.no_logo);
    assert!(options.non_interactive);
    assert!(options.no_exit);
}

#[test]
fn an_ambiguous_prefix_is_an_error() {
    let error = parse(&strings(&["-no"])).unwrap_err();
    assert!(error.starts_with("Unrecognized option '-no'"));
}

#[test]
fn an_unknown_option_is_an_error() {
    assert!(parse(&strings(&["-Frobnicate"])).is_err());
}

#[test]
fn execution_policy_is_kept_and_ignored() {
    let options = parse(&strings(&["-ep", "Bypass", "-c", "1"])).unwrap();
    assert_eq!(options.execution_policy.as_deref(), Some("Bypass"));
}

#[test]
fn formats_accept_text_and_xml_after_a_colon_or_a_space() {
    let options = parse(&strings(&["-OutputFormat:xml", "-InputFormat", "Text"])).unwrap();
    assert_eq!(options.output_format, Format::Xml);
    assert_eq!(options.input_format, Some(Format::Text));
    assert!(parse(&strings(&["-OutputFormat", "json"])).is_err());
}

#[test]
fn version_and_help_flags() {
    assert!(parse(&strings(&["-v"])).unwrap().show_version);
    assert!(parse(&strings(&["-?"])).unwrap().show_help);
    assert!(parse(&strings(&["--help"])).unwrap().show_help);
}

#[test]
fn working_directory_is_read() {
    let options = parse(&strings(&["-wd", "/tmp", "-c", "1"])).unwrap();
    assert_eq!(options.working_directory, Some(PathBuf::from("/tmp")));
}

#[test]
fn options_without_effect_give_warnings() {
    let options = parse(&strings(&["-STA", "-WindowStyle", "Hidden", "-c", "1"])).unwrap();
    assert_eq!(options.warnings.len(), 2);
}

#[test]
fn remoting_server_modes_are_errors() {
    let error = parse(&strings(&["-SSHServerMode"])).unwrap_err();
    assert!(error.starts_with("E_PSRP_UNSUPPORTED"));
}

#[test]
fn a_missing_value_is_an_error() {
    assert!(parse(&strings(&["-OutputFormat"])).is_err());
    assert!(parse(&strings(&["-File"])).is_err());
}

#[test]
fn encoded_command_keeps_the_text() {
    let options = parse(&strings(&["-e", "QQBCAEMA"])).unwrap();
    assert_eq!(options.source, Source::Encoded("QQBCAEMA".to_owned()));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
