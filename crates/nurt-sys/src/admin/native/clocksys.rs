// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::clocksys
// Responsibility:   Sets the realtime clock through clock_settime(2).
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Sets the realtime clock through `clock_settime(2)`.
//!
//! The call does what `date -u -s` does: it moves `CLOCK_REALTIME` and
//! nothing else. `org.freedesktop.timedate1` is not used for the time itself,
//! because `SetTime` refuses while network time is on, which `date` does not.

use nurt_contracts::error::{Error, ErrorCode};

use super::{NativeError, NativeResult};

/// Seconds since the Unix epoch of the instant `YYYY-MM-DDTHH:MM:SSZ`.
pub(super) fn unix_seconds(instant: &str) -> Option<i64> {
    let stamp: jiff::Timestamp = instant.parse().ok()?;
    Some(stamp.as_second())
}

/// Sets the clock to `instant`.
pub(super) fn set(instant: &str) -> NativeResult<()> {
    let invalid = || {
        NativeError::Failed(Error::new(
            ErrorCode::InvalidValue,
            format!("`{instant}` is not a time of day"),
        ))
    };
    let seconds = unix_seconds(instant).ok_or_else(invalid)?;
    let spec = libc::timespec {
        tv_sec: libc::time_t::try_from(seconds).map_err(|_| invalid())?,
        tv_nsec: 0,
    };
    // SAFETY: `spec` is a valid `timespec` that outlives the call, which only
    // reads it.
    let code = unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &raw const spec) };
    if code == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    Err(match error.raw_os_error() {
        Some(libc::EPERM | libc::EACCES) => {
            NativeError::denied(format!("cannot set the clock: {error}"))
        }
        _ => NativeError::Failed(Error::new(
            ErrorCode::StageFailed,
            format!("cannot set the clock: {error}"),
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: instants become unix seconds.
    #[test]
    fn instants_become_unix_seconds() {
        assert_eq!(unix_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_seconds("2026-11-21T09:12:05Z"), Some(1_795_252_325));
        assert_eq!(unix_seconds("nonsense"), None);
    }

    /// Covers the case: a text that is not an instant is refused before the call.
    #[test]
    fn a_text_that_is_not_an_instant_is_refused_before_the_call() {
        let error = set("tomorrow").expect_err("an error");
        match error {
            NativeError::Failed(error) => assert_eq!(error.code(), ErrorCode::InvalidValue),
            other => panic!("unexpected {other:?}"),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
