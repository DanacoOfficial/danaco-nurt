// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::signals
// Responsibility:   Names, numbers and Windows equivalents of the signals that `signal` sends.
// Dependencies:     libc, nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Names, numbers and Windows equivalents of the signals that `signal` sends.
//!
//! The table holds the signals of the system the program runs on, with the
//! numbers of that system: the numbers of Linux and macOS differ for
//! `USR1`, `USR2`, `CHLD`, `CONT`, `STOP` and others, so a number given by a
//! user is read against the table of the running system, exactly as `kill`
//! reads it. Windows has no signals; the table there holds the standard names
//! with the numbers of Linux, and [`Delivery`] states which action of the
//! system each name stands for. A name without an action fails with a message
//! that lists the names that have one.

use nurt_contracts::error::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};

/// Highest signal number accepted on Linux: the last real-time signal.
#[cfg(target_os = "linux")]
const HIGHEST_NUMBER: i32 = 64;
/// Highest signal number accepted on systems without real-time signals.
#[cfg(not(target_os = "linux"))]
const HIGHEST_NUMBER: i32 = 31;

/// Prefix of the signal names of C.
const NAME_PREFIX: &str = "SIG";

/// What a signal does to a process that neither handles nor ignores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DefaultAction {
    /// The process ends.
    Terminate,
    /// The process ends and may write a core file.
    CoreDump,
    /// The signal has no effect.
    Ignore,
    /// The process is stopped.
    Stop,
    /// A stopped process continues.
    Continue,
}

impl DefaultAction {
    /// Name of the action in the records of `signals`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Terminate => "terminate",
            Self::CoreDump => "core_dump",
            Self::Ignore => "ignore",
            Self::Stop => "stop",
            Self::Continue => "continue",
        }
    }
}

/// What a signal becomes on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// `GenerateConsoleCtrlEvent(CTRL_C_EVENT)`.
    CtrlC,
    /// `GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT)`.
    CtrlBreak,
    /// `TerminateProcess` or the end of the job object.
    Terminate,
    /// `NtSuspendProcess`: every thread of the process stops.
    Suspend,
    /// `NtResumeProcess`: every thread of the process continues.
    Resume,
}

impl Delivery {
    /// Name of the equivalent in the records of `signals`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::CtrlC => "ctrl_c_event",
            Self::CtrlBreak => "ctrl_break_event",
            Self::Terminate => "terminate_process",
            Self::Suspend => "suspend_threads",
            Self::Resume => "resume_threads",
        }
    }
}

/// One signal of the table.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    /// Name without the prefix `SIG`, upper case.
    pub(crate) name: &'static str,
    /// Number on the running system.
    pub(crate) number: i32,
    /// Default action.
    pub(crate) action: DefaultAction,
    /// One-line description.
    pub(crate) description: &'static str,
}

/// Numbers of the standard signals on the running system.
#[cfg(unix)]
mod number {
    pub(super) const HUP: i32 = libc::SIGHUP;
    pub(super) const INT: i32 = libc::SIGINT;
    pub(super) const QUIT: i32 = libc::SIGQUIT;
    pub(super) const ILL: i32 = libc::SIGILL;
    pub(super) const TRAP: i32 = libc::SIGTRAP;
    pub(super) const ABRT: i32 = libc::SIGABRT;
    pub(super) const BUS: i32 = libc::SIGBUS;
    pub(super) const FPE: i32 = libc::SIGFPE;
    pub(super) const KILL: i32 = libc::SIGKILL;
    pub(super) const USR1: i32 = libc::SIGUSR1;
    pub(super) const SEGV: i32 = libc::SIGSEGV;
    pub(super) const USR2: i32 = libc::SIGUSR2;
    pub(super) const PIPE: i32 = libc::SIGPIPE;
    pub(super) const ALRM: i32 = libc::SIGALRM;
    pub(super) const TERM: i32 = libc::SIGTERM;
    pub(super) const CHLD: i32 = libc::SIGCHLD;
    pub(super) const CONT: i32 = libc::SIGCONT;
    pub(super) const STOP: i32 = libc::SIGSTOP;
    pub(super) const TSTP: i32 = libc::SIGTSTP;
    pub(super) const TTIN: i32 = libc::SIGTTIN;
    pub(super) const TTOU: i32 = libc::SIGTTOU;
    pub(super) const URG: i32 = libc::SIGURG;
    pub(super) const XCPU: i32 = libc::SIGXCPU;
    pub(super) const XFSZ: i32 = libc::SIGXFSZ;
    pub(super) const VTALRM: i32 = libc::SIGVTALRM;
    pub(super) const PROF: i32 = libc::SIGPROF;
    pub(super) const WINCH: i32 = libc::SIGWINCH;
    pub(super) const IO: i32 = libc::SIGIO;
    pub(super) const SYS: i32 = libc::SIGSYS;
}

/// Numbers of the standard signals on Windows: those of Linux.
#[cfg(windows)]
mod number {
    pub(super) const HUP: i32 = 1;
    pub(super) const INT: i32 = 2;
    pub(super) const QUIT: i32 = 3;
    pub(super) const ILL: i32 = 4;
    pub(super) const TRAP: i32 = 5;
    pub(super) const ABRT: i32 = 6;
    pub(super) const BUS: i32 = 7;
    pub(super) const FPE: i32 = 8;
    pub(super) const KILL: i32 = 9;
    pub(super) const USR1: i32 = 10;
    pub(super) const SEGV: i32 = 11;
    pub(super) const USR2: i32 = 12;
    pub(super) const PIPE: i32 = 13;
    pub(super) const ALRM: i32 = 14;
    pub(super) const TERM: i32 = 15;
    pub(super) const CHLD: i32 = 17;
    pub(super) const CONT: i32 = 18;
    pub(super) const STOP: i32 = 19;
    pub(super) const TSTP: i32 = 20;
    pub(super) const URG: i32 = 23;
    pub(super) const XCPU: i32 = 24;
    pub(super) const XFSZ: i32 = 25;
    pub(super) const VTALRM: i32 = 26;
    pub(super) const PROF: i32 = 27;
    pub(super) const WINCH: i32 = 28;
    pub(super) const IO: i32 = 29;
    pub(super) const SYS: i32 = 31;
    pub(super) const BREAK: i32 = 21;
}

use DefaultAction::{Continue, CoreDump, Ignore, Stop, Terminate};

macro_rules! entry {
    ($name:literal, $number:expr, $action:expr, $description:literal) => {
        Entry {
            name: $name,
            number: $number,
            action: $action,
            description: $description,
        }
    };
}

/// Signals of the running system, in the order of their standard numbers.
const TABLE: &[Entry] = &[
    entry!(
        "HUP",
        number::HUP,
        Terminate,
        "Terminal closed or controlling process ended"
    ),
    entry!("INT", number::INT, Terminate, "Interrupt from the keyboard"),
    entry!("QUIT", number::QUIT, CoreDump, "Quit from the keyboard"),
    entry!("ILL", number::ILL, CoreDump, "Illegal instruction"),
    entry!("TRAP", number::TRAP, CoreDump, "Trace or breakpoint trap"),
    entry!("ABRT", number::ABRT, CoreDump, "Abort"),
    entry!("BUS", number::BUS, CoreDump, "Bus error"),
    entry!("FPE", number::FPE, CoreDump, "Arithmetic error"),
    entry!(
        "KILL",
        number::KILL,
        Terminate,
        "Forced termination that cannot be handled"
    ),
    entry!("USR1", number::USR1, Terminate, "User-defined signal 1"),
    entry!("SEGV", number::SEGV, CoreDump, "Invalid memory access"),
    entry!("USR2", number::USR2, Terminate, "User-defined signal 2"),
    entry!(
        "PIPE",
        number::PIPE,
        Terminate,
        "Write to a pipe without a reader"
    ),
    entry!("ALRM", number::ALRM, Terminate, "Timer of alarm expired"),
    entry!("TERM", number::TERM, Terminate, "Termination request"),
    #[cfg(target_os = "linux")]
    entry!(
        "STKFLT",
        libc::SIGSTKFLT,
        Terminate,
        "Stack fault of the coprocessor"
    ),
    entry!(
        "CHLD",
        number::CHLD,
        Ignore,
        "Child process ended, stopped or continued"
    ),
    entry!("CONT", number::CONT, Continue, "Continue a stopped process"),
    entry!("STOP", number::STOP, Stop, "Stop that cannot be handled"),
    entry!("TSTP", number::TSTP, Stop, "Stop from the keyboard"),
    #[cfg(unix)]
    entry!(
        "TTIN",
        number::TTIN,
        Stop,
        "Read from the terminal by a background process"
    ),
    #[cfg(unix)]
    entry!(
        "TTOU",
        number::TTOU,
        Stop,
        "Write to the terminal by a background process"
    ),
    entry!("URG", number::URG, Ignore, "Urgent data on a socket"),
    entry!(
        "XCPU",
        number::XCPU,
        CoreDump,
        "Processor time limit exceeded"
    ),
    entry!("XFSZ", number::XFSZ, CoreDump, "File size limit exceeded"),
    entry!("VTALRM", number::VTALRM, Terminate, "Virtual timer expired"),
    entry!("PROF", number::PROF, Terminate, "Profiling timer expired"),
    entry!("WINCH", number::WINCH, Ignore, "Terminal window resized"),
    entry!("IO", number::IO, Terminate, "Input or output is possible"),
    #[cfg(target_os = "linux")]
    entry!("PWR", libc::SIGPWR, Terminate, "Power failure"),
    #[cfg(target_os = "macos")]
    entry!("EMT", libc::SIGEMT, CoreDump, "Emulator trap"),
    #[cfg(target_os = "macos")]
    entry!(
        "INFO",
        libc::SIGINFO,
        Ignore,
        "Status request from the keyboard"
    ),
    entry!("SYS", number::SYS, CoreDump, "Bad system call"),
    #[cfg(windows)]
    entry!("BREAK", number::BREAK, Terminate, "Break of the console"),
];

/// Names that stand for another name.
const ALIASES: &[(&str, &str)] = &[
    ("TERMINATE", "TERM"),
    ("INTERRUPT", "INT"),
    ("HANGUP", "HUP"),
    ("CLD", "CHLD"),
    ("IOT", "ABRT"),
    ("POLL", "IO"),
];

/// Signals of the running system.
pub(crate) fn table() -> &'static [Entry] {
    TABLE
}

/// What `name` stands for on Windows; `None` for a signal Windows cannot
/// express.
pub(crate) fn delivery(name: &str) -> Option<Delivery> {
    match name {
        "INT" => Some(Delivery::CtrlC),
        "QUIT" | "BREAK" => Some(Delivery::CtrlBreak),
        "HUP" | "TERM" | "KILL" | "ABRT" => Some(Delivery::Terminate),
        "STOP" | "TSTP" => Some(Delivery::Suspend),
        "CONT" => Some(Delivery::Resume),
        _ => None,
    }
}

/// A signal chosen by a user: a number of the running system, 0 for the check
/// that a process can be signalled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SignalSpec(i32);

impl SignalSpec {
    /// The check that a process exists and may be signalled.
    #[cfg(test)]
    pub(crate) const PROBE: Self = Self(0);

    /// Reads a signal given as a name (`USR1`, `SIGUSR1`, `usr1`, `terminate`)
    /// or as a number.
    ///
    /// # Errors
    ///
    /// Fails with `E_INVALID_VALUE` for a name or a number the system does not
    /// have.
    pub(crate) fn parse(text: &str) -> Result<Self> {
        let trimmed = text.trim();
        if !trimmed.is_empty() && trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
            let number = trimmed
                .parse::<i32>()
                .ok()
                .filter(|number| (0..=HIGHEST_NUMBER).contains(number))
                .ok_or_else(|| unknown(text))?;
            return Ok(Self(number));
        }
        let upper = trimmed.to_ascii_uppercase();
        let bare = upper.strip_prefix(NAME_PREFIX).unwrap_or(&upper);
        let canonical = ALIASES
            .iter()
            .find(|(alias, _)| *alias == bare)
            .map_or(bare, |(_, name)| *name);
        TABLE
            .iter()
            .find(|entry| entry.name == canonical)
            .map(|entry| Self(entry.number))
            .ok_or_else(|| unknown(text))
    }

    /// Signal of a table entry.
    pub(crate) fn of(entry: &Entry) -> Self {
        Self(entry.number)
    }

    /// Number on the running system.
    pub(crate) fn number(self) -> i32 {
        self.0
    }

    /// Whether the signal has the name `name` in the table.
    pub(crate) fn is_named(self, name: &str) -> bool {
        self.entry().is_some_and(|entry| entry.name == name)
    }

    /// Whether this is the check that sends nothing.
    pub(crate) fn is_probe(self) -> bool {
        self.0 == 0
    }

    /// Table entry of the signal; `None` for a number without a name.
    pub(crate) fn entry(self) -> Option<&'static Entry> {
        TABLE.iter().find(|entry| entry.number == self.0)
    }

    /// Name without the prefix `SIG`; `<number>` for a number without a name.
    pub(crate) fn name(self) -> String {
        match self.entry() {
            Some(entry) => entry.name.to_owned(),
            None => self.0.to_string(),
        }
    }

    /// What the signal becomes on Windows.
    #[cfg(windows)]
    pub(crate) fn delivery(self) -> Option<Delivery> {
        self.entry().and_then(|entry| delivery(entry.name))
    }

    /// Error of a signal that Windows cannot express.
    #[cfg(any(windows, test))]
    pub(crate) fn no_equivalent(self) -> Error {
        Error::new(
            ErrorCode::OsOnly,
            format!(
                "the signal {} has no equivalent on Windows, which has no signals; use INT, QUIT, BREAK, HUP, TERM, KILL, STOP, TSTP or CONT",
                self.name()
            ),
        )
        .with_problem("no_windows_equivalent")
        .with_fix("signals")
    }
}

/// Builds the error for the unknown signal name.
fn unknown(text: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{text}` is not a signal of this system; list the signals with `signals`"),
    )
    .with_found(text)
    .with_fix("signals")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: names are read with and without the prefix and in any case.
    #[test]
    fn names_are_read_with_and_without_the_prefix_and_in_any_case() {
        let usr1 = SignalSpec::parse("USR1").unwrap();
        assert_eq!(SignalSpec::parse("SIGUSR1").unwrap(), usr1);
        assert_eq!(SignalSpec::parse("usr1").unwrap(), usr1);
        assert_eq!(SignalSpec::parse(" sigusr1 ").unwrap(), usr1);
        assert_eq!(usr1.name(), "USR1");
    }

    /// Covers the case: the names of stop are accepted as signals.
    #[test]
    fn the_names_of_stop_are_accepted_as_signals() {
        let pairs = [
            ("terminate", "TERM"),
            ("interrupt", "INT"),
            ("hangup", "HUP"),
            ("kill", "KILL"),
            ("CLD", "CHLD"),
            ("IOT", "ABRT"),
        ];
        for (given, canonical) in pairs {
            assert_eq!(
                SignalSpec::parse(given).unwrap(),
                SignalSpec::parse(canonical).unwrap(),
                "{given}"
            );
        }
    }

    /// Covers the case: numbers are read against the running system.
    #[test]
    fn numbers_are_read_against_the_running_system() {
        assert_eq!(
            SignalSpec::parse("9").unwrap(),
            SignalSpec::parse("KILL").unwrap()
        );
        assert_eq!(
            SignalSpec::parse("15").unwrap(),
            SignalSpec::parse("TERM").unwrap()
        );
        assert!(SignalSpec::parse("0").unwrap().is_probe());
        assert_eq!(SignalSpec::parse("1").unwrap().name(), "HUP");
    }

    /// Covers the case: linux numbers match the kernel and real time signals are accepted.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_numbers_match_the_kernel_and_real_time_signals_are_accepted() {
        assert_eq!(SignalSpec::parse("USR1").unwrap().number(), 10);
        assert_eq!(SignalSpec::parse("USR2").unwrap().number(), 12);
        assert_eq!(SignalSpec::parse("CHLD").unwrap().number(), 17);
        assert_eq!(SignalSpec::parse("WINCH").unwrap().number(), 28);
        let real_time = SignalSpec::parse("40").unwrap();
        assert_eq!(real_time.number(), 40);
        assert_eq!(real_time.name(), "40");
        assert!(SignalSpec::parse("65").is_err());
    }

    /// Covers the case: unknown names and numbers fail with a fix.
    #[test]
    fn unknown_names_and_numbers_fail_with_a_fix() {
        for text in ["", "NOPE", "SIG", "-9", "9999999999", "1.5"] {
            let error = SignalSpec::parse(text).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{text:?}");
            assert_eq!(error.data().fix, vec!["signals".to_owned()], "{text:?}");
        }
    }

    /// Covers the case: the table has no repeated name or number.
    #[test]
    fn the_table_has_no_repeated_name_or_number() {
        for (index, entry) in TABLE.iter().enumerate() {
            for other in &TABLE[index + 1..] {
                assert_ne!(entry.name, other.name);
                assert_ne!(
                    entry.number, other.number,
                    "{} and {}",
                    entry.name, other.name
                );
            }
        }
    }

    /// Covers the case: windows equivalents are defined for the console events and process states.
    #[test]
    fn windows_equivalents_are_defined_for_the_console_events_and_process_states() {
        assert_eq!(delivery("INT"), Some(Delivery::CtrlC));
        assert_eq!(delivery("QUIT"), Some(Delivery::CtrlBreak));
        assert_eq!(delivery("BREAK"), Some(Delivery::CtrlBreak));
        assert_eq!(delivery("TERM"), Some(Delivery::Terminate));
        assert_eq!(delivery("KILL"), Some(Delivery::Terminate));
        assert_eq!(delivery("HUP"), Some(Delivery::Terminate));
        assert_eq!(delivery("STOP"), Some(Delivery::Suspend));
        assert_eq!(delivery("TSTP"), Some(Delivery::Suspend));
        assert_eq!(delivery("CONT"), Some(Delivery::Resume));
        for name in ["USR1", "USR2", "WINCH", "ALRM", "PIPE", "CHLD"] {
            assert_eq!(delivery(name), None, "{name}");
        }
    }

    /// Covers the case: a signal without an equivalent names the signals that have one.
    #[test]
    fn a_signal_without_an_equivalent_names_the_signals_that_have_one() {
        let error = SignalSpec::parse("USR1").unwrap().no_equivalent();
        assert_eq!(error.code(), ErrorCode::OsOnly);
        assert!(error.message.contains("CONT"));
        assert_eq!(
            error.data().problem.as_deref(),
            Some("no_windows_equivalent")
        );
    }

    /// Covers the case: default actions and deliveries have stable names.
    #[test]
    fn default_actions_and_deliveries_have_stable_names() {
        assert_eq!(DefaultAction::CoreDump.as_str(), "core_dump");
        assert_eq!(Delivery::CtrlBreak.as_str(), "ctrl_break_event");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
