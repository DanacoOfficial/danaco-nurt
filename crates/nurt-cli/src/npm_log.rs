// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::npm_log
// Responsibility:   The recorded run of the npm commands that change the files of a project.
// Dependencies:     nurt-npm, nurt-core, nurt-contracts, nurt-interp-host
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The recorded run of the npm commands that change a project.
//!
//! `npm install`, `ci`, `uninstall`, `update` and `prune` change
//! `node_modules`, `package.json` and `package-lock.json` of the project. The
//! host runs such a command as one program `run` of the Nurt engine: the same
//! executable as `npm` (the variable `NURT_PERSONALITY`), with the project
//! folder watched (`track_changes: scan`). The change tracker of `run` keeps
//! the previous content of the files and records the changes as one log
//! entry, so one `nurt undo` reverses the whole command. The output of npm is
//! written to the standard output and the standard error after the command
//! ends, and the exit code is the one of npm.
//!
//! The variable `NURT_NPM_TRASH` with the value `off` runs npm without the
//! trash; the inner run sets it, so the command is recorded once. When the
//! engine cannot be opened or the program does not start, npm runs without
//! the trash.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::Request;
use nurt_core::{Engine, EngineConfig, Frontend, LanguageFrontend, UnavailableFrontend};
use nurt_interp_host::{Invocation, PERSONALITY_VARIABLE};

/// The variable that turns the trash of the npm commands off.
pub const LOG_VARIABLE: &str = "NURT_NPM_TRASH";

/// Whether the trash of the npm commands is switched off.
fn switched_off() -> bool {
    std::env::var(LOG_VARIABLE).is_ok_and(|value| value.eq_ignore_ascii_case("off"))
}

/// A text literal of the Nurt language.
fn text_literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for c in text.chars() {
        match c {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

/// A path as a text literal with `/` as the separator.
fn path_literal(path: &Path) -> String {
    text_literal(&path.to_string_lossy().replace('\\', "/"))
}

/// The program `run` of the npm command: the executable with its arguments,
/// the working folder, the project folder watched and no time limits.
fn program(executable: &Path, arguments: &[String], cwd: &Path, project: &Path) -> String {
    let mut command = vec![path_literal(executable)];
    command.extend(arguments.iter().map(|argument| text_literal(argument)));
    format!(
        "run [{}] cwd: {} env: {{{}: \"npm\", {}: \"off\"}} watch: [{}] track_changes: scan wait: forever timeout: 0s idle_timeout: 0s show: none",
        command.join(", "),
        path_literal(cwd),
        text_literal(PERSONALITY_VARIABLE),
        text_literal(LOG_VARIABLE),
        path_literal(project)
    )
}

/// Copies the content of a spool file to a stream; a missing file is no output.
fn replay(file: Option<&str>, stream: &mut dyn Write) {
    if let Some(path) = file
        && let Ok(content) = std::fs::read(path)
    {
        stream.write_all(&content).ok();
        stream.flush().ok();
    }
}

/// Runs the npm command of the invocation through the engine with the project
/// folder `project` watched and returns the exit code of npm, or `None` when
/// the trash is off, an argument is not valid Unicode, the engine cannot be
/// opened or the program did not start; the caller then runs npm directly.
#[must_use]
pub fn run_logged(invocation: &Invocation, project: &Path) -> Option<i32> {
    if switched_off() {
        return None;
    }
    let arguments = invocation
        .args
        .iter()
        .map(|argument| argument.to_str().map(str::to_owned))
        .collect::<Option<Vec<String>>>()?;
    let executable = std::env::current_exe().ok()?;
    let cwd = std::env::current_dir().ok()?;
    let frontend: Arc<dyn Frontend> = match LanguageFrontend::new() {
        Ok(frontend) => Arc::new(frontend),
        Err(_) => Arc::new(UnavailableFrontend),
    };
    let engine = Engine::open(EngineConfig::system().with_frontend(frontend)).ok()?;
    let request = Request::program(program(&executable, &arguments, &cwd, project));
    let response = engine.run(&request);
    let exec = response.report.exec.as_ref()?.to_plain_json();
    let code = exec
        .get("exit_code")
        .and_then(serde_json::Value::as_i64)
        .and_then(|code| i32::try_from(code).ok())?;
    replay(
        exec.get("stdout_file").and_then(serde_json::Value::as_str),
        &mut std::io::stdout(),
    );
    replay(
        exec.get("stderr_file").and_then(serde_json::Value::as_str),
        &mut std::io::stderr(),
    );
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the program runs npm with the project watched.
    #[test]
    fn the_program_runs_npm_with_the_project_watched() {
        let text = program(
            Path::new("/opt/nurt/nurt"),
            &["install".to_owned(), "lodash".to_owned()],
            Path::new("/home/user/app/src"),
            Path::new("/home/user/app"),
        );
        assert_eq!(
            text,
            "run [\"/opt/nurt/nurt\", \"install\", \"lodash\"] cwd: \"/home/user/app/src\" env: {\"NURT_PERSONALITY\": \"npm\", \"NURT_NPM_TRASH\": \"off\"} watch: [\"/home/user/app\"] track_changes: scan wait: forever timeout: 0s idle_timeout: 0s show: none"
        );
    }

    /// Covers the case: quotes and backslashes are escaped.
    #[test]
    fn quotes_and_backslashes_are_escaped() {
        assert_eq!(text_literal("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(path_literal(Path::new("C:\\x y")), "\"C:/x y\"");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
