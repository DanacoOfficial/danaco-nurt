// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::formats::xml::handle::tests
// Responsibility:   Tests of handle.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

const CREATE: SetOptions = SetOptions { create: true };

/// Opens the text as a document for the tests.
fn open(text: &str) -> XmlHandle {
    XmlHandle::open(text.as_bytes().to_vec()).unwrap()
}

/// Parses the key path for the tests.
fn key(text: &str) -> KeyPath {
    KeyPath::parse(text).unwrap()
}

/// Returns the text of the document for the tests.
fn text(handle: &XmlHandle) -> &str {
    std::str::from_utf8(handle.text()).unwrap()
}

/// Covers the case: model tree values match the value of the document.
#[test]
fn model_tree_values_match_the_value_of_the_document() {
    let handle = open(
        "<?xml version=\"1.0\"?>\n<?style a?>\n<r a=\"1\">\n  <!-- first -->\n  <b>x</b>\n  <b/>\n  <c>t<d/></c>\n  <?pi data?>\n</r>\n",
    );
    let tree = handle.tree();
    let root = tree.roots()[0];
    assert_eq!(
        tree.value_of(root, &SEMANTICS, None),
        handle.to_value().unwrap()
    );
    let found = handle.get(&key("r.b[0]")).unwrap();
    let node = &tree[found[0].node];
    assert_eq!(node.comment.as_deref(), Some("first"));
    assert_eq!(node.start.line, 5);
    assert_eq!(found[0].key, key("r.b[0]"));
}

/// Covers the case: model and xml keys select the same nodes.
#[test]
fn model_and_xml_keys_select_the_same_nodes() {
    let handle = open("<a id=\"7\"><b>x<!-- c -->y</b></a>");
    let model = handle.get(&key("a.+@id")).unwrap();
    let xml = handle.get(&key("a.@id")).unwrap();
    assert_eq!(model[0].node, xml[0].node);
    let chunk = handle.get(&key("a.b.#text[1]")).unwrap();
    assert_eq!(
        handle.tree()[chunk[0].node].value,
        Some(Value::Text("y".into()))
    );
    let again = handle.get(&chunk[0].key).unwrap();
    assert_eq!(again[0].node, chunk[0].node);
    assert_eq!(handle.tree()[chunk[0].node].name, None);
}

/// Covers the case: the key of a found attribute and of a found text is in the
/// key syntax of XML, whichever form the key was asked in.
#[test]
fn found_keys_are_in_the_key_syntax_of_xml() {
    let handle = open("<a id=\"7\"><b>x<!-- c -->y</b></a>");
    for asked in ["a.+@id", "a.@id"] {
        let found = handle.get(&key(asked)).unwrap();
        assert_eq!(found[0].key, key("a.@id"), "{asked}");
    }
    let chunk = handle.get(&key("a.b.+content[1]")).unwrap();
    assert_eq!(chunk[0].key, key("a.b.#text[1]"));
}

/// Covers the case: sets text attributes and creates elements.
#[test]
fn sets_text_attributes_and_creates_elements() {
    let mut handle = open("<p:a xmlns:p=\"urn:p\">\n  <p:b>1</p:b>\n</p:a>\n");
    handle
        .set(&key("p:a.p:b"), &Value::Int(2), &SetOptions::default())
        .unwrap();
    let report = handle
        .set(&key("p:a.c"), &Value::Bool(true), &CREATE)
        .unwrap();
    assert_eq!(report.flags, vec![KEYS_CREATED_FLAG.to_owned()]);
    assert_eq!(report.notable[0].code, Notable::KeysCreated);
    handle
        .set(&key("p:a.p:b.@n"), &Value::Text("x\"y".into()), &CREATE)
        .unwrap();
    assert_eq!(
        text(&handle),
        "<p:a xmlns:p=\"urn:p\">\n  <p:b n=\"x&quot;y\">2</p:b>\n  <p:c>true</p:c>\n</p:a>\n"
    );
}

/// Covers the case: removes one of repeated elements.
#[test]
fn removes_one_of_repeated_elements() {
    let mut handle = open("<deps>\n  <dep>a</dep>\n  <dep>b</dep>\n</deps>\n");
    let report = handle.remove(&key("deps.dep[0]")).unwrap();
    assert_eq!(report.replacements, 1);
    assert_eq!(text(&handle), "<deps>\n  <dep>b</dep>\n</deps>\n");
    let error = handle.remove(&key("deps")).unwrap_err();
    assert_eq!(error.found.as_deref(), Some(constructs::XML_DOCUMENT_ROOT));
}

/// Covers the case: replaces an element by a list and a map.
#[test]
fn replaces_an_element_by_a_list_and_a_map() {
    let mut handle = open("<a>\n  <b>1</b>\n  <c id=\"k\" xmlns:q=\"urn:q\">x</c>\n</a>\n");
    let list = Value::List(vec![Value::Text("1".into()), Value::Text("2".into())]);
    handle
        .set(&key("a.b"), &list, &SetOptions::default())
        .unwrap();
    let mut fields = Fields::new();
    fields.insert("@n".into(), Value::Int(1));
    fields.insert("d".into(), Value::Null);
    handle
        .set(&key("a.c"), &Value::Map(fields), &SetOptions::default())
        .unwrap();
    assert_eq!(
        text(&handle),
        "<a>\n  <b>1</b>\n  <b>2</b>\n  <c xmlns:q=\"urn:q\" n=\"1\">\n    <d/>\n  </c>\n</a>\n"
    );
}

/// Covers the case: setting the current value changes nothing.
#[test]
fn setting_the_current_value_changes_nothing() {
    let source = "<?xml version=\"1.0\"?>\n<a x=\"1\"><?pi d?><b> t </b></a>\n";
    let mut handle = open(source);
    let whole = handle.to_value().unwrap();
    assert!(
        handle
            .set(&key("a"), &whole, &SetOptions::default())
            .is_err()
    );
    let report = handle
        .set(&KeyPath::default(), &whole, &SetOptions::default())
        .unwrap();
    assert!(report.is_unchanged());
    let report = handle
        .set(
            &key("a.+p_pi"),
            &Value::Text("d".into()),
            &SetOptions::default(),
        )
        .unwrap();
    assert!(report.is_unchanged());
    let report = handle
        .set(
            &key("a.b"),
            &Value::Text("t".into()),
            &SetOptions::default(),
        )
        .unwrap();
    assert!(report.is_unchanged());
    assert_eq!(text(&handle), source);
}

/// Covers the case: instructions and declarations are kept as written.
#[test]
fn instructions_and_declarations_are_kept_as_written() {
    let mut handle = open("<?xml version=\"1.0\"?>\n<!DOCTYPE a>\n<a><?pi d?></a>");
    let error = handle
        .set(
            &key("a.+p_pi"),
            &Value::Text("e".into()),
            &SetOptions::default(),
        )
        .unwrap_err();
    assert_eq!(error.found.as_deref(), Some(XML_PROCESSING_INSTRUCTION));
    let error = handle.remove(&key("+directive")).unwrap_err();
    assert_eq!(error.found.as_deref(), Some(XML_DTD_INTERNAL_SUBSET));
    let error = handle
        .set(&key("a.+p_new"), &Value::Text("e".into()), &CREATE)
        .unwrap_err();
    assert_eq!(error.found.as_deref(), Some(XML_PROCESSING_INSTRUCTION));
    assert_eq!(
        handle.remove(&key("a.+p_x")).unwrap_err().code,
        ErrorCode::KeyNotFound
    );
}

/// Covers the case: edits documents in single byte and utf16 encodings.
#[test]
fn edits_documents_in_single_byte_and_utf16_encodings() {
    let latin = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<a>caf\xE9</a>\n".to_vec();
    let mut handle = XmlHandle::open(latin).unwrap();
    let node = handle.get(&key("a")).unwrap()[0].node;
    let span = handle.tree()[node].span;
    assert_eq!(&handle.text()[span.start..span.end], b"<a>caf\xE9</a>");
    handle
        .set(
            &key("a"),
            &Value::Text("th\u{E9} \u{20AC}".into()),
            &SetOptions::default(),
        )
        .unwrap();
    assert!(handle.text().ends_with(b"<a>th\xE9 &#x20AC;</a>\n"));

    let source = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><a>x</a>";
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(source.encode_utf16().flat_map(u16::to_le_bytes));
    let mut handle = XmlHandle::open(bytes).unwrap();
    handle
        .set(&key("a"), &Value::Text("y".into()), &SetOptions::default())
        .unwrap();
    let decoded: Vec<u16> = handle.text()[2..]
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    assert_eq!(
        String::from_utf16(&decoded).unwrap(),
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?><a>y</a>"
    );
    assert_eq!(handle.encoding().label(), "utf-16le");
}

/// Covers the case: sniffs xml documents.
#[test]
fn sniffs_xml_documents() {
    assert_eq!(
        XmlFormat.sniff(b"\xEF\xBB\xBF <?xml version='1.0'?>"),
        Confidence::High
    );
    assert_eq!(XmlFormat.sniff(b"<!-- c --><a/>"), Confidence::Medium);
    assert_eq!(XmlFormat.sniff(b"<svg/>"), Confidence::Medium);
    assert_eq!(XmlFormat.sniff(b"\xFF\xFE<\x00a\x00"), Confidence::Medium);
    assert_eq!(XmlFormat.sniff(b"<?xml-stylesheet x?>"), Confidence::Medium);
    assert_eq!(XmlFormat.sniff(b"{\"a\": 1}"), Confidence::None);
    assert_eq!(XmlFormat.sniff(b"< a"), Confidence::None);
    assert_eq!(XmlFormat.input(), InputKind::Bytes);
    assert!(XmlFormat.extensions().contains(&"csproj"));
}

/// Covers the case: reference reader follows the value model.
#[test]
fn reference_reader_follows_the_value_model() {
    let text = "<?xml version=\"1.0\"?><!DOCTYPE r [<!ENTITY e \"E\">]>\r\n<r a=\"x\ty &amp; &#10;\"><b>1</b><b><![CDATA[ 2 ]]></b>t&e;<!-- c -->u<?p q?></r>";
    let handle = open(text);
    let values = handle.reference().parse(text.as_bytes()).unwrap();
    assert_eq!(values, vec![handle.to_value().unwrap()]);
    let reference = XmlReference::default();
    for invalid in [
        "<a><b></a>",
        "<a/><b/>",
        "text<a/>",
        "<a>&undeclared;</a>",
        "<a>&#0;</a>",
        "",
    ] {
        assert!(reference.parse(invalid.as_bytes()).is_err(), "{invalid}");
    }
}

/// Covers the case: rejects changes whose meaning differs.
#[test]
fn rejects_changes_whose_meaning_differs() {
    let mut handle = open("<a>x<b/>y</a>");
    let error = handle.remove(&key("a.b")).unwrap_err();
    assert_eq!(error.found.as_deref(), Some(DOC_SEMANTIC_MISMATCH));
    assert_eq!(text(&handle), "<a>x<b/>y</a>");
}

/// Returns the byte offset of the error of the bytes for the tests.
fn error_byte(bytes: &[u8]) -> u64 {
    let error = XmlHandle::open(bytes.to_vec()).unwrap_err();
    error
        .data()
        .location
        .as_ref()
        .and_then(|location| location.byte)
        .unwrap()
}

/// Covers the case: syntax issue counts bytes of the file after a byte order mark.
#[test]
fn syntax_issue_counts_bytes_of_the_file_after_a_byte_order_mark() {
    let plain = b"<a><b></a>".to_vec();
    let marked = [UTF8_BOM, plain.as_slice()].concat();
    let issues = XmlFormat.check_syntax(&marked, &DocOptions::default());
    let expected = error_byte(&plain) + 3;
    assert_eq!(issues[0].span.bytes, ByteRange::new(expected, expected));
    let issues = XmlFormat.check_syntax(&plain, &DocOptions::default());
    let expected = error_byte(&plain);
    assert_eq!(issues[0].span.bytes, ByteRange::new(expected, expected));
}

/// Covers the case: syntax issue counts bytes of the file in a single byte encoding.
#[test]
fn syntax_issue_counts_bytes_of_the_file_in_a_single_byte_encoding() {
    let bytes = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a>\xE9<b></a>".to_vec();
    let in_text = error_byte(&bytes);
    let issues = XmlFormat.check_syntax(&bytes, &DocOptions::default());
    assert_eq!(
        issues[0].span.bytes,
        ByteRange::new(in_text - 1, in_text - 1)
    );
}

/// Covers the case: syntax issue of a decoding error keeps the offset of the file.
#[test]
fn syntax_issue_of_a_decoding_error_keeps_the_offset_of_the_file() {
    let issues = XmlFormat.check_syntax(b"<a>\xFF</a>", &DocOptions::default());
    assert_eq!(issues[0].span.bytes, ByteRange::new(3, 3));
}

/// Covers the case: codec detects byte order marks and line endings.
#[test]
fn codec_detects_byte_order_marks_and_line_endings() {
    let detection = CODEC.detect(b"\xFF\xFEa\x00");
    assert_eq!(
        detection.encoding.map(|e| e.label),
        Some("utf-16le".to_owned())
    );
    assert_eq!(line_ending(b"a\r\nb\r\n"), LineEnding::CrLf);
    assert_eq!(line_ending(b"a\nb\r"), LineEnding::Mixed);
    assert_eq!(line_ending(b"a"), LineEnding::None);
    assert!(
        CODEC
            .encode("\u{20AC}", &labelled("iso-8859-2", false))
            .is_err()
    );
    assert!(
        CODEC
            .decode(b"a", &labelled("no-such-label", false))
            .is_err()
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
