// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::formats::xml::attr::tests
// Responsibility:   Tests of the module attr.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Covers the case: scan records every part of an attribute.
#[test]
fn scan_records_every_part_of_an_attribute() {
    let text = r#"<a  x = "1" y='2' >"#;
    let scanned = scan_attributes(text, 2, text.len() - 1).unwrap();
    let x = &scanned.attributes[0];
    assert_eq!(&text[x.leading.clone()], "  ");
    assert_eq!(&text[x.name.clone()], "x");
    assert_eq!(&text[x.equals.clone()], " = ");
    assert_eq!(x.quote, '"');
    assert_eq!(&text[x.value.clone()], "1");
    assert_eq!(&text[x.span.clone()], r#"x = "1""#);
    assert_eq!(scanned.attributes[1].quote, '\'');
    assert_eq!(&text[scanned.trailing.clone()], " ");
}

/// Covers the case: undeclared prefix does not find an unprefixed attribute.
#[test]
fn undeclared_prefix_does_not_find_an_unprefixed_attribute() {
    let tree = XmlTree::parse(r#"<a id="1" xmlns:p="urn:p" p:id="2"/>"#).unwrap();
    let root = tree.root();
    assert_eq!(tree.find_attribute(root, "id"), Some(0));
    assert_eq!(tree.find_attribute(root, "q:id"), None);
    assert_eq!(tree.find_attribute(root, "p:id"), Some(2));
    assert_eq!(tree.find_attribute(root, "{urn:p}id"), Some(2));
    assert_eq!(tree.find_attribute(root, "{}id"), Some(0));
}

/// Covers the case: set attribute with undeclared prefix does not overwrite unprefixed one.
#[test]
fn set_attribute_with_undeclared_prefix_does_not_overwrite_unprefixed_one() {
    let tree = XmlTree::parse(r#"<a id="1"/>"#).unwrap();
    assert!(tree.set_attribute(tree.root(), "q:id", "2").is_err());
}

/// Covers the case: scan rejects malformed attributes.
#[test]
fn scan_rejects_malformed_attributes() {
    for text in [
        r#"<a x="1"y="2">"#,
        "<a x>",
        "<a x=1>",
        r#"<a x="1>"#,
        r#"<a x="<">"#,
        r#"<a 1x="1">"#,
    ] {
        assert!(
            scan_attributes(text, 2, text.len() - 1).is_err(),
            "accepted {text}"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
