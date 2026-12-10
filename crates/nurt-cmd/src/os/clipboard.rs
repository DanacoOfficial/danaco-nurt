// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::os::clipboard
// Responsibility:   Writing text to the Windows clipboard.
// Dependencies:     windows-sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Writing text to the Windows clipboard.
//!
//! [`set_text`] replaces the content of the clipboard with Unicode text. The
//! clipboard is opened with a few retries because another program may hold it
//! for a short time. Outside Windows the function reports
//! [`std::io::ErrorKind::Unsupported`].

/// Replaces the content of the clipboard with `text`.
///
/// # Errors
///
/// Returns the last operating system error when the clipboard cannot be
/// opened, the memory cannot be allocated or the clipboard refuses the data;
/// returns [`std::io::ErrorKind::Unsupported`] outside Windows.
#[cfg(windows)]
pub(crate) fn set_text(text: &str) -> std::io::Result<()> {
    imp::set_text(text)
}

/// Replaces the content of the clipboard with `text`.
///
/// # Errors
///
/// Returns the last operating system error when the clipboard cannot be
/// opened, the memory cannot be allocated or the clipboard refuses the data;
/// returns [`std::io::ErrorKind::Unsupported`] outside Windows.
#[cfg(not(windows))]
pub(crate) fn set_text(_text: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "the clipboard is available only on Windows",
    ))
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::ptr;
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

    /// Number of attempts to open the clipboard.
    const OPEN_ATTEMPTS: u32 = 10;

    /// Pause between attempts to open the clipboard.
    const OPEN_RETRY_DELAY: Duration = Duration::from_millis(10);

    /// Open clipboard; closes it when dropped.
    struct OpenGuard;

    impl OpenGuard {
        /// Opens the clipboard for the current task, retrying a few times.
        fn open() -> io::Result<Self> {
            let mut last_error = io::Error::from(io::ErrorKind::Other);
            for attempt in 0..OPEN_ATTEMPTS {
                // SAFETY: a null window handle associates the open clipboard
                // with the current task; the call has no other precondition.
                if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                    return Ok(Self);
                }
                last_error = io::Error::last_os_error();
                if attempt + 1 < OPEN_ATTEMPTS {
                    thread::sleep(OPEN_RETRY_DELAY);
                }
            }
            Err(last_error)
        }
    }

    impl Drop for OpenGuard {
        /// Closes the clipboard when the guard is dropped.
        fn drop(&mut self) {
            // SAFETY: the guard exists only while this task has the clipboard
            // open, so closing it is valid; a failure leaves nothing to undo.
            unsafe { CloseClipboard() };
        }
    }

    /// Global memory block that is freed when dropped unless ownership was
    /// passed to the clipboard.
    struct Block(HGLOBAL);

    impl Block {
        /// Allocates a movable block of `bytes` bytes.
        fn allocate(bytes: usize) -> io::Result<Self> {
            // SAFETY: GMEM_MOVEABLE with any size is a valid request; the
            // result is checked for null before use.
            let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
            if handle.is_null() {
                Err(io::Error::last_os_error())
            } else {
                Ok(Self(handle))
            }
        }

        /// Copies `units` into the block, which holds at least that many
        /// UTF-16 code units.
        fn fill(&self, units: &[u16]) -> io::Result<()> {
            // SAFETY: the handle comes from a successful GlobalAlloc call and
            // has not been freed or handed over.
            let target = unsafe { GlobalLock(self.0) }.cast::<u16>();
            if target.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the block was allocated with room for `units.len()`
            // code units, `target` points to its start and is locked, and the
            // source slice cannot overlap freshly allocated memory.
            unsafe { ptr::copy_nonoverlapping(units.as_ptr(), target, units.len()) };
            // SAFETY: the block was locked by the call above; the returned
            // zero lock count is the expected outcome and not an error.
            unsafe { GlobalUnlock(self.0) };
            Ok(())
        }

        /// Gives the block to the clipboard as Unicode text.
        fn hand_over(self) -> io::Result<()> {
            // SAFETY: the clipboard is open and emptied by the caller, the
            // block is a movable unlocked allocation and the format expects
            // such a block.
            let result = unsafe { SetClipboardData(u32::from(CF_UNICODETEXT), self.0) };
            if result.is_null() {
                return Err(io::Error::last_os_error());
            }
            std::mem::forget(self);
            Ok(())
        }
    }

    impl Drop for Block {
        /// Frees the global memory when the handle is dropped.
        fn drop(&mut self) {
            // SAFETY: the handle is a live allocation that the clipboard did
            // not take over, because ownership passes only after success.
            unsafe { GlobalFree(self.0) };
        }
    }

    /// Replaces the content of the clipboard with `text`.
    pub(super) fn set_text(text: &str) -> io::Result<()> {
        let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = units.len() * std::mem::size_of::<u16>();
        let _clipboard = OpenGuard::open()?;
        // SAFETY: the clipboard is open in this task, as the guard holds it.
        if unsafe { EmptyClipboard() } == 0 {
            return Err(io::Error::last_os_error());
        }
        let block = Block::allocate(bytes)?;
        block.fill(&units)?;
        block.hand_over()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
