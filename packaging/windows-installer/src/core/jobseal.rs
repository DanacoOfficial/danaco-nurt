// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/jobseal.rs
// Responsibility:   Integrity seal of the job file that the wizard hands to the elevated worker.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Integrity seal of the job file.
//!
//! The wizard writes the job of an installation for all users to a file in a directory below
//! the temporary directory of the user, and starts the elevated worker with the path of the
//! file. Every process of the same user can write to that directory, so the worker must not
//! act on the content before it has proved that the content is the one the wizard wrote.
//!
//! The wizard computes the SHA-256 sum of the bytes of the file and passes it on the command
//! line of the worker (`--job-sha256 <hex>`). The worker reads the file once into memory,
//! compares the sum of those bytes with the sum from the command line and parses the very
//! same bytes. The file is not read a second time, so it cannot change between the check and
//! the use.

use sha2::{Digest, Sha256};

/// Length of a SHA-256 sum written as hexadecimal digits.
const HEX_LENGTH: usize = 64;

/// Why a job file was not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SealError {
    /// The command line carries no sum.
    Missing,
    /// The sum on the command line is not 64 hexadecimal digits.
    Malformed,
    /// The sum of the bytes differs from the sum on the command line.
    Mismatch,
}

impl SealError {
    /// Short description for the log file.
    pub(crate) fn detail(self) -> &'static str {
        match self {
            Self::Missing => "the job file has no SHA-256 sum on the command line",
            Self::Malformed => "the SHA-256 sum of the job file is not 64 hexadecimal digits",
            Self::Mismatch => "the job file does not match its SHA-256 sum",
        }
    }
}

/// SHA-256 sum of `bytes` as 64 lowercase hexadecimal digits.
pub(crate) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Checks that the sum of `bytes` equals `expected`; the comparison ignores the case of the digits.
pub(crate) fn verify(bytes: &[u8], expected: Option<&str>) -> Result<(), SealError> {
    let Some(expected) = expected else {
        return Err(SealError::Missing);
    };
    if expected.len() != HEX_LENGTH || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(SealError::Malformed);
    }
    let actual = digest(bytes);
    let difference = actual
        .bytes()
        .zip(expected.to_ascii_lowercase().bytes())
        .fold(0u8, |sum, (left, right)| sum | (left ^ right));
    if difference == 0 {
        Ok(())
    } else {
        Err(SealError::Mismatch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOB: &[u8] = br#"{"kind":"install","root":"C:/Program Files/Danaco Nurt"}"#;

    /// The digest is the SHA-256 sum in lowercase hexadecimal digits.
    #[test]
    fn digest_is_lowercase_hex_of_sha256() {
        assert_eq!(
            digest(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    /// A job with its own sum is accepted.
    #[test]
    fn untouched_job_is_accepted() {
        assert_eq!(verify(JOB, Some(&digest(JOB))), Ok(()));
    }

    /// The sum is compared without regard to the case of its digits.
    #[test]
    fn upper_case_sum_is_accepted() {
        assert_eq!(verify(JOB, Some(&digest(JOB).to_uppercase())), Ok(()));
    }

    /// A job changed after the sum was taken is refused.
    #[test]
    fn changed_job_is_refused() {
        let sum = digest(JOB);
        let changed = br#"{"kind":"install","root":"C:/Windows/System32"}"#;
        assert_eq!(verify(changed, Some(&sum)), Err(SealError::Mismatch));
    }

    /// One byte appended to the job is enough to refuse it.
    #[test]
    fn one_byte_more_is_refused() {
        let sum = digest(JOB);
        let mut longer = JOB.to_vec();
        longer.push(b' ');
        assert_eq!(verify(&longer, Some(&sum)), Err(SealError::Mismatch));
    }

    /// A job without a sum on the command line is refused.
    #[test]
    fn missing_sum_is_refused() {
        assert_eq!(verify(JOB, None), Err(SealError::Missing));
    }

    /// A sum that is empty, too short, too long or not hexadecimal is refused.
    #[test]
    fn malformed_sum_is_refused() {
        assert_eq!(verify(JOB, Some("")), Err(SealError::Malformed));
        assert_eq!(verify(JOB, Some("abc")), Err(SealError::Malformed));
        let not_hex = "z".repeat(HEX_LENGTH);
        assert_eq!(verify(JOB, Some(&not_hex)), Err(SealError::Malformed));
        let too_long = format!("{}0", digest(JOB));
        assert_eq!(verify(JOB, Some(&too_long)), Err(SealError::Malformed));
    }

    /// The valid sum of another job is refused.
    #[test]
    fn sum_of_another_job_is_refused() {
        let other = digest(b"{}");
        assert_eq!(verify(JOB, Some(&other)), Err(SealError::Mismatch));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
