// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-doc/tests/detect_plain_text.rs
// Responsibility:   Detection of the format of a file that holds a patch, a note or a log.
// Dependencies:     nurt_doc
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A unified diff starts with `--- ` as a YAML document may, and a note may
//! start with a YAML front matter; neither is a structured document. The
//! content of a file with an extension of plain text is never sniffed, and
//! the header of a diff is not taken for the start of a YAML document.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use nurt_doc::registry::{PLAIN_TEXT_EXTENSIONS, Registry};

const DIFF: &[u8] = b"--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a: 1\n+a: 2\n";

fn detected(name: &str, content: &[u8]) -> Option<String> {
    Registry::builtin()
        .detect(Some(Path::new(name)), content)
        .map(|id| id.as_str().to_owned())
}

#[test]
fn a_patch_is_not_a_yaml_document_whatever_its_name() {
    for name in ["t.diff", "t.patch", "t.rej", "t.txt", "t.log", "x"] {
        assert_eq!(detected(name, DIFF), None, "{name}");
    }
}

#[test]
fn a_note_with_a_front_matter_is_not_a_yaml_document() {
    let note = b"---\ntitle: x\n---\nbody: [\n";
    for name in ["notes.md", "README.markdown", "notes.txt"] {
        assert_eq!(detected(name, note), None, "{name}");
    }
}

#[test]
fn a_yaml_document_is_still_detected() {
    assert_eq!(detected("x.yaml", b"a: 1\n").as_deref(), Some("yaml"));
    assert_eq!(detected("x.yml", DIFF).as_deref(), Some("yaml"));
    assert_eq!(
        detected("config", b"---\na: 1\n").as_deref(),
        Some("yaml"),
        "a file with no extension that starts with `---` on a line of its own"
    );
    assert_eq!(
        detected("config", b"--- {a: 1}\n").as_deref(),
        Some("yaml"),
        "a document that starts with `--- ` and has no diff header"
    );
}

#[test]
fn no_format_claims_an_extension_of_plain_text() {
    let registry = Registry::builtin();
    for format in registry.infos() {
        for extension in &format.extensions {
            assert!(
                !PLAIN_TEXT_EXTENSIONS.contains(&extension.as_str()),
                "{} claims `{extension}`, an extension of plain text",
                format.id.as_str()
            );
        }
    }
}
