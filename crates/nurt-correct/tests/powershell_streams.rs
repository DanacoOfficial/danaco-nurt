// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/powershell_streams.rs
// Responsibility:   Translation of the streams of PowerShell: `Tee-Object`, redirections of a program, `Start-Process -Redirect…` and the clients of sockets.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the streams of PowerShell: `Tee-Object` after a program is
//! `tee:`, `2>&1` and `*>&1` are `merge_stderr`, `> F`, `2> F` and `*> F` are
//! `stdout:` and `stderr:`, `Start-Process -RedirectStandard…` are the same
//! parameters, and `New-Object …TcpClient(host, port)` is `net.tcp`.

use nurt_contracts::error::{Error, ErrorCode};
use nurt_correct::powershell::{Mode, TranslateContext, translate_with};

/// Result of a test whose helpers report a missing translation or error.
type Outcome = Result<(), Box<dyn std::error::Error>>;

fn context() -> TranslateContext<'static> {
    TranslateContext {
        mode: Mode::Script,
        base: Some("/srv"),
        ..TranslateContext::default()
    }
}

fn text(input: &str) -> Result<String, String> {
    match translate_with(input, &context()) {
        Some(Ok(translation)) => Ok(translation.text()),
        Some(Err(error)) => Err(format!("{input:?}: {error:?}")),
        None => Err(format!("{input:?} is not a PowerShell habit")),
    }
}

fn error(input: &str) -> Result<Error, String> {
    match translate_with(input, &context()) {
        Some(Err(error)) => Ok(error),
        Some(Ok(translation)) => Err(format!("{input:?} became {:?}", translation.text())),
        None => Err(format!("{input:?} is not a PowerShell habit")),
    }
}

#[test]
fn tee_object_after_a_program_is_tee_of_its_run() -> Outcome {
    let translated = text("& git status | Tee-Object out.txt")?;
    assert!(
        translated.starts_with("run [\"git\", \"status\"]"),
        "{translated}"
    );
    assert!(translated.contains("tee: [\"out.txt\"]"), "{translated}");
    assert!(!translated.contains("mode:"), "{translated}");
    Ok(())
}

#[test]
fn tee_object_with_append_appends() -> Outcome {
    let translated = text("& git status | Tee-Object -FilePath out.txt -Append")?;
    assert!(translated.contains("tee: [\"out.txt\"]"), "{translated}");
    assert!(translated.contains("mode: append"), "{translated}");
    Ok(())
}

#[test]
fn tee_object_after_records_in_the_middle_has_no_form() -> Outcome {
    let refused = error("Get-ChildItem /srv | Tee-Object out.txt | Select-Object -First 1")?;
    assert_eq!(refused.code, ErrorCode::Uncorrectable);
    assert_eq!(refused.problem.as_deref(), Some("tee_without_program"));
    Ok(())
}

#[test]
fn tee_object_at_the_end_of_records_is_write() -> Outcome {
    let translated = text("Get-ChildItem /srv | Tee-Object out.txt")?;
    assert!(
        translated.ends_with("|> write \"out.txt\" mode: overwrite"),
        "{translated}"
    );
    Ok(())
}

#[test]
fn errors_are_merged_with_the_output_of_a_program() -> Outcome {
    for input in ["& git status 2>&1", "& git status *>&1"] {
        let translated = text(input)?;
        assert!(
            translated.contains("merge_stderr: true"),
            "{input}: {translated}"
        );
    }
    Ok(())
}

#[test]
fn the_output_of_a_program_is_redirected_to_a_file() -> Outcome {
    let translated = text("& git status > out.txt")?;
    assert!(translated.contains("stdout: \"out.txt\""), "{translated}");
    assert!(!translated.contains("mode:"), "{translated}");
    let appended = text("& git status >> out.txt")?;
    assert!(appended.contains("mode: append"), "{appended}");
    Ok(())
}

#[test]
fn the_errors_of_a_program_are_redirected_to_a_file() -> Outcome {
    let translated = text("& git status 2> err.txt")?;
    assert!(translated.contains("stderr: \"err.txt\""), "{translated}");
    assert!(!translated.contains("stdout:"), "{translated}");
    Ok(())
}

#[test]
fn every_stream_of_a_program_goes_to_one_file() -> Outcome {
    let translated = text("& git status *> all.txt")?;
    assert!(translated.contains("stdout: \"all.txt\""), "{translated}");
    assert!(translated.contains("stderr: stdout"), "{translated}");
    Ok(())
}

#[test]
fn the_warning_stream_of_a_program_has_no_form() -> Outcome {
    let refused = error("& git status 3> warn.txt")?;
    assert_eq!(refused.problem.as_deref(), Some("stream_redirection"));
    Ok(())
}

#[test]
fn start_process_redirects_its_streams() -> Outcome {
    let translated = text(
        "Start-Process app.exe -RedirectStandardOutput out.txt -RedirectStandardError err.txt -Wait",
    )?;
    assert!(translated.starts_with("run [\"app.exe\"]"), "{translated}");
    assert!(translated.contains("stdout: \"out.txt\""), "{translated}");
    assert!(translated.contains("stderr: \"err.txt\""), "{translated}");
    let input = text("Start-Process app.exe -RedirectStandardInput in.txt")?;
    assert!(input.contains("stdin_file: \"in.txt\""), "{input}");
    Ok(())
}

#[test]
fn a_tcp_client_with_a_host_and_a_port_is_net_tcp() -> Outcome {
    for input in [
        "New-Object System.Net.Sockets.TcpClient(\"example.org\", 80)",
        "New-Object System.Net.Sockets.TcpClient -ArgumentList \"example.org\", 80",
        "New-Object -TypeName System.Net.Sockets.TcpClient -ArgumentList example.org, 80",
    ] {
        let translated = text(input)?;
        assert_eq!(
            translated, "net.tcp \"example.org\" 80 receive: none",
            "{input}"
        );
    }
    Ok(())
}

#[test]
fn a_udp_client_is_net_udp() -> Outcome {
    let translated = text("New-Object Net.Sockets.UdpClient(\"192.0.2.5\", 514)")?;
    assert_eq!(translated, "net.udp \"192.0.2.5\" 514 receive: none");
    Ok(())
}

#[test]
fn other_objects_have_no_form() -> Outcome {
    let refused = error("New-Object System.Text.StringBuilder")?;
    assert_eq!(refused.problem.as_deref(), Some("new_object_type"));
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
