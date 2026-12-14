// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::tests::types::guids_collections_and_paths
// Responsibility:   Tests of the types for GUIDs, versions, URIs, regular expressions, collections, paths and directory operations.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn guids_and_versions() {
    let mut c = ctx();
    let g = "System.Guid";
    let empty = en(&mut c, g, "Empty");
    assert_value!(
        c,
        "Empty",
        c.call(&empty, "ToString", &[]),
        "00000000-0000-0000-0000-000000000000"
    );
    let parsed = must(c.static_call(g, "Parse", &[s("D3B07384-D9A0-4C36-A1F4-5E3F1D6A4A1B")]));
    assert_value!(
        c,
        "Parse lower case",
        c.call(&parsed, "ToString", &[]),
        "d3b07384-d9a0-4c36-a1f4-5e3f1d6a4a1b"
    );
    assert_value!(
        c,
        "N",
        c.call(&parsed, "ToString", &[s("N")]),
        "d3b07384d9a04c36a1f45e3f1d6a4a1b"
    );
    assert_value!(
        c,
        "B",
        c.call(&parsed, "ToString", &[s("B")]),
        "{d3b07384-d9a0-4c36-a1f4-5e3f1d6a4a1b}"
    );
    assert_value!(
        c,
        "P",
        c.call(&parsed, "ToString", &[s("P")]),
        "(d3b07384-d9a0-4c36-a1f4-5e3f1d6a4a1b)"
    );
    let again = must(c.static_call(g, "Parse", &[s("d3b07384d9a04c36a1f45e3f1d6a4a1b")]));
    assert_value!(c, "Equals", c.call(&parsed, "Equals", &[again]), "True");
    let fresh = must(c.static_call(g, "NewGuid", &[]));
    let text = must(c.call(&fresh, "ToString", &[]));
    assert_eq!(c.text(&text).len(), 36);
    let version_digit = must(c.call(&text, "Substring", &[i(14), i(1)]));
    assert_eq!(c.text(&version_digit), "4");
    assert_value!(
        c,
        "ToByteArray length",
        {
            let a = must(c.call(&fresh, "ToByteArray", &[]));
            c.prop(&a, "Length")
        },
        "16"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryParse",
        c.static_call(g, "TryParse", &[s("nope"), r]),
        "False"
    );
    assert_error!(
        "Parse error",
        c.static_call(g, "Parse", &[s("nope")]),
        "FormatException"
    );
    let converted = must(c.convert_to(&s("d3b07384-d9a0-4c36-a1f4-5e3f1d6a4a1b"), "System.Guid"));
    assert_value!(
        c,
        "convert",
        c.call(&converted, "ToString", &[s("N")]),
        "d3b07384d9a04c36a1f45e3f1d6a4a1b"
    );

    let v = must(c.new_object("System.Version", &[s("1.2.3")]));
    assert_value!(c, "Major", c.prop(&v, "Major"), "1");
    assert_value!(c, "Minor", c.prop(&v, "Minor"), "2");
    assert_value!(c, "Build", c.prop(&v, "Build"), "3");
    assert_value!(c, "Revision", c.prop(&v, "Revision"), "-1");
    assert_value!(c, "Version text", c.call(&v, "ToString", &[]), "1.2.3");
    assert_value!(c, "Version fields", c.call(&v, "ToString", &[i(2)]), "1.2");
    let two = must(c.new_object("System.Version", &[i(1), i(2)]));
    assert_value!(c, "Version ctor", c.call(&two, "ToString", &[]), "1.2");
    let ten = must(c.new_object("System.Version", &[s("1.10")]));
    let nine = must(c.new_object("System.Version", &[s("1.9")]));
    assert_value!(c, "CompareTo", c.call(&ten, "CompareTo", &[nine]), "1");
    let four = must(c.static_call("System.Version", "Parse", &[s("2.0.0.1")]));
    assert_value!(c, "Revision parsed", c.prop(&four, "Revision"), "1");
    let (r, _cell) = out();
    assert_value!(
        c,
        "Version TryParse",
        c.static_call("System.Version", "TryParse", &[s("x"), r]),
        "False"
    );
    assert_error!(
        "Version one part",
        c.new_object("System.Version", &[s("1")]),
        "ArgumentException"
    );

    let sem = must(c.new_object(
        "System.Management.Automation.SemanticVersion",
        &[s("1.2.3-beta.1+build5")],
    ));
    assert_value!(c, "SemVer Major", c.prop(&sem, "Major"), "1");
    assert_value!(c, "SemVer pre", c.prop(&sem, "PreReleaseLabel"), "beta.1");
    assert_value!(c, "SemVer build", c.prop(&sem, "BuildLabel"), "build5");
    assert_value!(
        c,
        "SemVer text",
        c.call(&sem, "ToString", &[]),
        "1.2.3-beta.1+build5"
    );
    let release = must(c.new_object(
        "System.Management.Automation.SemanticVersion",
        &[s("1.2.3")],
    ));
    assert_value!(
        c,
        "SemVer precedence",
        c.call(&sem, "CompareTo", &[release]),
        "-1"
    );
}

#[test]
pub(super) fn uris() {
    let mut c = ctx();
    let u = must(c.new_object("System.Uri", &[s("https://example.com:8080/a/b?x=1#f")]));
    assert_value!(c, "Scheme", c.prop(&u, "Scheme"), "https");
    assert_value!(c, "Host", c.prop(&u, "Host"), "example.com");
    assert_value!(c, "Port", c.prop(&u, "Port"), "8080");
    assert_value!(c, "AbsolutePath", c.prop(&u, "AbsolutePath"), "/a/b");
    assert_value!(c, "Query", c.prop(&u, "Query"), "?x=1");
    assert_value!(c, "Fragment", c.prop(&u, "Fragment"), "#f");
    assert_value!(c, "PathAndQuery", c.prop(&u, "PathAndQuery"), "/a/b?x=1");
    assert_value!(c, "Authority", c.prop(&u, "Authority"), "example.com:8080");
    assert_value!(
        c,
        "AbsoluteUri",
        c.prop(&u, "AbsoluteUri"),
        "https://example.com:8080/a/b?x=1#f"
    );
    assert_value!(c, "Segments", c.prop(&u, "Segments"), "[/,a/,b]");
    let plain = must(c.new_object("System.Uri", &[s("http://example.com")]));
    assert_value!(
        c,
        "root path",
        c.prop(&plain, "AbsoluteUri"),
        "http://example.com/"
    );
    assert_value!(c, "default port", c.prop(&plain, "Port"), "80");
    assert_value!(c, "IsDefaultPort", c.prop(&plain, "IsDefaultPort"), "True");
    let relative_kind = en(&mut c, "System.UriKind", "Relative");
    let rel = must(c.new_object("System.Uri", &[s("/x/y"), relative_kind]));
    assert_value!(c, "IsAbsoluteUri", c.prop(&rel, "IsAbsoluteUri"), "False");
    assert_error!(
        "invalid",
        c.new_object("System.Uri", &[s("not a uri")]),
        "UriFormatException"
    );
    let base = must(c.new_object("System.Uri", &[s("http://h/a/b/")]));
    let joined = must(c.new_object("System.Uri", &[base, s("../c")]));
    assert_value!(
        c,
        "relative resolution",
        c.prop(&joined, "AbsoluteUri"),
        "http://h/a/c"
    );
    assert_value!(
        c,
        "EscapeDataString",
        c.static_call("System.Uri", "EscapeDataString", &[s("a b&c/d")]),
        "a%20b%26c%2Fd"
    );
    assert_value!(
        c,
        "EscapeDataString utf8",
        c.static_call("System.Uri", "EscapeDataString", &[s("\u{e9}")]),
        "%C3%A9"
    );
    assert_value!(
        c,
        "UnescapeDataString",
        c.static_call("System.Uri", "UnescapeDataString", &[s("a%20b")]),
        "a b"
    );
    let absolute = en(&mut c, "System.UriKind", "Absolute");
    assert_value!(
        c,
        "IsWellFormedUriString",
        c.static_call(
            "System.Uri",
            "IsWellFormedUriString",
            &[s("http://a.b"), absolute.clone()]
        ),
        "True"
    );
    assert_value!(
        c,
        "IsWellFormedUriString space",
        c.static_call(
            "System.Uri",
            "IsWellFormedUriString",
            &[s("http://a b"), absolute.clone()]
        ),
        "False"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryCreate invalid",
        c.static_call("System.Uri", "TryCreate", &[s("not a uri"), absolute, r]),
        "False"
    );
    assert_value!(
        c,
        "scheme constant",
        c.static_get("System.Uri", "UriSchemeHttps"),
        "https"
    );
    let builder = must(c.new_object(
        "System.UriBuilder",
        &[s("https"), s("example.com"), i(443), s("/x")],
    ));
    assert_value!(
        c,
        "builder default port",
        c.call(&builder, "ToString", &[]),
        "https://example.com/x"
    );
    let builder = must(c.new_object("System.UriBuilder", &[s("http://h/p")]));
    assert_value!(c, "builder path", c.prop(&builder, "Path"), "/p");
    if let Value::Instance(instance) = &builder {
        must(
            instance
                .set_property("Query", s("a=1"), &mut c)
                .map(|_| Value::Null),
        );
        must(
            instance
                .set_property("Port", i(8080), &mut c)
                .map(|_| Value::Null),
        );
    }
    assert_value!(
        c,
        "builder query",
        c.call(&builder, "ToString", &[]),
        "http://h:8080/p?a=1"
    );
    let built = must(c.prop(&builder, "Uri"));
    assert_value!(c, "builder Uri", c.prop(&built, "Host"), "h");
}

#[test]
pub(super) fn regular_expressions() {
    let mut c = ctx();
    let rx = "System.Text.RegularExpressions.Regex";
    assert_value!(
        c,
        "IsMatch",
        c.static_call(rx, "IsMatch", &[s("abc123"), s("\\d+")]),
        "True"
    );
    let m = must(c.static_call(rx, "Match", &[s("abc123"), s("\\d+")]));
    assert_value!(c, "Match Value", c.prop(&m, "Value"), "123");
    assert_value!(c, "Match Index", c.prop(&m, "Index"), "3");
    assert_value!(c, "Match Length", c.prop(&m, "Length"), "3");
    assert_value!(c, "Match Success", c.prop(&m, "Success"), "True");
    let none = must(c.static_call(rx, "Match", &[s("abc"), s("\\d+")]));
    assert_value!(c, "no match", c.prop(&none, "Success"), "False");
    let all = must(c.static_call(rx, "Matches", &[s("a1b22c333"), s("\\d+")]));
    assert_value!(c, "Matches count", c.prop(&all, "Count"), "3");
    assert_value!(
        c,
        "Matches values",
        {
            let first = idx(&mut c, &all, i(2)).unwrap();
            c.prop(&first, "Value")
        },
        "333"
    );
    assert_value!(
        c,
        "Replace",
        c.static_call(rx, "Replace", &[s("hello world"), s("o"), s("0")]),
        "hell0 w0rld"
    );
    assert_value!(
        c,
        "Replace groups",
        c.static_call(
            rx,
            "Replace",
            &[s("John Smith"), s("(\\w+) (\\w+)"), s("$2, $1")]
        ),
        "Smith, John"
    );
    assert_value!(
        c,
        "Replace braces",
        c.static_call(rx, "Replace", &[s("abc"), s("(b)"), s("[${1}]")]),
        "a[b]c"
    );
    assert_value!(
        c,
        "Replace whole",
        c.static_call(rx, "Replace", &[s("abc"), s("b"), s("[$0]")]),
        "a[b]c"
    );
    assert_value!(
        c,
        "Split",
        c.static_call(rx, "Split", &[s("a1b2c3"), s("\\d")]),
        "[a,b,c,]"
    );
    assert_value!(
        c,
        "Split captures",
        c.static_call(rx, "Split", &[s("a-b"), s("(-)")]),
        "[a,-,b]"
    );
    let named = must(c.static_call(
        rx,
        "Match",
        &[s("2024-01-15"), s("(?<y>\\d{4})-(?<m>\\d{2})")],
    ));
    let groups = must(c.prop(&named, "Groups"));
    assert_value!(
        c,
        "named group",
        {
            let g = idx(&mut c, &groups, s("y")).unwrap();
            c.prop(&g, "Value")
        },
        "2024"
    );
    assert_value!(
        c,
        "numbered group",
        {
            let g = idx(&mut c, &groups, i(2)).unwrap();
            c.prop(&g, "Value")
        },
        "01"
    );
    assert_value!(
        c,
        "group zero",
        {
            let g = idx(&mut c, &groups, i(0)).unwrap();
            c.prop(&g, "Value")
        },
        "2024-01"
    );
    assert_value!(c, "Groups count", c.prop(&groups, "Count"), "3");
    let ignore = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "IgnoreCase",
    );
    assert_value!(
        c,
        "IgnoreCase",
        c.static_call(rx, "IsMatch", &[s("ABC"), s("abc"), ignore]),
        "True"
    );
    assert_value!(
        c,
        "Escape",
        c.static_call(rx, "Escape", &[s("a.b*c")]),
        "a\\.b\\*c"
    );
    assert_value!(
        c,
        "Unescape",
        c.static_call(rx, "Unescape", &[s("a\\.b")]),
        "a.b"
    );
    assert_value!(
        c,
        "dollar before newline",
        c.static_call(rx, "IsMatch", &[s("abc\n"), s("c$")]),
        "True"
    );
    let multiline = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "Multiline",
    );
    let lines = must(c.static_call(rx, "Matches", &[s("a\nb"), s("^\\w$"), multiline]));
    assert_value!(c, "Multiline", c.prop(&lines, "Count"), "2");
    assert_value!(
        c,
        "lookahead",
        c.static_call(rx, "Replace", &[s("foobar"), s("foo(?=bar)"), s("X")]),
        "Xbar"
    );
    assert_value!(
        c,
        "backreference",
        c.static_call(rx, "IsMatch", &[s("aa"), s("(\\w)\\1")]),
        "True"
    );
    let single = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "Singleline",
    );
    assert_value!(
        c,
        "Singleline",
        {
            let r = must(c.static_call(rx, "Match", &[s("a\nb"), s("a.b"), single]));
            c.prop(&r, "Success")
        },
        "True"
    );
    let explicit = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "ExplicitCapture",
    );
    let capture = must(c.static_call(rx, "Match", &[s("ab"), s("(a)(?<n>b)"), explicit]));
    let capture_groups = must(c.prop(&capture, "Groups"));
    assert_value!(c, "ExplicitCapture", c.prop(&capture_groups, "Count"), "2");
    let compiled = must(c.new_object(rx, &[s("b+")]));
    let found = must(c.call(&compiled, "Match", &[s("abbbc")]));
    assert_value!(c, "instance Match", c.prop(&found, "Length"), "3");
    let next = must(c.call(&found, "NextMatch", &[]));
    assert_value!(c, "NextMatch", c.prop(&next, "Success"), "False");
    let names_regex = must(c.new_object(rx, &[s("(a)(?<n>b)")]));
    assert_value!(
        c,
        "GetGroupNames",
        c.call(&names_regex, "GetGroupNames", &[]),
        "[0,1,n]"
    );
    assert_value!(
        c,
        "instance Replace",
        c.call(&compiled, "Replace", &[s("abbc"), s("-")]),
        "a-c"
    );
    let single_a = must(c.new_object(rx, &[s("a")]));
    assert_value!(
        c,
        "instance Replace count",
        c.call(&single_a, "Replace", &[s("aaa"), s("b"), i(2)]),
        "bba"
    );
    assert_value!(c, "ToString", c.call(&compiled, "ToString", &[]), "b+");
    assert_value!(c, "Match ToString", c.call(&found, "ToString", &[]), "bbb");
    assert_error!(
        "invalid pattern",
        c.new_object(rx, &[s("(")]),
        "ArgumentException"
    );
    let cast = must(c.convert_to(&s("a+"), "System.Text.RegularExpressions.Regex"));
    assert_value!(c, "cast", c.call(&cast, "IsMatch", &[s("caat")]), "True");
}

#[test]
pub(super) fn lists() {
    let mut c = ctx();
    let list_type = "System.Collections.Generic.List`1";
    let list = must(c.new_generic(list_type, &["System.Int32"], &[]));
    for n in [3, 1, 2] {
        must(c.call(&list, "Add", &[i(n)]));
    }
    assert_value!(c, "Count", c.prop(&list, "Count"), "3");
    assert_value!(
        c,
        "enumeration",
        Ok::<Value, RuntimeError>(list.clone()),
        "[3,1,2]"
    );
    assert_value!(c, "Contains", c.call(&list, "Contains", &[i(2)]), "True");
    assert_value!(
        c,
        "Contains missing",
        c.call(&list, "Contains", &[i(5)]),
        "False"
    );
    assert_value!(c, "IndexOf", c.call(&list, "IndexOf", &[i(2)]), "2");
    assert_value!(c, "indexer", idx(&mut c, &list, i(0)), "3");
    must(set_idx(&mut c, &list, i(0), i(7)));
    assert_value!(c, "indexer set", idx(&mut c, &list, i(0)), "7");
    assert_error!(
        "indexer range",
        idx(&mut c, &list, i(9)),
        "ArgumentOutOfRangeException"
    );
    must(c.call(&list, "Sort", &[]));
    assert_value!(
        c,
        "Sort",
        Ok::<Value, RuntimeError>(list.clone()),
        "[1,2,7]"
    );
    must(c.call(&list, "Reverse", &[]));
    assert_value!(
        c,
        "Reverse",
        Ok::<Value, RuntimeError>(list.clone()),
        "[7,2,1]"
    );
    must(c.call(&list, "Insert", &[i(1), i(9)]));
    assert_value!(
        c,
        "Insert",
        Ok::<Value, RuntimeError>(list.clone()),
        "[7,9,2,1]"
    );
    must(c.call(&list, "RemoveAt", &[i(0)]));
    assert_value!(
        c,
        "RemoveAt",
        Ok::<Value, RuntimeError>(list.clone()),
        "[9,2,1]"
    );
    assert_value!(c, "Remove", c.call(&list, "Remove", &[i(2)]), "True");
    assert_value!(
        c,
        "Remove missing",
        c.call(&list, "Remove", &[i(42)]),
        "False"
    );
    must(c.call(&list, "AddRange", &[ints(&[4, 5])]));
    assert_value!(
        c,
        "AddRange",
        Ok::<Value, RuntimeError>(list.clone()),
        "[9,1,4,5]"
    );
    assert_value!(
        c,
        "GetRange",
        c.call(&list, "GetRange", &[i(1), i(2)]),
        "[1,4]"
    );
    assert_value!(c, "ToArray", c.call(&list, "ToArray", &[]), "[9,1,4,5]");
    must(c.call(&list, "Clear", &[]));
    assert_value!(c, "Clear", c.prop(&list, "Count"), "0");
    let strings = must(c.new_generic(list_type, &["System.String"], &[]));
    must(c.call(&strings, "Add", &[i(5)]));
    assert_value!(c, "converted element", idx(&mut c, &strings, i(0)), "5");
    let from_array = must(c.new_generic(list_type, &["System.Int32"], &[ints(&[1, 2, 3])]));
    assert_value!(c, "ctor from array", c.prop(&from_array, "Count"), "3");
    let with_capacity = must(c.new_generic(list_type, &["System.Int32"], &[i(10)]));
    assert_value!(c, "ctor capacity", c.prop(&with_capacity, "Count"), "0");
    let found = must(c.call(&from_array, "BinarySearch", &[i(2)]));
    assert_eq!(c.text(&found), "1");
}

#[test]
pub(super) fn dictionaries_and_sets() {
    let mut c = ctx();
    let dict_type = "System.Collections.Generic.Dictionary`2";
    let dict = must(c.new_generic(dict_type, &["System.String", "System.Int32"], &[]));
    must(c.call(&dict, "Add", &[s("a"), i(1)]));
    assert_value!(
        c,
        "ContainsKey",
        c.call(&dict, "ContainsKey", &[s("a")]),
        "True"
    );
    assert_value!(
        c,
        "ContainsKey case",
        c.call(&dict, "ContainsKey", &[s("A")]),
        "False"
    );
    assert_value!(c, "indexer", idx(&mut c, &dict, s("a")), "1");
    must(set_idx(&mut c, &dict, s("b"), i(2)));
    assert_value!(c, "Count", c.prop(&dict, "Count"), "2");
    assert_value!(c, "Keys", c.prop(&dict, "Keys"), "[a,b]");
    assert_value!(c, "Values", c.prop(&dict, "Values"), "[1,2]");
    let (r, cell) = out();
    assert_value!(
        c,
        "TryGetValue",
        c.call(&dict, "TryGetValue", &[s("b"), r]),
        "True"
    );
    assert_eq!(show(&mut c, &cell.read().clone()), "2");
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryGetValue missing",
        c.call(&dict, "TryGetValue", &[s("z"), r]),
        "False"
    );
    assert_error!(
        "duplicate Add",
        c.call(&dict, "Add", &[s("a"), i(9)]),
        "ArgumentException"
    );
    assert_error!(
        "missing key",
        idx(&mut c, &dict, s("zzz")),
        "KeyNotFoundException"
    );
    assert_value!(c, "Remove", c.call(&dict, "Remove", &[s("a")]), "True");
    assert_value!(c, "Count after Remove", c.prop(&dict, "Count"), "1");
    let comparer = en(&mut c, "System.StringComparer", "OrdinalIgnoreCase");
    let folded = must(c.new_generic(dict_type, &["System.String", "System.Int32"], &[comparer]));
    must(c.call(&folded, "Add", &[s("Key"), i(1)]));
    assert_value!(
        c,
        "ignore case ContainsKey",
        c.call(&folded, "ContainsKey", &[s("KEY")]),
        "True"
    );

    let set_type = "System.Collections.Generic.HashSet`1";
    let set = must(c.new_generic(set_type, &["System.Int32"], &[]));
    assert_value!(c, "Add new", c.call(&set, "Add", &[i(1)]), "True");
    assert_value!(c, "Add duplicate", c.call(&set, "Add", &[i(1)]), "False");
    assert_value!(c, "set Count", c.prop(&set, "Count"), "1");
    must(c.call(&set, "UnionWith", &[ints(&[2, 3])]));
    assert_value!(c, "UnionWith", c.prop(&set, "Count"), "3");
    must(c.call(&set, "IntersectWith", &[ints(&[2, 3, 4])]));
    assert_value!(c, "IntersectWith", c.prop(&set, "Count"), "2");
    must(c.call(&set, "ExceptWith", &[ints(&[2])]));
    assert_value!(
        c,
        "ExceptWith",
        Ok::<Value, RuntimeError>(set.clone()),
        "[3]"
    );
    assert_value!(
        c,
        "SetEquals",
        c.call(&set, "SetEquals", &[ints(&[3])]),
        "True"
    );
    assert_value!(c, "set Contains", c.call(&set, "Contains", &[i(3)]), "True");
    let distinct = must(c.new_generic(set_type, &["System.Int32"], &[ints(&[1, 2, 2, 3])]));
    assert_value!(c, "ctor dedupes", c.prop(&distinct, "Count"), "3");
    assert_value!(
        c,
        "set Remove",
        c.call(&distinct, "Remove", &[i(1)]),
        "True"
    );
}

#[test]
pub(super) fn queues_stacks_and_others() {
    let mut c = ctx();
    let queue = must(c.new_generic("System.Collections.Generic.Queue`1", &["System.Int32"], &[]));
    for n in [1, 2, 3] {
        must(c.call(&queue, "Enqueue", &[i(n)]));
    }
    assert_value!(c, "Dequeue", c.call(&queue, "Dequeue", &[]), "1");
    assert_value!(c, "Peek", c.call(&queue, "Peek", &[]), "2");
    assert_value!(c, "queue Count", c.prop(&queue, "Count"), "2");
    must(c.call(&queue, "Clear", &[]));
    assert_error!(
        "Dequeue empty",
        c.call(&queue, "Dequeue", &[]),
        "InvalidOperationException"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryDequeue empty",
        c.call(&queue, "TryDequeue", &[r]),
        "False"
    );

    let stack = must(c.new_generic("System.Collections.Generic.Stack`1", &["System.Int32"], &[]));
    for n in [1, 2, 3] {
        must(c.call(&stack, "Push", &[i(n)]));
    }
    assert_value!(c, "Pop", c.call(&stack, "Pop", &[]), "3");
    assert_value!(c, "stack Peek", c.call(&stack, "Peek", &[]), "2");
    assert_value!(c, "stack ToArray", c.call(&stack, "ToArray", &[]), "[2,1]");
    assert_value!(
        c,
        "stack enumeration",
        Ok::<Value, RuntimeError>(stack.clone()),
        "[2,1]"
    );

    let arraylist = must(c.new_object("System.Collections.ArrayList", &[]));
    assert_value!(
        c,
        "ArrayList Add index",
        c.call(&arraylist, "Add", &[s("x")]),
        "0"
    );
    assert_value!(
        c,
        "ArrayList Add second",
        c.call(&arraylist, "Add", &[s("y")]),
        "1"
    );
    assert_value!(
        c,
        "ArrayList Contains",
        c.call(&arraylist, "Contains", &[s("y")]),
        "True"
    );
    assert_value!(c, "ArrayList Count", c.prop(&arraylist, "Count"), "2");
    let unsorted = must(c.new_object("System.Collections.ArrayList", &[ints(&[3, 1, 2])]));
    must(c.call(&unsorted, "Sort", &[]));
    assert_value!(
        c,
        "ArrayList Sort",
        Ok::<Value, RuntimeError>(unsorted),
        "[1,2,3]"
    );

    let table = must(c.new_object("System.Collections.Hashtable", &[]));
    must(c.call(&table, "Add", &[s("a"), i(1)]));
    // `[Hashtable]::new()` compares keys with case, unlike `@{}`.
    assert_value!(
        c,
        "Hashtable ContainsKey with case",
        c.call(&table, "ContainsKey", &[s("A")]),
        "False"
    );
    assert_value!(c, "Hashtable Count", c.prop(&table, "Count"), "1");
    assert_error!(
        "Hashtable duplicate",
        c.call(&table, "Add", &[s("a"), i(2)]),
        "ArgumentException"
    );
    must(c.call(&table, "Remove", &[s("a")]));
    assert_value!(c, "Hashtable Remove", c.prop(&table, "Count"), "0");

    let ordered = must(c.new_object("System.Collections.Specialized.OrderedDictionary", &[]));
    must(c.call(&ordered, "Add", &[s("b"), i(2)]));
    must(c.call(&ordered, "Insert", &[i(0), s("a"), i(1)]));
    assert_value!(
        c,
        "OrderedDictionary Keys",
        c.prop(&ordered, "Keys"),
        "[a,b]"
    );

    let sorted = must(c.new_generic(
        "System.Collections.Generic.SortedDictionary`2",
        &["System.String", "System.Int32"],
        &[],
    ));
    for (k, v) in [("b", 2), ("a", 1), ("c", 3)] {
        must(c.call(&sorted, "Add", &[s(k), i(v)]));
    }
    assert_value!(
        c,
        "SortedDictionary Keys",
        c.prop(&sorted, "Keys"),
        "[a,b,c]"
    );
    let sorted_list = must(c.new_object("System.Collections.SortedList", &[]));
    must(c.call(&sorted_list, "Add", &[s("z"), i(1)]));
    must(c.call(&sorted_list, "Add", &[s("m"), i(2)]));
    assert_value!(c, "SortedList Keys", c.prop(&sorted_list, "Keys"), "[m,z]");

    let linked = must(c.new_generic(
        "System.Collections.Generic.LinkedList`1",
        &["System.Int32"],
        &[],
    ));
    must(c.call(&linked, "AddLast", &[i(1)]));
    must(c.call(&linked, "AddFirst", &[i(0)]));
    assert_value!(
        c,
        "LinkedList",
        Ok::<Value, RuntimeError>(linked.clone()),
        "[0,1]"
    );
    must(c.call(&linked, "RemoveFirst", &[]));
    assert_value!(c, "LinkedList RemoveFirst", c.prop(&linked, "Count"), "1");

    let pair = must(c.new_generic(
        "System.Collections.Generic.KeyValuePair`2",
        &["System.String", "System.Int32"],
        &[s("a"), i(1)],
    ));
    assert_value!(c, "KeyValuePair Key", c.prop(&pair, "Key"), "a");
    assert_value!(c, "KeyValuePair Value", c.prop(&pair, "Value"), "1");
    let collection = must(c.new_generic(
        "System.Collections.ObjectModel.Collection`1",
        &["System.Int32"],
        &[],
    ));
    must(c.call(&collection, "Add", &[i(1)]));
    assert_value!(c, "Collection Count", c.prop(&collection, "Count"), "1");
}

#[cfg(unix)]
#[test]
pub(super) fn path_functions() {
    let mut c = ctx();
    let p = "System.IO.Path";
    assert_value!(
        c,
        "Combine",
        c.static_call(p, "Combine", &[s("a"), s("b")]),
        "a/b"
    );
    assert_value!(
        c,
        "Combine rooted",
        c.static_call(p, "Combine", &[s("/a"), s("/b")]),
        "/b"
    );
    assert_value!(
        c,
        "Combine three",
        c.static_call(p, "Combine", &[s("a"), s("b"), s("c")]),
        "a/b/c"
    );
    assert_value!(
        c,
        "GetFileName",
        c.static_call(p, "GetFileName", &[s("/a/b.txt")]),
        "b.txt"
    );
    assert_value!(
        c,
        "GetExtension",
        c.static_call(p, "GetExtension", &[s("/a/b.txt")]),
        ".txt"
    );
    assert_value!(
        c,
        "GetFileNameWithoutExtension",
        c.static_call(p, "GetFileNameWithoutExtension", &[s("/a/b.txt")]),
        "b"
    );
    assert_value!(
        c,
        "GetDirectoryName",
        c.static_call(p, "GetDirectoryName", &[s("/a/b.txt")]),
        "/a"
    );
    assert_value!(
        c,
        "GetDirectoryName root",
        c.static_call(p, "GetDirectoryName", &[s("/")]),
        "$null"
    );
    assert_value!(
        c,
        "IsPathRooted",
        c.static_call(p, "IsPathRooted", &[s("/a")]),
        "True"
    );
    assert_value!(
        c,
        "IsPathRooted relative",
        c.static_call(p, "IsPathRooted", &[s("a")]),
        "False"
    );
    assert_value!(
        c,
        "ChangeExtension",
        c.static_call(p, "ChangeExtension", &[s("a.txt"), s(".md")]),
        "a.md"
    );
    assert_value!(
        c,
        "HasExtension",
        c.static_call(p, "HasExtension", &[s("a.txt")]),
        "True"
    );
    assert_value!(
        c,
        "GetRelativePath",
        c.static_call(p, "GetRelativePath", &[s("/a/b"), s("/a/c/d")]),
        "../c/d"
    );
    assert_value!(
        c,
        "DirectorySeparatorChar",
        c.static_get(p, "DirectorySeparatorChar"),
        "/"
    );
    assert_value!(
        c,
        "TrimEndingDirectorySeparator",
        c.static_call(p, "TrimEndingDirectorySeparator", &[s("/a/b/")]),
        "/a/b"
    );
    assert_value!(
        c,
        "Join",
        c.static_call(p, "Join", &[s("a"), s("b")]),
        "a/b"
    );
    assert_value!(
        c,
        "GetFullPath absolute",
        c.static_call(p, "GetFullPath", &[s("/a/../b")]),
        "/b"
    );
    // The process directory may end with a separator, as `TMPDIR` on macOS.
    let dir = c.process_directory_text();
    let full = must(c.static_call(p, "GetFullPath", &[s("x")]));
    assert_eq!(c.text(&full), format!("{}/x", dir.trim_end_matches('/')));
    let temp = must(c.static_call(p, "GetTempPath", &[]));
    assert!(c.text(&temp).ends_with('/'));
    let random = must(c.static_call(p, "GetRandomFileName", &[]));
    assert_eq!(c.text(&random).len(), 12);
}

pub(super) trait DirectoryText {
    fn process_directory_text(&self) -> String;
}

impl DirectoryText for TestContext {
    fn process_directory_text(&self) -> String {
        use nurt_ps_runtime::context::CallContext;
        self.process_directory().to_string_lossy().into_owned()
    }
}

#[cfg(unix)]
#[test]
pub(super) fn file_and_directory_operations() {
    let temp = tempfile::tempdir().unwrap();
    let mut c = ctx();
    c.set_dir(temp.path().to_path_buf());
    let f = "System.IO.File";
    let dir = "System.IO.Directory";
    must(c.static_call(f, "WriteAllText", &[s("a.txt"), s("hello")]));
    assert_value!(
        c,
        "ReadAllText",
        c.static_call(f, "ReadAllText", &[s("a.txt")]),
        "hello"
    );
    assert_value!(
        c,
        "Exists",
        c.static_call(f, "Exists", &[s("a.txt")]),
        "True"
    );
    assert_value!(
        c,
        "Exists missing",
        c.static_call(f, "Exists", &[s("nope.txt")]),
        "False"
    );
    assert_error!(
        "ReadAllText missing",
        c.static_call(f, "ReadAllText", &[s("nope.txt")]),
        "FileNotFoundException"
    );
    must(c.static_call(f, "WriteAllText", &[s("b.txt"), s("x\ny\r\nz")]));
    assert_value!(
        c,
        "ReadAllLines",
        c.static_call(f, "ReadAllLines", &[s("b.txt")]),
        "[x,y,z]"
    );
    must(c.static_call(f, "WriteAllLines", &[s("c.txt"), arr(vec![s("p"), s("q")])]));
    assert_value!(
        c,
        "WriteAllLines",
        c.static_call(f, "ReadAllText", &[s("c.txt")]),
        "p\nq\n"
    );
    must(c.static_call(f, "AppendAllText", &[s("a.txt"), s(" world")]));
    assert_value!(
        c,
        "AppendAllText",
        c.static_call(f, "ReadAllText", &[s("a.txt")]),
        "hello world"
    );
    assert_value!(
        c,
        "ReadAllBytes",
        {
            let data = must(c.static_call(f, "ReadAllBytes", &[s("a.txt")]));
            c.prop(&data, "Length")
        },
        "11"
    );
    must(c.static_call(f, "WriteAllBytes", &[s("raw.bin"), bytes(&[1, 2, 255])]));
    assert_value!(
        c,
        "WriteAllBytes",
        c.static_call(f, "ReadAllBytes", &[s("raw.bin")]),
        "[1,2,255]"
    );
    must(c.static_call(f, "Copy", &[s("a.txt"), s("copy.txt")]));
    assert_value!(
        c,
        "Copy",
        c.static_call(f, "Exists", &[s("copy.txt")]),
        "True"
    );
    assert_error!(
        "Copy over existing",
        c.static_call(f, "Copy", &[s("a.txt"), s("copy.txt")]),
        "IOException"
    );
    must(c.static_call(f, "Copy", &[s("a.txt"), s("copy.txt"), b(true)]));
    must(c.static_call(f, "Move", &[s("copy.txt"), s("moved.txt")]));
    assert_value!(
        c,
        "Move source",
        c.static_call(f, "Exists", &[s("copy.txt")]),
        "False"
    );
    assert_value!(
        c,
        "Move target",
        c.static_call(f, "Exists", &[s("moved.txt")]),
        "True"
    );
    must(c.static_call(f, "Delete", &[s("moved.txt")]));
    assert_value!(
        c,
        "Delete",
        c.static_call(f, "Exists", &[s("moved.txt")]),
        "False"
    );
    must(c.static_call(f, "Delete", &[s("never-existed.txt")]));
    let bom = utf8(&mut c);
    must(c.static_call(f, "WriteAllText", &[s("bom.txt"), s("x"), bom]));
    assert_value!(
        c,
        "BOM bytes",
        c.static_call(f, "ReadAllBytes", &[s("bom.txt")]),
        "[239,187,191,120]"
    );
    assert_value!(
        c,
        "BOM stripped",
        c.static_call(f, "ReadAllText", &[s("bom.txt")]),
        "x"
    );
    assert_value!(
        c,
        "Directory missing",
        c.static_call(dir, "Exists", &[s("sub")]),
        "False"
    );
    let created = must(c.static_call(dir, "CreateDirectory", &[s("sub")]));
    assert_value!(c, "CreateDirectory", c.prop(&created, "Name"), "sub");
    assert_value!(
        c,
        "Directory exists",
        c.static_call(dir, "Exists", &[s("sub")]),
        "True"
    );
    must(c.static_call(f, "WriteAllText", &[s("sub/x.log"), s("1")]));
    must(c.static_call(f, "WriteAllText", &[s("sub/y.txt"), s("2")]));
    assert_value!(
        c,
        "GetFiles pattern",
        c.static_call(dir, "GetFiles", &[s("sub"), s("*.log")]),
        "[sub/x.log]"
    );
    assert_value!(
        c,
        "GetFiles all",
        c.static_call(dir, "GetFiles", &[s("sub")]),
        "[sub/x.log,sub/y.txt]"
    );
    let all_dirs = en(&mut c, "System.IO.SearchOption", "AllDirectories");
    must(c.static_call(dir, "CreateDirectory", &[s("sub/deep")]));
    must(c.static_call(f, "WriteAllText", &[s("sub/deep/z.txt"), s("3")]));
    assert_value!(
        c,
        "GetFiles recursive",
        {
            let r = must(c.static_call(dir, "GetFiles", &[s("sub"), s("*.txt"), all_dirs]));
            c.prop(&r, "Length")
        },
        "2"
    );
    assert_value!(
        c,
        "GetDirectories",
        c.static_call(dir, "GetDirectories", &[s("sub")]),
        "[sub/deep]"
    );
    assert_error!(
        "Delete non-empty",
        c.static_call(dir, "Delete", &[s("sub")]),
        "IOException"
    );
    must(c.static_call(dir, "Delete", &[s("sub"), b(true)]));
    assert_value!(
        c,
        "Delete recursive",
        c.static_call(dir, "Exists", &[s("sub")]),
        "False"
    );

    let info = must(c.new_object("System.IO.FileInfo", &[s("a.txt")]));
    assert_value!(c, "FileInfo Name", c.prop(&info, "Name"), "a.txt");
    assert_value!(c, "FileInfo Extension", c.prop(&info, "Extension"), ".txt");
    assert_value!(c, "FileInfo Exists", c.prop(&info, "Exists"), "True");
    assert_value!(c, "FileInfo Length", c.prop(&info, "Length"), "11");
    assert_value!(
        c,
        "FileInfo ToString",
        c.call(&info, "ToString", &[]),
        "a.txt"
    );
    let full = must(c.prop(&info, "FullName"));
    assert_eq!(
        c.text(&full),
        format!("{}/a.txt", temp.path().to_string_lossy())
    );
    let parent = must(c.prop(&info, "DirectoryName"));
    assert_eq!(c.text(&parent), temp.path().to_string_lossy());
    let written = must(c.prop(&info, "LastWriteTimeUtc"));
    let year = must(c.prop(&written, "Year"));
    assert!(c.text(&year).parse::<i32>().unwrap() >= 2024);
    let missing = must(c.new_object("System.IO.FileInfo", &[s("ghost.txt")]));
    assert_value!(c, "FileInfo missing", c.prop(&missing, "Exists"), "False");
    assert_error!(
        "FileInfo missing Length",
        c.prop(&missing, "Length"),
        "FileNotFoundException"
    );
    let dir_info = must(c.new_object("System.IO.DirectoryInfo", &[s(".")]));
    assert_value!(
        c,
        "DirectoryInfo Exists",
        c.prop(&dir_info, "Exists"),
        "True"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
