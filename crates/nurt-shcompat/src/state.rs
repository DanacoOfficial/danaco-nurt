// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::state
// Responsibility:   State of a shell: variables, options, parameters and special variables.
// Dependencies:     dialect, vars
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! State of a shell: variables, options, parameters and special variables.

use std::collections::BTreeSet;
use std::io::Write;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::dialect::Dialect;
use crate::vars::{Value, Variable, Variables};

/// Default value of `IFS`.
pub(crate) const DEFAULT_IFS: &str = " \t\n";

/// Value of `PATH` when the environment has none.
const DEFAULT_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// Version of bash that the interpreter reports in `BASH_VERSION`.
const BASH_VERSION: &str = "5.3.9(1)-release";

/// The default of `BASH_LOADABLES_PATH` in bash 5.3.
const BASH_LOADABLES_PATH: &str =
    "/usr/local/lib/bash:/usr/lib/bash:/opt/local/lib/bash:/usr/pkg/lib/bash:/opt/pkg/lib/bash:.";

/// Returns the login shell of the user with the number `uid`, as the password
/// file names it; `/bin/sh` when it has none.
fn login_shell(uid: u32) -> String {
    std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let fields: Vec<&str> = line.split(':').collect();
                (fields.get(2).and_then(|field| field.parse::<u32>().ok()) == Some(uid))
                    .then(|| fields.get(6).map(|shell| (*shell).to_owned()))
                    .flatten()
            })
        })
        .filter(|shell| !shell.is_empty())
        .unwrap_or_else(|| "/bin/sh".to_owned())
}

/// The `BASH_VERSINFO` fields that do not depend on the machine.
const BASH_VERSINFO: [&str; 5] = ["5", "3", "9", "1", "release"];

/// The largest value of `RANDOM`.
const RANDOM_LIMIT: u64 = 32768;

/// Options of `set -o` and the letters of `$-`, and the options of `shopt`.
#[derive(Debug, Clone)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each field is one independent option of the shell"
)]
pub(crate) struct Options {
    pub(crate) errexit: bool,
    pub(crate) nounset: bool,
    pub(crate) xtrace: bool,
    pub(crate) noglob: bool,
    pub(crate) noclobber: bool,
    pub(crate) noexec: bool,
    pub(crate) verbose: bool,
    pub(crate) allexport: bool,
    pub(crate) pipefail: bool,
    pub(crate) posix: bool,
    pub(crate) monitor: bool,
    pub(crate) interactive: bool,
    pub(crate) login: bool,
    pub(crate) hashall: bool,
    pub(crate) braceexpand: bool,
    pub(crate) errtrace: bool,
    pub(crate) functrace: bool,
    pub(crate) physical: bool,
    pub(crate) keyword: bool,
    pub(crate) onecmd: bool,
    pub(crate) privileged: bool,
    pub(crate) ignoreeof: bool,
    pub(crate) command_string: bool,
    /// The commands come from the standard input (`-s`, or no script and no `-c`).
    pub(crate) stdin_commands: bool,
    /// The shell is restricted (`-r`, `--restricted`, the name `rbash`).
    pub(crate) restricted: bool,
    shopts: BTreeSet<String>,
}

impl Options {
    /// Creates the options of a non-interactive shell of `dialect`.
    pub(crate) fn new(dialect: Dialect) -> Self {
        let bash = dialect == Dialect::Bash;
        let mut shopts = BTreeSet::new();
        if bash {
            for name in [
                "checkwinsize",
                "cmdhist",
                "complete_fullquote",
                "extquote",
                "force_fignore",
                "globasciiranges",
                "globskipdots",
                "hostcomplete",
                "interactive_comments",
                "set:interactive-comments",
                "patsub_replacement",
                "progcomp",
                "promptvars",
                "sourcepath",
            ] {
                shopts.insert(name.to_owned());
            }
        }
        Self {
            errexit: false,
            nounset: false,
            xtrace: false,
            noglob: false,
            noclobber: false,
            noexec: false,
            verbose: false,
            allexport: false,
            pipefail: false,
            posix: !bash,
            monitor: false,
            interactive: false,
            login: false,
            hashall: true,
            braceexpand: bash,
            errtrace: false,
            functrace: false,
            physical: false,
            keyword: false,
            onecmd: false,
            privileged: false,
            ignoreeof: false,
            command_string: false,
            stdin_commands: false,
            restricted: false,
            shopts,
        }
    }

    /// Returns whether the `shopt` option `name` is on.
    pub(crate) fn shopt(&self, name: &str) -> bool {
        self.shopts.contains(name)
    }

    /// Sets or clears the `shopt` option `name`.
    pub(crate) fn set_shopt(&mut self, name: &str, on: bool) {
        // A restricted shell cannot turn its restriction off.
        if self.restricted && name == "restricted_shell" {
            return;
        }
        if on {
            self.shopts.insert(name.to_owned());
        } else {
            self.shopts.remove(name);
        }
    }

    /// Returns the names of the `shopt` options that are on.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Returns the names of the enabled shell options.
    pub(crate) fn enabled_shopts(&self) -> Vec<String> {
        self.shopts.iter().cloned().collect()
    }

    /// Returns the value of `$-`.
    pub(crate) fn flags(&self, dialect: Dialect) -> String {
        if dialect == Dialect::Sh {
            // Dash lists only its own options, in its own order.
            let table = [
                ('e', self.errexit),
                ('f', self.noglob),
                ('i', self.interactive),
                ('n', self.noexec),
                ('s', self.stdin_commands),
                ('x', self.xtrace),
                ('v', self.verbose),
                ('C', self.noclobber),
                ('a', self.allexport),
                ('u', self.nounset),
            ];
            return table
                .iter()
                .filter(|(_, on)| *on)
                .map(|(letter, _)| *letter)
                .collect();
        }
        let table = [
            ('a', self.allexport),
            ('b', self.shopt("set:notify")),
            ('e', self.errexit),
            ('f', self.noglob),
            ('h', self.hashall),
            ('i', self.interactive),
            ('k', self.keyword),
            ('m', self.monitor),
            ('n', self.noexec),
            ('p', self.privileged),
            ('r', self.restricted),
            ('t', self.onecmd),
            ('u', self.nounset),
            ('v', self.verbose),
            ('x', self.xtrace),
            ('B', self.braceexpand),
            ('C', self.noclobber),
            ('E', self.errtrace),
            ('H', self.shopt("set:histexpand")),
            ('P', self.physical),
            ('T', self.functrace),
            ('c', self.command_string),
            ('s', self.stdin_commands),
        ];
        table
            .iter()
            .filter(|(_, on)| *on)
            .map(|(letter, _)| *letter)
            .collect()
    }
}

/// The state of one shell process.
#[derive(Debug)]
pub(crate) struct State {
    pub(crate) dialect: Dialect,
    pub(crate) vars: Variables,
    pub(crate) positional: Vec<String>,
    pub(crate) arg0: String,
    pub(crate) options: Options,
    /// `$?`
    pub(crate) status: i32,
    /// `$!`
    pub(crate) background_pid: Option<u32>,
    /// `$$`: the process of the top-level shell, also inside subshells.
    pub(crate) shell_pid: u32,
    /// `$_`
    pub(crate) last_argument: String,
    /// `LINENO`
    pub(crate) line: u32,
    /// Position inside the current argument for `getopts`; assigning `OPTIND`
    /// resets it.
    pub(crate) getopts_position: usize,
    /// The name of the sourced file that runs, which replaces `arg0` in the
    /// error messages; `None` outside `source`.
    pub(crate) source_name: Option<String>,
    /// The word that follows the name in a syntax error: `-c` for a command
    /// string, `eval` for the text of `eval`, empty otherwise.
    pub(crate) syntax_label: String,
    /// Set when a fatal expansion error, such as an unbound variable, ended the
    /// shell; a command string then ends with status 127.
    pub(crate) fatal_expansion: bool,
    /// The line of the command that a running trap interrupted; `LINENO`
    /// keeps this value while the trap runs.
    pub(crate) trap_line: Option<u32>,
    /// Set by an error that ends the abandoned command and also ends the shell
    /// under `set -e`, for example a bad substitution or a failed assignment.
    pub(crate) abort_under_errexit: bool,
    /// The line of the first command of the text that runs next: the line of
    /// the `eval` that runs it, otherwise 1.
    pub(crate) next_text_line: u32,
    /// `BASH_COMMAND`: the text of the command that runs.
    pub(crate) bash_command: String,
    /// `BASH_SUBSHELL`: how many subshells deep the shell is.
    pub(crate) bash_subshell: u32,
    /// Number of jobs for the prompt escape `\j`.
    pub(crate) job_count: usize,
    /// Number of the next history entry for the prompt escape `\!`.
    pub(crate) history_number: usize,
    /// Number of the next command for the prompt escape `\#`.
    pub(crate) command_number: usize,
    started: Instant,
    seconds_offset: i64,
    random: u64,
}

impl State {
    /// Creates the state of a shell with the environment of the process.
    pub(crate) fn new(dialect: Dialect, arg0: &str) -> Self {
        let environment = std::env::vars_os()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect();
        Self::with_environment(dialect, arg0, environment)
    }

    /// Creates the state of a shell with the given environment.
    pub(crate) fn with_environment(
        dialect: Dialect,
        arg0: &str,
        environment: Vec<(String, String)>,
    ) -> Self {
        let mut vars = Variables::new();
        vars.import_environment(environment);
        let pid = std::process::id();
        let mut state = Self {
            dialect,
            vars,
            positional: Vec::new(),
            arg0: arg0.to_owned(),
            options: Options::new(dialect),
            status: 0,
            background_pid: None,
            shell_pid: pid,
            last_argument: String::new(),
            line: 0,
            getopts_position: 0,
            source_name: None,
            syntax_label: String::new(),
            fatal_expansion: false,
            trap_line: None,
            abort_under_errexit: false,
            next_text_line: 1,
            bash_command: String::new(),
            bash_subshell: 0,
            job_count: 0,
            history_number: 1,
            command_number: 1,
            started: Instant::now(),
            seconds_offset: 0,
            random: (u64::from(pid) ^ now_nanos()) | 1,
        };
        state.initialize_variables();
        state
    }

    /// Sets the plain variable without any attribute.
    fn set_plain(&mut self, name: &str, value: &str) {
        self.vars.insert_raw(name, Variable::scalar(value, false));
    }

    /// Initializes the variables of the shell.
    fn initialize_variables(&mut self) {
        let bash = self.dialect == Dialect::Bash;
        self.set_plain("IFS", DEFAULT_IFS);
        if !self.vars.is_set("PATH") {
            self.set_plain("PATH", DEFAULT_PATH);
        }
        if !self.vars.is_set("PS4") {
            self.set_plain("PS4", "+ ");
        }
        self.set_plain("OPTIND", "1");
        let cwd = std::env::current_dir()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let inherited = self.vars.get_scalar("PWD");
        let pwd = match inherited {
            Some(candidate) if same_directory(&candidate, &cwd) => candidate,
            _ => cwd,
        };
        self.vars.insert_raw("PWD", Variable::scalar(pwd, true));
        let level = self
            .vars
            .get_scalar("SHLVL")
            .and_then(|text| text.trim().parse::<i64>().ok())
            .unwrap_or(0);
        self.vars.insert_raw(
            "SHLVL",
            Variable::scalar((level + 1).max(1).to_string(), true),
        );
        self.set_plain("PPID", &parent_pid().to_string());
        self.vars.attributes_mut("PPID").readonly = true;
        self.set_plain("UID", &user_id(false).to_string());
        self.vars.attributes_mut("UID").readonly = true;
        self.set_plain("EUID", &user_id(true).to_string());
        self.vars.attributes_mut("EUID").readonly = true;
        if !self.vars.is_set("HOSTNAME") {
            self.set_plain("HOSTNAME", &host_name());
        }
        if bash {
            self.set_plain("BASH_VERSION", BASH_VERSION);
            let mut info: std::collections::BTreeMap<i64, String> = BASH_VERSINFO
                .iter()
                .enumerate()
                .map(|(index, text)| (i64::try_from(index).unwrap_or(0), (*text).to_owned()))
                .collect();
            info.insert(5, machine_type());
            self.vars.insert_raw(
                "BASH_VERSINFO",
                Variable {
                    value: Some(Value::Indexed(info)),
                    readonly: true,
                    ..Variable::default()
                },
            );
            self.set_plain("HOSTTYPE", std::env::consts::ARCH);
            self.set_plain("OSTYPE", os_type());
            self.set_plain("MACHTYPE", &machine_type());
            // Variables that bash sets when it starts and the environment lacks.
            if !self.vars.is_set("SHELL") {
                self.set_plain("SHELL", &login_shell(user_id(false)));
            }
            if !self.vars.is_set("TERM") {
                self.set_plain("TERM", "dumb");
            }
            self.set_plain("OPTERR", "1");
            for name in ["OPTIND", "PPID", "UID", "EUID"] {
                self.vars.attributes_mut(name).integer = true;
            }
            if self.vars.get("OLDPWD").is_none() {
                // Bash exports `OLDPWD` before it has a value.
                self.vars.insert_raw(
                    "OLDPWD",
                    Variable {
                        exported: true,
                        ..Variable::default()
                    },
                );
            }
            let groups = supplementary_groups();
            if !groups.is_empty() {
                self.vars.insert_raw(
                    "GROUPS",
                    Variable {
                        value: Some(Value::Indexed(groups)),
                        ..Variable::default()
                    },
                );
            }
            self.set_plain("COMP_WORDBREAKS", " \t\n\"'@><=;|&(:");
            self.set_plain("BASH_LOADABLES_PATH", BASH_LOADABLES_PATH);
            self.set_plain(
                "BASH",
                &std::env::current_exe()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| "/bin/bash".to_owned()),
            );
        }
    }

    /// Returns whether the locale of the shell encodes characters in UTF-8,
    /// which decides whether `${#x}` counts characters or bytes.
    pub(crate) fn locale_is_utf8(&self) -> bool {
        self.vars.utf8_locale()
    }

    /// Returns the value of `IFS`, or the default when it is unset.
    pub(crate) fn ifs(&self) -> String {
        self.vars
            .get_scalar("IFS")
            .unwrap_or_else(|| DEFAULT_IFS.to_owned())
    }

    /// Returns the first character of `IFS` that joins the words of `$*`.
    pub(crate) fn ifs_joiner(&self) -> String {
        match self.vars.get_scalar("IFS") {
            None => " ".to_owned(),
            Some(ifs) => ifs.chars().next().map(String::from).unwrap_or_default(),
        }
    }

    /// Formats an error message as the shell prints it, with the name and the line.
    pub(crate) fn format_error(&self, message: &str) -> String {
        let name = self.source_name.as_deref().unwrap_or(&self.arg0);
        if self.options.interactive {
            format!("{name}: {message}\n")
        } else {
            format!("{name}: line {}: {message}\n", self.line)
        }
    }

    /// Formats a syntax error: every line of `message` gets the prefix, the
    /// label (`-c` or `eval`) and the line, and the input line follows in quotes.
    pub(crate) fn format_syntax_error(
        &self,
        line: u32,
        message: &str,
        context: Option<&str>,
    ) -> String {
        let name = self.source_name.as_deref().unwrap_or(&self.arg0);
        let label = if self.syntax_label.is_empty() {
            String::new()
        } else {
            format!("{}: ", self.syntax_label)
        };
        let mut text = String::new();
        for part in message.split('\n') {
            // A part may carry its own line number: `\u{1}N\u{1}message`.
            let (shown, part) = match part
                .strip_prefix('\u{1}')
                .and_then(|rest| rest.split_once('\u{1}'))
            {
                Some((number, rest)) => (number.parse().unwrap_or(line), rest),
                None => (line, part),
            };
            text.push_str(&format!("{name}: {label}line {shown}: {part}\n"));
        }
        if let Some(context) = context {
            text.push_str(&format!("{name}: {label}line {line}: `{context}'\n"));
        }
        text
    }

    /// Writes an error message to standard error.
    pub(crate) fn report(&self, message: &str) {
        let text = self.format_error(message);
        std::io::stderr().write_all(text.as_bytes()).ok();
    }

    /// Returns the value of a variable that the shell computes, or `None` when
    /// `name` is not one of them.
    pub(crate) fn dynamic_variable(&mut self, name: &str) -> Option<String> {
        match name {
            "RANDOM" if self.dialect == Dialect::Bash => Some(self.next_random().to_string()),
            "SRANDOM" if self.dialect == Dialect::Bash => Some(self.next_random_wide().to_string()),
            "SECONDS" if self.dialect == Dialect::Bash => {
                let elapsed = i64::try_from(self.started.elapsed().as_secs()).unwrap_or(i64::MAX);
                Some(elapsed.saturating_add(self.seconds_offset).to_string())
            }
            "LINENO" => Some(self.trap_line.unwrap_or(self.line).to_string()),
            "EPOCHSECONDS" => Some(epoch().as_secs().to_string()),
            "EPOCHREALTIME" => {
                let now = epoch();
                Some(format!("{}.{:06}", now.as_secs(), now.subsec_micros()))
            }
            "BASHPID" => Some(std::process::id().to_string()),
            "SHELLOPTS" if self.dialect == Dialect::Bash => {
                Some(crate::runtime::builtins::shellopts_text(&self.options))
            }
            "BASHOPTS" if self.dialect == Dialect::Bash => {
                Some(crate::runtime::builtins::bashopts_text(&self.options))
            }
            "HISTCMD" if self.dialect == Dialect::Bash => Some(
                if self.options.interactive {
                    self.history_number
                } else {
                    0
                }
                .to_string(),
            ),
            "_" if self.dialect == Dialect::Bash => Some(self.last_argument.clone()),
            "BASH_ARGV0" if self.dialect == Dialect::Bash => Some(self.arg0.clone()),
            "BASH_SUBSHELL" if self.dialect == Dialect::Bash => {
                Some(self.bash_subshell.to_string())
            }
            "BASH_COMMAND" if self.dialect == Dialect::Bash && !self.bash_command.is_empty() => {
                Some(self.bash_command.clone())
            }
            _ => None,
        }
    }

    /// Returns the value of `$name`, including the variables that are computed.
    pub(crate) fn get_var(&mut self, name: &str) -> Option<String> {
        if let Some(value) = self.dynamic_variable(name) {
            return Some(value);
        }
        self.vars.get_scalar(name)
    }

    /// Sets `SECONDS` so that it reads `value` now.
    pub(crate) fn set_seconds(&mut self, value: i64) {
        let elapsed = i64::try_from(self.started.elapsed().as_secs()).unwrap_or(i64::MAX);
        self.seconds_offset = value.saturating_sub(elapsed);
    }

    /// Reseeds `RANDOM`.
    pub(crate) fn seed_random(&mut self, seed: u64) {
        self.random = seed | 1;
    }

    /// Returns the next 64-bit pseudo-random number.
    fn next_random_wide(&mut self) -> u64 {
        let mut x = self.random;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.random = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32
    }

    /// Returns the next value of the RANDOM variable.
    fn next_random(&mut self) -> u64 {
        self.next_random_wide() % RANDOM_LIMIT
    }
}

/// Returns the time since the epoch.
fn epoch() -> std::time::Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// Returns the nanoseconds of the current second.
fn now_nanos() -> u64 {
    u64::from(epoch().subsec_nanos())
}

/// Returns whether the two paths denote the same directory.
fn same_directory(candidate: &str, actual: &str) -> bool {
    if candidate.is_empty() || !candidate.starts_with('/') {
        return false;
    }
    match (
        std::fs::canonicalize(candidate),
        std::fs::canonicalize(actual),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Returns the groups of the process as the elements of `GROUPS`, in the order
/// that the system gives them; `getgroups` answers on every Unix system, where
/// `/proc` exists on Linux only.
#[cfg(unix)]
fn supplementary_groups() -> std::collections::BTreeMap<i64, String> {
    // SAFETY: a size of 0 asks for the number of the groups and writes nothing.
    #[allow(unsafe_code, reason = "getgroups has no safe wrapper on every Unix system")]
    let count = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
    let Ok(size) = usize::try_from(count) else {
        return std::collections::BTreeMap::new();
    };
    let mut groups: Vec<libc::gid_t> = vec![0; size];
    // SAFETY: `groups` has room for `count` entries.
    #[allow(unsafe_code, reason = "getgroups has no safe wrapper on every Unix system")]
    let filled = unsafe { libc::getgroups(count, groups.as_mut_ptr()) };
    let Ok(filled) = usize::try_from(filled) else {
        return std::collections::BTreeMap::new();
    };
    groups.truncate(filled);
    (0..).zip(groups.iter().map(ToString::to_string)).collect()
}

/// A system without Unix groups gives `GROUPS` no elements.
#[cfg(not(unix))]
fn supplementary_groups() -> std::collections::BTreeMap<i64, String> {
    std::collections::BTreeMap::new()
}

/// Returns the type of the operating system.
fn os_type() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin23",
        "windows" => "msys",
        "linux" => "linux-gnu",
        other => other,
    }
}

/// Returns the type of the machine, as `MACHTYPE` and the version text name it.
pub(crate) fn machine_type() -> String {
    let arch = std::env::consts::ARCH;
    match std::env::consts::OS {
        "macos" => format!("{arch}-apple-darwin23"),
        "windows" => format!("{arch}-pc-msys"),
        _ => format!("{arch}-pc-linux-gnu"),
    }
}

/// Returns the name of the host.
fn host_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|text| text.trim().to_owned())
        .ok()
        .filter(|name| !name.is_empty())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "localhost".to_owned())
}

/// Returns the identifier of the parent process.
#[cfg(unix)]
fn parent_pid() -> u32 {
    u32::try_from(nix::unistd::getppid().as_raw()).unwrap_or(0)
}

/// Returns zero as the identifier of the parent process on this platform.
#[cfg(not(unix))]
fn parent_pid() -> u32 {
    0
}

/// Returns the effective user number of the process; 0 where there is none.
pub(crate) fn effective_uid() -> u32 {
    user_id(true)
}

/// Returns the real or the effective identifier of the user.
#[cfg(unix)]
fn user_id(effective: bool) -> u32 {
    if effective {
        nix::unistd::geteuid().as_raw()
    } else {
        nix::unistd::getuid().as_raw()
    }
}

/// Returns zero as the identifier of the user on this platform.
#[cfg(not(unix))]
fn user_id(_effective: bool) -> u32 {
    0
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_IFS, Options, State};
    use crate::dialect::Dialect;

    /// Covers the case: creates bash variables only for bash.
    #[test]
    fn creates_bash_variables_only_for_bash() {
        let bash = State::new(Dialect::Bash, "bash");
        assert!(bash.vars.is_set("BASH_VERSION"));
        assert!(bash.vars.is_set("BASH_VERSINFO"));
        let sh = State::new(Dialect::Sh, "sh");
        assert!(!sh.vars.is_set("BASH_VERSION"));
        assert!(sh.options.posix);
    }

    /// Covers the case: defines the standard variables.
    #[test]
    fn defines_the_standard_variables() {
        let state = State::new(Dialect::Sh, "sh");
        assert_eq!(state.ifs(), DEFAULT_IFS);
        assert_eq!(state.vars.get_scalar("OPTIND").as_deref(), Some("1"));
        assert!(state.vars.is_set("PWD"));
        assert!(state.vars.is_set("PATH"));
        assert!(
            state
                .vars
                .get("PPID")
                .is_some_and(|variable| variable.readonly)
        );
    }

    /// Covers the case: computes dynamic variables.
    #[test]
    fn computes_dynamic_variables() {
        let mut state = State::new(Dialect::Bash, "bash");
        state.line = 7;
        assert_eq!(state.get_var("LINENO").as_deref(), Some("7"));
        let random: u64 = state.get_var("RANDOM").unwrap().parse().unwrap();
        assert!(random < 32768);
        state.set_seconds(100);
        let seconds: i64 = state.get_var("SECONDS").unwrap().parse().unwrap();
        assert!((100..103).contains(&seconds));
    }

    /// Covers the case: formats option flags.
    #[test]
    fn formats_option_flags() {
        let mut options = Options::new(Dialect::Bash);
        assert_eq!(options.flags(Dialect::Bash), "hB");
        options.errexit = true;
        options.nounset = true;
        assert_eq!(options.flags(Dialect::Bash), "ehuB");
        assert_eq!(Options::new(Dialect::Sh).flags(Dialect::Sh), "");
    }

    /// Covers the case: formats errors with the script name and line.
    #[test]
    fn formats_errors_with_the_script_name_and_line() {
        let mut state = State::new(Dialect::Bash, "./run.sh");
        state.line = 12;
        assert_eq!(
            state.format_error("x: unbound variable"),
            "./run.sh: line 12: x: unbound variable\n"
        );
        state.options.interactive = true;
        assert_eq!(state.format_error("oops"), "./run.sh: oops\n");
    }

    /// Covers the case: joins star parameters with the first character of ifs.
    #[test]
    fn joins_star_parameters_with_the_first_character_of_ifs() {
        let mut state = State::new(Dialect::Sh, "sh");
        assert_eq!(state.ifs_joiner(), " ");
        state.vars.set_scalar("IFS", ":;".to_owned()).unwrap();
        assert_eq!(state.ifs_joiner(), ":");
        state.vars.set_scalar("IFS", String::new()).unwrap();
        assert_eq!(state.ifs_joiner(), "");
        state.vars.unset("IFS").unwrap();
        assert_eq!(state.ifs_joiner(), " ");
        assert_eq!(state.ifs(), DEFAULT_IFS);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
