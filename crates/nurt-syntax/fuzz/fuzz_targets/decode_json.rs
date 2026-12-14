// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/fuzz/fuzz_targets/decode_json.rs
// Responsibility:   Fuzz target of the JSON decoders.
// Dependencies:     libfuzzer_sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Fuzz target of the JSON decoders.
//!
//! No input may panic. A decoded tree that passes validation encodes to CBOR,
//! decodes back to the same tree and has a hash.

#![no_main]

use libfuzzer_sys::fuzz_target;
use nurt_syntax::cbor;
use nurt_syntax::hash::ast_hash;
use nurt_syntax::json::{decode_bound, decode_surface};
use nurt_syntax::validate::{validate_bound, validate_surface};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(document) = decode_surface(text)
        && validate_surface(&document).is_ok()
    {
        let Ok(bytes) = cbor::encode(&document) else {
            panic!("a decoded surface tree encodes");
        };
        assert_eq!(cbor::decode_surface(&bytes).ok(), Some(document.clone()));
        assert!(
            ast_hash(&document).is_ok(),
            "a decoded surface tree has a hash"
        );
    }
    if let Ok(document) = decode_bound(text)
        && validate_bound(&document).is_ok()
    {
        let Ok(bytes) = cbor::encode(&document) else {
            panic!("a decoded bound tree encodes");
        };
        assert_eq!(cbor::decode_bound(&bytes).ok(), Some(document.clone()));
        assert!(
            ast_hash(&document).is_ok(),
            "a decoded bound tree has a hash"
        );
    }
});

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
