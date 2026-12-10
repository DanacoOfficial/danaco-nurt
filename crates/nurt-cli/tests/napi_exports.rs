// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/napi_exports.rs
// Responsibility:   Tests of the list of Node-API symbols that the nurt executable exports.
// Dependencies:     build_support/napi_symbols.rs, the nurt binary
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the export list of Node-API symbols.
//!
//! The build script reads the list from the sources of `nurt-napi` with the
//! scanner of `build_support/napi_symbols.rs`, which this test includes. The
//! tests check the scanner on samples, the list against the sources, and on
//! Windows the export table of the built `nurt.exe` against the list.

use std::path::{Path, PathBuf};

#[path = "../build_support/napi_symbols.rs"]
mod napi_symbols;

fn napi_sources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../nurt-napi/src")
}

#[test]
fn scanner_reads_both_attribute_forms() {
    let text = "#[unsafe(no_mangle)]\npub extern \"C\" fn napi_a(x: i32) {}\n\n#[no_mangle]\n/// Docs.\n#[allow(clippy::all)]\npub unsafe extern \"C\" fn uv_b() {}\n";
    assert_eq!(
        napi_symbols::scan(text),
        Ok(vec!["napi_a".to_owned(), "uv_b".to_owned()])
    );
}

#[test]
fn scanner_ignores_function_pointer_types() {
    let text = "type Register = unsafe extern \"C\" fn(i32) -> i32;\nfn plain() {}\n";
    assert_eq!(napi_symbols::scan(text), Ok(Vec::new()));
}

#[test]
fn scanner_rejects_a_definition_without_the_attribute() {
    let result = napi_symbols::scan("pub extern \"C\" fn napi_a() {}\n");
    assert!(result.is_err_and(|message| message.contains("no no_mangle")));
}

#[test]
fn scanner_rejects_the_attribute_without_a_definition() {
    let result = napi_symbols::scan("#[unsafe(no_mangle)]\nstatic VALUE: i32 = 1;\n");
    assert!(result.is_err_and(|message| message.contains("not followed")));
}

#[test]
fn scanner_rejects_a_name_without_a_node_api_prefix() {
    let result = napi_symbols::scan("#[unsafe(no_mangle)]\npub extern \"C\" fn helper() {}\n");
    assert!(result.is_err_and(|message| message.contains("no Node-API prefix")));
}

#[test]
fn list_matches_the_sources_of_nurt_napi() {
    let names = napi_symbols::exported_functions(&napi_sources())
        .expect("the sources of nurt-napi are scanned");
    for anchor in [
        "napi_create_object",
        "napi_module_register",
        "napi_create_buffer",
        "node_api_get_module_file_name",
        "uv_default_loop",
    ] {
        assert!(
            names.iter().any(|name| name == anchor),
            "{anchor} is missing from the list"
        );
    }
    // Every definition of an extern "C" function in the sources is in the list.
    let mut definitions = 0;
    for entry in std::fs::read_dir(napi_sources()).expect("the directory is read") {
        let path = entry.expect("the entry is read").path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            let text = std::fs::read_to_string(&path).expect("the file is read");
            definitions += text
                .lines()
                .filter(|line| line.trim_start().starts_with("pub extern \"C\" fn "))
                .count();
        }
    }
    assert_eq!(names.len(), definitions);
    assert!(
        names.windows(2).all(|pair| pair[0] < pair[1]),
        "the list is sorted without duplicates"
    );
}

/// The names in the export table of the PE file `image`, or a description of
/// the first part of the file that does not have the expected form.
#[cfg(windows)]
fn pe_exports(image: &[u8]) -> Result<Vec<String>, String> {
    fn u16_at(image: &[u8], at: usize) -> usize {
        let bytes: [u8; 2] = image
            .get(at..at + 2)
            .and_then(|slice| slice.try_into().ok())
            .unwrap_or_default();
        usize::from(u16::from_le_bytes(bytes))
    }
    fn u32_at(image: &[u8], at: usize) -> usize {
        let bytes: [u8; 4] = image
            .get(at..at + 4)
            .and_then(|slice| slice.try_into().ok())
            .unwrap_or_default();
        u32::from_le_bytes(bytes) as usize
    }
    let header = u32_at(image, 0x3c);
    if image.get(header..header + 4) != Some(b"PE\0\0".as_slice()) {
        return Err("the file has no PE signature".to_owned());
    }
    let coff = header + 4;
    let sections = u16_at(image, coff + 2);
    let optional_size = u16_at(image, coff + 16);
    let optional = coff + 20;
    let directories = match u16_at(image, optional) {
        0x10b => optional + 96,
        0x20b => optional + 112,
        other => return Err(format!("unknown optional header signature {other:#x}")),
    };
    let export_rva = u32_at(image, directories);
    if export_rva == 0 {
        return Err("the image has no export table".to_owned());
    }
    let table = optional + optional_size;
    let to_offset = |rva: usize| -> Result<usize, String> {
        for index in 0..sections {
            let section = table + index * 40;
            let start = u32_at(image, section + 12);
            let size = u32_at(image, section + 8).max(u32_at(image, section + 16));
            if rva >= start && rva < start + size {
                return Ok(rva - start + u32_at(image, section + 20));
            }
        }
        Err(format!("the address {rva:#x} is in no section"))
    };
    let directory = to_offset(export_rva)?;
    let count = u32_at(image, directory + 24);
    let names = to_offset(u32_at(image, directory + 32))?;
    (0..count)
        .map(|index| {
            let start = to_offset(u32_at(image, names + index * 4))?;
            let tail = image.get(start..).unwrap_or_default();
            let length = tail
                .iter()
                .position(|byte| *byte == 0)
                .ok_or_else(|| format!("the export name at {start:#x} has no terminating zero"))?;
            Ok(String::from_utf8_lossy(tail.get(..length).unwrap_or_default()).into_owned())
        })
        .collect()
}

#[cfg(windows)]
#[test]
fn nurt_exe_exports_every_node_api_function() {
    let image = std::fs::read(env!("CARGO_BIN_EXE_nurt")).expect("nurt.exe is read");
    let exported = pe_exports(&image).expect("the export table of nurt.exe is read");
    let expected = napi_symbols::exported_functions(&napi_sources())
        .expect("the sources of nurt-napi are scanned");
    let missing: Vec<&String> = expected
        .iter()
        .filter(|name| !exported.contains(name))
        .collect();
    assert!(missing.is_empty(), "nurt.exe does not export: {missing:?}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
