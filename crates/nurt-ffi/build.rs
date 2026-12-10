// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-ffi/build.rs
// Responsibility:   Build script of the C library.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Build script of the C library.
//!
//! On Linux it gives the shared library the SONAME `libnurt.so.<ABI major>`,
//! so that programs linked against it record the name that the dynamic linker
//! resolves, whichever file name the package installs.
//!
//! On macOS it gives the library the install name
//! `@rpath/libnurt_ffi.dylib`: a program linked against it then finds the
//! library through its run paths, also when the library has moved, as in an
//! archive of the tests run outside the build directory. Without it the
//! linker records the absolute path of the build directory. The release
//! workflow sets the install name of the packaged file with
//! `install_name_tool`.

use std::io::Write;

/// Major version of the C interface; part of the SONAME on Linux.
const ABI_MAJOR: u32 = 1;

/// Prints the build instructions of the library.
fn main() -> Result<(), String> {
    let mut out = std::io::stdout();
    writeln!(out, "cargo:rerun-if-changed=build.rs").map_err(|error| error.to_string())?;
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux") {
        writeln!(
            out,
            "cargo:rustc-cdylib-link-arg=-Wl,-soname,libnurt.so.{ABI_MAJOR}"
        )
        .map_err(|error| error.to_string())?;
    }
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos") {
        writeln!(
            out,
            "cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/libnurt_ffi.dylib"
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
