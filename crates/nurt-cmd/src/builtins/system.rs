// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::system
// Responsibility:   The commands ver, vol, chcp, verify and break and the state they share.
// Dependencies:     interp, os, encoding
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `ver`, `vol`, `chcp`, `verify` and `break`.
//!
//! | Command | Effect |
//! |---|---|
//! | `ver` | writes an empty line and `Microsoft Windows [Version 10.0.<build>.<revision>]` |
//! | `vol [drive:]` | writes the label and the serial number of a volume |
//! | `chcp [page]` | shows or sets the code page of the console and of the interpreter |
//! | `verify [on\|off]` | shows or sets the verify flag, which has no effect on writes |
//! | `break [on\|off]` | accepted and ignored, as in current versions of Windows |

use crate::builtins::Invocation;
use crate::builtins::core::trim_blanks;
use crate::interp::{Flow, Interpreter, LEVEL_FAILURE};
use crate::os::{self, VolumeInfo};

/// State of the system commands that the interpreter keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SystemState {
    /// The code page that the interpreter reports and uses for text it
    /// decodes and encodes; the value of `chcp`.
    pub(crate) code_page: u16,
    /// The flag of `verify`.
    pub(crate) verify: bool,
}

impl SystemState {
    /// The state at the start of the interpreter: the code page of the
    /// console and `verify` off.
    pub(crate) fn new() -> Self {
        Self {
            code_page: os::console_code_page(),
            verify: false,
        }
    }
}

/// The text of `ver` without the line break: the name and the version of the
/// system.
pub(crate) fn version_banner() -> String {
    let (major, minor, build) = os::windows_version();
    format!("Microsoft Windows [Version {major}.{minor}.{build}.0]")
}

/// The message of a volume that does not exist.
const NO_SUCH_VOLUME: &str = "The system cannot find the path specified.";

/// The message of a malformed volume specification.
const BAD_VOLUME_SYNTAX: &str =
    "The filename, directory name, or volume label syntax is incorrect.";

/// The message of a code page that the system does not accept.
const INVALID_CODE_PAGE: &str = "Invalid code page";

/// The message of a `verify` argument that is neither `on` nor `off`.
const VERIFY_USAGE: &str = "Must specify ON or OFF.";

/// The `ver` command.
pub(crate) fn ver(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    if !trim_blanks(invocation.arguments).is_empty() {
        return interpreter.syntax_error();
    }
    invocation.io.write_line(1, "").ok();
    invocation.io.write_line(1, &version_banner()).ok();
    interpreter.finish_keep()
}

/// The drive letter that `vol` reports on: the one named by `operand`
/// (`C:`), or the one of `directory` when `operand` is empty. `Err` for an
/// operand that is not a drive, `Ok(None)` when no drive can be found.
fn volume_drive(operand: &str, directory: &str) -> Result<Option<char>, ()> {
    let source = if operand.is_empty() {
        directory
    } else {
        operand
    };
    let mut chars = source.chars();
    let letter = chars.next();
    let colon = chars.next();
    match (letter, colon) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
            if operand.is_empty() || chars.next().is_none() {
                Ok(Some(letter.to_ascii_uppercase()))
            } else {
                Err(())
            }
        }
        _ if operand.is_empty() => Ok(None),
        _ => Err(()),
    }
}

/// The lines of `vol` for `drive` with the answer `info` of the system.
fn volume_lines(drive: char, info: &VolumeInfo) -> [String; 2] {
    let first = if info.label.is_empty() {
        format!(" Volume in drive {drive} has no label.")
    } else {
        format!(" Volume in drive {drive} is {}", info.label)
    };
    let second = format!(
        " Volume Serial Number is {:04X}-{:04X}",
        info.serial >> 16,
        info.serial & 0xFFFF
    );
    [first, second]
}

/// The `vol` command.
pub(crate) fn vol(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    let directory = std::env::current_dir()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    let drive = match volume_drive(operand, &directory) {
        Ok(Some(drive)) => drive,
        Ok(None) => {
            interpreter.write_error(NO_SUCH_VOLUME);
            return interpreter.finish(LEVEL_FAILURE);
        }
        Err(()) => {
            interpreter.write_error(BAD_VOLUME_SYNTAX);
            return interpreter.finish(LEVEL_FAILURE);
        }
    };
    let Some(info) = os::volume_info(&format!("{drive}:\\")) else {
        interpreter.write_error(NO_SUCH_VOLUME);
        return interpreter.finish(LEVEL_FAILURE);
    };
    for line in volume_lines(drive, &info) {
        invocation.io.write_line(1, &line).ok();
    }
    interpreter.finish(0)
}

/// The `chcp` command.
pub(crate) fn chcp(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    if operand.is_empty() {
        let page = interpreter.system.code_page;
        invocation
            .io
            .write_line(1, &format!("Active code page: {page}"))
            .ok();
        return interpreter.finish(0);
    }
    let Ok(page) = operand.parse::<u16>() else {
        interpreter.write_error(&format!("Parameter format not correct - {operand}."));
        return interpreter.finish(LEVEL_FAILURE);
    };
    if !crate::encoding::is_supported(page) || !os::set_console_code_page(page) {
        interpreter.write_error(INVALID_CODE_PAGE);
        return interpreter.finish(LEVEL_FAILURE);
    }
    interpreter.system.code_page = page;
    invocation
        .io
        .write_line(1, &format!("Active code page: {page}"))
        .ok();
    interpreter.finish(0)
}

/// The `verify` command.
pub(crate) fn verify(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    if operand.is_empty() {
        let state = if interpreter.system.verify {
            "on"
        } else {
            "off"
        };
        invocation
            .io
            .write_line(1, &format!("VERIFY is {state}."))
            .ok();
        return interpreter.finish_keep();
    }
    if operand.eq_ignore_ascii_case("on") {
        interpreter.system.verify = true;
    } else if operand.eq_ignore_ascii_case("off") {
        interpreter.system.verify = false;
    } else {
        interpreter.write_error(VERIFY_USAGE);
        return interpreter.finish(LEVEL_FAILURE);
    }
    interpreter.finish_keep()
}

/// The `break` command.
pub(crate) fn break_command(interpreter: &mut Interpreter, _invocation: &Invocation<'_>) -> Flow {
    interpreter.finish_keep()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
    use super::*;

    /// Creates the volume information for the tests.
    fn info(label: &str, serial: u32) -> VolumeInfo {
        VolumeInfo {
            label: label.to_owned(),
            serial,
        }
    }

    /// Covers the case: banner names the system and a four part version.
    #[test]
    fn banner_names_the_system_and_a_four_part_version() {
        let banner = version_banner();
        assert!(banner.starts_with("Microsoft Windows [Version 10.0."));
        assert!(banner.ends_with(".0]"));
    }

    /// Covers the case: drive comes from the operand.
    #[test]
    fn drive_comes_from_the_operand() {
        assert_eq!(volume_drive("d:", "C:\\work"), Ok(Some('D')));
    }

    /// Covers the case: drive comes from the directory without an operand.
    #[test]
    fn drive_comes_from_the_directory_without_an_operand() {
        assert_eq!(volume_drive("", "c:\\work"), Ok(Some('C')));
    }

    /// Covers the case: no drive in a directory without one.
    #[test]
    fn no_drive_in_a_directory_without_one() {
        assert_eq!(volume_drive("", "/home/user"), Ok(None));
    }

    /// Covers the case: operand that is not a drive is an error.
    #[test]
    fn operand_that_is_not_a_drive_is_an_error() {
        assert_eq!(volume_drive("abc", "C:\\"), Err(()));
        assert_eq!(volume_drive("C:\\dir", "C:\\"), Err(()));
    }

    /// Covers the case: labelled volume is named.
    #[test]
    fn labelled_volume_is_named() {
        let lines = volume_lines('C', &info("System", 0x1234_ABCD));
        assert_eq!(lines[0], " Volume in drive C is System");
        assert_eq!(lines[1], " Volume Serial Number is 1234-ABCD");
    }

    /// Covers the case: volume without label has no label.
    #[test]
    fn volume_without_label_has_no_label() {
        let lines = volume_lines('E', &info("", 0x0000_00AB));
        assert_eq!(lines[0], " Volume in drive E has no label.");
        assert_eq!(lines[1], " Volume Serial Number is 0000-00AB");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
