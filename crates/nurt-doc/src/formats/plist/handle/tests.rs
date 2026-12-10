// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::formats::plist::handle::tests
// Responsibility:   Tests of the module handle.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::formats::plist::BINARY_REWRITTEN;

/// Parses the text into the key path for the tests.
fn key(text: &str) -> KeyPath {
    KeyPath::parse(text).unwrap()
}

const XML: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n\t<key>a</key>\n\t<integer>1</integer>\n\t<key>b</key>\n\t<array>\n\t\t<string>x</string>\n\t</array>\n</dict>\n</plist>\n";

/// Covers the case: xml changes pass the guards.
#[test]
fn xml_changes_pass_the_guards() {
    let mut handle = PlistHandle::new(PlistDocument::parse(XML).unwrap());
    let report = handle
        .set(
            &key("a"),
            &Value::Text("one".into()),
            &SetOptions::default(),
        )
        .unwrap();
    assert_eq!(report.replacements, 1);
    assert!(
        String::from_utf8_lossy(handle.text())
            .contains("\t<string>one</string>\n\t<key>b</key>")
    );
    let report = handle
        .set(&key("c.d"), &Value::Int(4), &SetOptions { create: true })
        .unwrap();
    assert_eq!(report.flags, [KEYS_CREATED_FLAG]);
    handle.remove(&key("b[0]")).unwrap();
    assert_eq!(
        handle.to_value().unwrap(),
        PlistReference(PlistKind::Xml).parse(handle.text()).unwrap()[0]
    );
    let unchanged = handle
        .set(
            &key("a"),
            &Value::Text("one".into()),
            &SetOptions::default(),
        )
        .unwrap();
    assert!(unchanged.is_unchanged());
}

/// Covers the case: cdata sections pass the meaning guard.
#[test]
fn cdata_sections_pass_the_meaning_guard() {
    let xml = b"<plist version=\"1.0\">\n<dict>\n\t<key>expr</key>\n\t<string><![CDATA[a < b && c]]></string>\n\t<key>n</key>\n\t<integer>1</integer>\n</dict>\n</plist>\n";
    let mut handle = PlistHandle::new(PlistDocument::parse(xml).unwrap());
    assert_eq!(
        PlistReference(PlistKind::Xml).parse(xml).unwrap(),
        vec![handle.to_value().unwrap()]
    );
    let report = handle
        .set(&key("n"), &Value::Int(2), &SetOptions::default())
        .unwrap();
    assert_eq!(report.replacements, 1);
    assert_eq!(
        without_cdata(b"a<![CDATA[x<y]]>b<![CDATA[open").as_ref(),
        b"ax&lt;yb<![CDATA[open"
    );
}

/// Covers the case: binary changes report the rewrite.
#[test]
fn binary_changes_report_the_rewrite() {
    let mut dictionary = plist::Dictionary::new();
    dictionary.insert("n".into(), plist::Value::Real(1.5));
    let mut bytes = Vec::new();
    plist::Value::Dictionary(dictionary)
        .to_writer_binary(&mut bytes)
        .unwrap();
    let mut handle = PlistHandle::new(PlistDocument::parse(&bytes).unwrap());
    let report = handle
        .set(&key("n"), &Value::Int(2), &SetOptions::default())
        .unwrap();
    assert_eq!(report.flags, [BINARY_REWRITTEN]);
    assert_eq!(
        handle.document().read(&key("n")).unwrap()[0].value,
        Value::Number(2.0)
    );
    assert!(handle.remove(&key("n")).is_ok());
    assert_eq!(
        handle.to_value().unwrap(),
        Value::Map(nurt_contracts::value::Fields::new())
    );
}

/// Covers the case: ascii changes pass the guards.
#[test]
fn ascii_changes_pass_the_guards() {
    let mut handle = PlistHandle::new(PlistDocument::parse(b"{ a = (x, y); b = 1; }").unwrap());
    handle
        .set(&key("a[+]"), &Value::Int(3), &SetOptions::default())
        .unwrap();
    assert_eq!(handle.text(), b"{ a = (x, y, 3); b = 1; }");
    handle.remove(&key("b")).unwrap();
    assert_eq!(handle.text(), b"{ a = (x, y, 3); }");
}

/// Covers the case: format detects by content and name.
#[test]
fn format_detects_by_content_and_name() {
    assert_eq!(PlistFormat.sniff(b"<plist>"), Confidence::High);
    assert_eq!(PlistFormat.sniff(b"{ a = b; }"), Confidence::None);
    assert_eq!(PlistFormat.input(), InputKind::Bytes);
    assert_eq!(PlistFormat.file_names(), ["info.plist"]);
    assert!(
        PlistFormat
            .open(b"<plist><foo/></plist>".to_vec(), &DocOptions::default())
            .is_err()
    );
    assert!(PlistReference(PlistKind::Xml).parse(b"<plist>").is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
