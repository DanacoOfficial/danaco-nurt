// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::secret
// Responsibility:   Passwords: the check of a new password and its encoding for the attribute `unicodePwd`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Passwords: the check of a new password and its encoding for the attribute
//! `unicodePwd`.

use nurt_contracts::error::{Error, ErrorCode, Result};

/// Longest password that the commands accept, in characters (the limit of
/// Active Directory).
pub const MAX_PASSWORD_LENGTH: usize = 256;

/// Checks a new password.
///
/// The password policy of the domain (length, complexity, history) is checked
/// by the server; this check rejects only what cannot be sent at all.
///
/// # Errors
///
/// `E_INVALID_VALUE` for an empty password, one with a NUL character or one
/// longer than [`MAX_PASSWORD_LENGTH`]. The message never shows the password.
///
/// ```
/// use nurt_directory::secret::check_password;
///
/// assert!(check_password("Correct-Horse-9").is_ok());
/// assert!(check_password("").is_err());
/// assert!(check_password("a\0b").is_err());
/// ```
/// The example shows the use of `check_password`.
pub fn check_password(password: &str) -> Result<()> {
    let problem = if password.is_empty() {
        Some("the password is empty")
    } else if password.contains('\0') {
        Some("the password has a NUL character")
    } else if password.chars().count() > MAX_PASSWORD_LENGTH {
        Some("the password is too long")
    } else {
        None
    };
    match problem {
        Some(text) => Err(Error::new(ErrorCode::InvalidValue, text)),
        None => Ok(()),
    }
}

/// The value of `unicodePwd` for a password: the password in double quotes,
/// encoded as UTF-16 little endian.
///
/// ```
/// use nurt_directory::secret::unicode_pwd;
///
/// assert_eq!(unicode_pwd("a"), [0x22, 0x00, 0x61, 0x00, 0x22, 0x00]);
/// ```
/// The example shows the use of `unicode_pwd`.
#[must_use]
pub fn unicode_pwd(password: &str) -> Vec<u8> {
    format!("\"{password}\"")
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: non ascii passwords are encoded as utf16.
    #[test]
    fn non_ascii_passwords_are_encoded_as_utf16() {
        assert_eq!(unicode_pwd("\u{105}"), [0x22, 0x00, 0x05, 0x01, 0x22, 0x00]);
    }

    /// Covers the case: the message does not show the password.
    #[test]
    fn the_message_does_not_show_the_password() {
        let long = "p".repeat(MAX_PASSWORD_LENGTH + 1);
        let error = check_password(&long).unwrap_err();
        assert!(!error.to_string().contains(&long));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
