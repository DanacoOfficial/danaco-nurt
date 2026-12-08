// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/src/html/dom_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (dom_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn decodes_named_and_numeric_references() {
    assert_eq!(
        decode_entities("a &amp; b &#261;&#x142; &unknown; &"),
        "a & b \u{105}\u{142} &unknown; &"
    );
}

#[test]
fn hostile_nesting_does_not_exhaust_the_stack() {
    let depth = 20_000;
    let source = format!(
        "{}deep text{}",
        "<div>".repeat(depth),
        "</div>".repeat(depth)
    );
    let root = parse(&source);
    assert!(root.text().contains("deep text"));
    let page = crate::html::convert_html(&source, &crate::html::ConvertOptions::default());
    assert!(
        page.blocks
            .iter()
            .any(|block| block.text.contains("deep text"))
    );
}

#[test]
fn builds_elements_with_attributes_and_text() {
    let root = parse(
        "<html lang=\"pl\"><body><p class='x'>Tom &amp; Jerry<br>next</p>\
             <script>var a = '<b>';</script></body></html>",
    );
    let html = root.find("html").unwrap();
    assert_eq!(html.attr("lang"), Some("pl"));
    let p = root.find("p").unwrap();
    assert_eq!(p.attr("class"), Some("x"));
    assert_eq!(p.text(), "Tom & Jerry next");
    let script = root.find("script").unwrap();
    assert!(matches!(&script.children[0], Node::Text(text) if text.contains("<b>")));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
