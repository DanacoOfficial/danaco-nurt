// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::firewall::lock::named
// Responsibility:   The mutex of Windows in a private namespace that holds the lock of the firewall changes.
// Dependencies:     windows_sys
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The mutex of Windows that holds the lock of the firewall changes.
//!
//! Any account may make a mutex in the namespace `Global\`, so a name there
//! can be taken, and held or closed to the administrators, by an account
//! without rights. The mutex therefore lies in a private namespace whose
//! boundary carries the SID of the administrators: Windows lets a process
//! make or open such a namespace only when its token holds that SID enabled,
//! so no other account can make an object under the name.

use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, LocalFree, WAIT_ABANDONED, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    CreateWellKnownSid, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, SECURITY_MAX_SID_SIZE,
    WELL_KNOWN_SID_TYPE, WinBuiltinAdministratorsSid,
};
use windows_sys::Win32::System::Threading::{
    AddSIDToBoundaryDescriptor, CreateBoundaryDescriptorW, CreateMutexW, CreatePrivateNamespaceW,
    DeleteBoundaryDescriptor, OpenPrivateNamespaceW, ReleaseMutex, WaitForSingleObject,
};

/// Attempts to open a namespace that another process is closing.
const OPEN_ATTEMPTS: u32 = 5;

/// The private namespace of a mutex.
#[derive(Debug, Clone, Copy)]
pub(super) struct Namespace {
    /// Name of the boundary and of the namespace in the names of this process.
    pub(super) name: &'static str,
    /// The group whose members alone make and open the namespace.
    pub(super) members: WELL_KNOWN_SID_TYPE,
    /// Access to the namespace and to the mutex, a security descriptor in the
    /// text form of Windows.
    pub(super) access: &'static str,
}

/// The namespace of the lock of the firewall changes: the administrators
/// (the account `SYSTEM` is one of them) make and open it, and `SYSTEM` and
/// the administrators alone have access, with no entry inherited.
pub(super) const ADMINISTRATORS: Namespace = Namespace {
    name: "NurtFirewall",
    members: WinBuiltinAdministratorsSid,
    access: "D:P(A;;GA;;;SY)(A;;GA;;;BA)",
};

/// The namespaces that this process entered, by name. Windows lets a process
/// enter a namespace once (a second call ends with `ERROR_DUP_NAME`), so the
/// process enters each one at its first mutex and stays in it until it ends;
/// every later mutex of the process uses the same entry.
static ENTERED: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

/// An open handle of the mutex.
#[derive(Debug)]
pub(super) struct Mutex {
    handle: HANDLE,
}

impl Drop for Mutex {
    /// Closes the mutex.
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful call and is closed
        // exactly once.
        unsafe { CloseHandle(self.handle) };
    }
}

/// The mutex owned by the thread that took it.
#[derive(Debug)]
pub(super) struct OwnedMutex(pub(super) Mutex);

impl Drop for OwnedMutex {
    /// Releases the mutex before its handle closes.
    fn drop(&mut self) {
        // SAFETY: the handle is open; the mutex is owned by this thread, since
        // a `HostLock` is not sent to another thread.
        unsafe { ReleaseMutex(self.0.handle) };
    }
}

impl Mutex {
    /// Takes the mutex without waiting: `true` when the thread owns it now,
    /// also when the process that held it ended without releasing it, `false`
    /// while another change holds it.
    pub(super) fn try_own(&self) -> io::Result<bool> {
        // SAFETY: the handle is open for the life of `self`.
        match unsafe { WaitForSingleObject(self.handle, 0) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

/// Text with a closing zero, as Windows reads it.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A security descriptor made from its text form, freed when dropped.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    /// Makes the descriptor of `access`.
    fn new(access: &str) -> io::Result<Self> {
        let text = wide(access);
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the text ends with a zero; `descriptor` receives a buffer
        // that the drop frees.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &raw mut descriptor,
                ptr::null_mut(),
            )
        };
        if converted == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(descriptor))
    }

    /// The attributes that give the descriptor to a new object.
    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

impl Drop for Descriptor {
    /// Frees the descriptor.
    fn drop(&mut self) {
        // SAFETY: the descriptor came from
        // `ConvertStringSecurityDescriptorToSecurityDescriptorW` and is freed
        // once.
        unsafe { LocalFree(self.0) };
    }
}

/// The boundary of a private namespace, deleted when dropped.
struct Boundary(HANDLE);

impl Boundary {
    /// Makes the boundary `name` that the members of `group` alone pass.
    fn new(name: &str, group: WELL_KNOWN_SID_TYPE) -> io::Result<Self> {
        let mut sid = [0_u8; SECURITY_MAX_SID_SIZE as usize];
        let mut size = SECURITY_MAX_SID_SIZE;
        // SAFETY: `sid` has the largest size of a SID and `size` names it.
        let made = unsafe {
            CreateWellKnownSid(
                group,
                ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &raw mut size,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        let name = wide(name);
        // SAFETY: the name ends with a zero.
        let handle = unsafe { CreateBoundaryDescriptorW(name.as_ptr(), 0) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut boundary = Self(handle);
        // SAFETY: the boundary is open and `sid` holds the SID made above;
        // the call may replace the handle, which `boundary` then owns.
        let added =
            unsafe { AddSIDToBoundaryDescriptor(&raw mut boundary.0, sid.as_mut_ptr().cast()) };
        if added == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(boundary)
    }
}

impl Drop for Boundary {
    /// Deletes the boundary descriptor.
    fn drop(&mut self) {
        // SAFETY: the handle came from `CreateBoundaryDescriptorW` and is
        // deleted once.
        unsafe { DeleteBoundaryDescriptor(self.0) };
    }
}

/// Makes the namespace of `boundary`, or opens the one that another process
/// made; a namespace that its last holder closes between the two calls is
/// made again.
fn enter(
    boundary: &Boundary,
    alias: &[u16],
    attributes: &SECURITY_ATTRIBUTES,
) -> io::Result<HANDLE> {
    let mut last = io::Error::other("the namespace was not opened");
    for _ in 0..OPEN_ATTEMPTS {
        // SAFETY: the attributes, the boundary and the alias, which ends with
        // a zero, outlive the call.
        let made = unsafe { CreatePrivateNamespaceW(attributes, boundary.0, alias.as_ptr()) };
        if !made.is_null() {
            return Ok(made);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != i32::try_from(ERROR_ALREADY_EXISTS).ok() {
            return Err(error);
        }
        // SAFETY: as above.
        let opened = unsafe { OpenPrivateNamespaceW(boundary.0, alias.as_ptr()) };
        if !opened.is_null() {
            return Ok(opened);
        }
        last = io::Error::last_os_error();
        if last.kind() == io::ErrorKind::PermissionDenied {
            break;
        }
    }
    Err(last)
}

/// Enters the namespace unless this process is in it already.
fn enter_once(namespace: Namespace, attributes: &SECURITY_ATTRIBUTES) -> io::Result<()> {
    let mut entered = ENTERED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if entered.contains(&namespace.name) {
        return Ok(());
    }
    let boundary = Boundary::new(namespace.name, namespace.members)?;
    // The handle of the namespace is kept open until the process ends, so
    // that the names under it stay valid for every mutex of the process.
    enter(&boundary, &wide(namespace.name), attributes)?;
    entered.push(namespace.name);
    Ok(())
}

/// Makes or opens the mutex `name` in the private namespace `namespace`.
///
/// # Errors
///
/// The error of Windows; an account that is not a member of the group of
/// the namespace gets `PermissionDenied`.
pub(super) fn open(namespace: Namespace, name: &str) -> io::Result<Mutex> {
    let descriptor = Descriptor::new(namespace.access)?;
    let attributes = descriptor.attributes();
    enter_once(namespace, &attributes)?;
    let path = wide(&format!(r"{}\{name}", namespace.name));
    // SAFETY: the path ends with a zero and the attributes, with the
    // descriptor they point to, outlive the call.
    let handle = unsafe { CreateMutexW(&raw const attributes, 0, path.as_ptr()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(Mutex { handle })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
