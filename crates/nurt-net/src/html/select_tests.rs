// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/src/html/select_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (select_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::html::convert_markdown;

#[test]
fn matches_inflected_forms_and_diacritics() {
    assert!(matches("install", "installation"));
    assert!(matches("packages", "package"));
    assert!(!matches("pac", "package"));
    assert_eq!(
        fold("\u{104}\u{106}\u{118}\u{141}\u{143}\u{d3}\u{15a}\u{179}\u{17b} Caf\u{e9}"),
        "acelnoszz cafe"
    );
}

#[test]
fn find_keeps_context_and_marks_gaps() {
    let page = convert_markdown("a\n\nb package\n\nc\n\nd\n\ne\n\nf package");
    let pattern = Regex::new("package").unwrap();
    let texts: Vec<String> = find(&page.blocks, &pattern, 1)
        .into_iter()
        .map(|block| block.text)
        .collect();
    assert_eq!(texts, vec!["a", "b package", "c", "…", "e", "f package"]);
}

#[test]
fn find_accepts_the_largest_context() {
    let page = convert_markdown("a\n\nb package\n\nc");
    let pattern = Regex::new("package").unwrap();
    assert_eq!(find(&page.blocks, &pattern, usize::MAX).len(), 3);
    assert!(find(&[], &pattern, 1).is_empty());
}

#[test]
fn section_reports_candidates_and_prefers_exact_titles() {
    let page = convert_markdown("# Install notes\n\nx\n\n# Install\n\ny");
    let found = section(&page.blocks, "INSTALL").unwrap();
    assert_eq!(found[1].text, "y");
    let candidates = section(&page.blocks, "none").unwrap_err();
    assert_eq!(candidates, vec!["Install notes", "Install"]);
}

#[test]
fn query_limits_and_orders_by_document() {
    let page = convert_markdown(
        "# A\n\npackage install guide\n\nother\n\n# B\n\ninstall the package now\n\npackage",
    );
    let best = query(&page.blocks, "install package", 2);
    let texts: Vec<&str> = best.iter().map(|block| block.text.as_str()).collect();
    assert_eq!(
        texts,
        vec!["A", "package install guide", "B", "install the package now"]
    );
    assert!(query(&page.blocks, "", 2).is_empty());
}

#[test]
fn outline_lists_sections_with_sizes() {
    let page = convert_markdown("# Title\n\nbody text\n\n## Part\n\nmore");
    let entries = sections(&page.blocks, TextForm::Markdown);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].chars, "# Title".len() + "body text".len());
    let text = outline(Some("T"), "content", &entries, Some("/tmp/full.md"));
    assert!(text.contains("sections (chars):\n  Title (16)\n    Part (11)"));
    assert!(text.ends_with("full content: /tmp/full.md"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
