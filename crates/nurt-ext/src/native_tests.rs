// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-ext/src/native_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (native_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::error::ErrorCode;

use super::{NativeExtension, decode};
use crate::locations::ExtLocations;
use crate::manifest::Manifest;
use crate::store::InstalledExt;

fn extension(kind: &str, writes: bool) -> InstalledExt {
    let file = if kind == "native" { "library" } else { "wasm" };
    let text = format!(
        "[ext]\nname = \"acme\"\nversion = \"1.0.0\"\napi = \"nurt:ext@1.0\"\nkind = \"{kind}\"\n{file} = \"acme.so\"\n\n[[stage]]\nname = \"lint\"\ninput = [\"entry\"]\nwrites = {writes}\n\n[permissions]\nwrite = [\"/x\"]\n"
    );
    InstalledExt {
        manifest: Manifest::parse(&text).unwrap(),
        dir: std::env::temp_dir().join("nurt-native-test"),
    }
}

#[test]
fn native_libraries_need_permission_and_a_read_only_manifest() {
    let allowed = ExtLocations::new(std::env::temp_dir()).with_native(true);
    let denied = ExtLocations::new(std::env::temp_dir());
    let code = |result: nurt_contracts::error::Result<NativeExtension>| result.unwrap_err().code();
    assert_eq!(
        code(NativeExtension::load(&extension("native", false), &denied)),
        ErrorCode::Unsupported
    );
    assert_eq!(
        code(NativeExtension::load(&extension("wasm", false), &allowed)),
        ErrorCode::Unsupported
    );
    assert_eq!(
        code(NativeExtension::load(&extension("native", true), &allowed)),
        ErrorCode::Unsupported
    );
    assert_eq!(
        code(NativeExtension::load(&extension("native", false), &allowed)),
        ErrorCode::Catalog
    );
}

#[test]
fn files_that_are_not_libraries_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acme.so");
    std::fs::write(&path, b"not a library").unwrap();
    let error = NativeExtension::open("acme", &path).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Catalog);
    assert!(error.message.contains("acme"));
}

#[test]
fn responses_are_decoded_by_status() {
    let records = decode("acme.lint", 0, br#"{"records":[{"kind":"item"}]}"#).unwrap();
    assert_eq!(records, [r#"{"kind":"item"}"#]);
    let failed = decode("acme.lint", 1, br#"{"error":"bad input"}"#).unwrap_err();
    assert_eq!(failed.code(), ErrorCode::StageFailed);
    assert!(failed.message.contains("bad input"));
    let status = decode("acme.lint", 2, b"{}").unwrap_err();
    assert!(status.message.contains("status 2"));
    let silent = decode("acme.lint", 3, b"").unwrap_err();
    assert!(silent.message.contains("status 3"), "{}", silent.message);
    assert!(decode("acme.lint", 0, b"[]").is_err());
    assert!(decode("acme.lint", 0, b"{}").is_err());
}

#[cfg(unix)]
mod loaded {
    use std::sync::Arc;

    use nurt_contracts::error::ErrorCode;
    use nurt_testkit::ctx::TestContext;
    use serde_json::Value;

    use super::super::{FreeFn, NativeExtension, RunFn};
    use crate::manifest::Permissions;
    use crate::policy::{PathPolicy, PlaceholderRoots};
    use crate::stage::{ExtRuntime, GuestCall};

    const OK_RESPONSE: &[u8] = br#"{"records":[{"kind":"item","fields":{}}]}"#;
    const ERROR_RESPONSE: &[u8] = br#"{"error":"boom"}"#;

    /// Hands `body` to the host as an owned allocation.
    ///
    /// # Safety
    ///
    /// `response` and `length` are valid for writes.
    unsafe fn respond(body: &[u8], response: *mut *mut u8, length: *mut usize) {
        let boxed: Box<[u8]> = body.into();
        let size = boxed.len();
        // SAFETY: the caller passes valid out pointers.
        unsafe {
            *response = Box::into_raw(boxed).cast::<u8>();
            *length = size;
        }
    }

    unsafe extern "C" fn echo_run(
        request: *const u8,
        request_len: usize,
        response: *mut *mut u8,
        length: *mut usize,
    ) -> i32 {
        // SAFETY: the host passes a buffer valid for `request_len` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(request, request_len) };
        let parsed: Value = serde_json::from_slice(bytes).unwrap_or(Value::Null);
        let command = parsed.get("command").and_then(Value::as_str);
        let body = match command {
            Some("acme.fail") => ERROR_RESPONSE,
            Some("acme.silent") => return 0,
            Some(_) => OK_RESPONSE,
            None => b"not json",
        };
        // SAFETY: the out pointers come from the host.
        unsafe { respond(body, response, length) };
        if command == Some("acme.fail") { 1 } else { 0 }
    }

    unsafe extern "C" fn release(response: *mut u8, length: usize) {
        // SAFETY: the buffer was produced by `respond` with this length.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(response, length)) });
    }

    fn loaded() -> NativeExtension {
        let run: RunFn = echo_run;
        let free: FreeFn = release;
        NativeExtension {
            name: "acme".to_owned(),
            run,
            free,
            _library: libloading::os::unix::Library::this().into(),
        }
    }

    fn call(command: &str) -> nurt_contracts::error::Result<crate::stage::GuestOutput> {
        let policy = PathPolicy::new(
            "acme",
            &Permissions::default(),
            &PlaceholderRoots::default(),
        );
        let context = TestContext::new();
        loaded().run(
            GuestCall {
                command,
                args: r#"{"path":"/x"}"#.to_owned(),
                input: vec![r#"{"kind":"item","fields":{}}"#.to_owned(), "x".to_owned()],
                policy: &policy,
                writes: false,
            },
            &context.ctx(),
        )
    }

    #[test]
    fn responses_of_the_library_become_records_and_errors() {
        let output = call("acme.list").unwrap();
        assert_eq!(output.records, [r#"{"kind":"item","fields":{}}"#]);
        assert!(output.writes.is_empty());
        let failed = call("acme.fail").unwrap_err();
        assert_eq!(failed.code(), ErrorCode::StageFailed);
        assert!(failed.message.contains("boom"));
        assert!(call("acme.silent").is_err());
        assert_eq!(Arc::new(loaded()).name, "acme");
        assert!(format!("{:?}", loaded()).starts_with("NativeExtension"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
