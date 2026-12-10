// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::tests::types::streams_strings_and_arrays
// Responsibility:   Tests of the types for streams, console, string builders, secure strings, enumerations, arrays, cultures and providers.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn streams_and_readers() {
    let temp = tempfile::tempdir().unwrap();
    let mut c = ctx();
    c.set_dir(temp.path().to_path_buf());
    let ms = must(c.new_object("System.IO.MemoryStream", &[]));
    must(c.call(&ms, "Write", &[bytes(&[1, 2, 3]), i(0), i(3)]));
    assert_value!(c, "MemoryStream Length", c.prop(&ms, "Length"), "3");
    assert_value!(c, "MemoryStream Position", c.prop(&ms, "Position"), "3");
    let begin = en(&mut c, "System.IO.SeekOrigin", "Begin");
    assert_value!(c, "Seek", c.call(&ms, "Seek", &[l(0), begin.clone()]), "0");
    assert_value!(c, "ReadByte", c.call(&ms, "ReadByte", &[]), "1");
    let buffer = bytes(&[0, 0, 0]);
    assert_value!(
        c,
        "Read",
        c.call(&ms, "Read", &[buffer.clone(), i(0), i(3)]),
        "2"
    );
    assert_eq!(show(&mut c, &buffer), "[2,3,0]");
    assert_value!(c, "ToArray", c.call(&ms, "ToArray", &[]), "[1,2,3]");
    assert_value!(c, "CanSeek", c.prop(&ms, "CanSeek"), "True");
    must(c.call(&ms, "SetLength", &[l(1)]));
    assert_value!(c, "SetLength", c.prop(&ms, "Length"), "1");

    let reader = must(c.new_object("System.IO.StringReader", &[s("a\nb\r\nc")]));
    assert_value!(c, "ReadLine 1", c.call(&reader, "ReadLine", &[]), "a");
    assert_value!(c, "ReadLine 2", c.call(&reader, "ReadLine", &[]), "b");
    assert_value!(c, "Peek", c.call(&reader, "Peek", &[]), "99");
    assert_value!(c, "ReadToEnd", c.call(&reader, "ReadToEnd", &[]), "c");
    assert_value!(c, "ReadLine end", c.call(&reader, "ReadLine", &[]), "$null");
    assert_value!(c, "Peek end", c.call(&reader, "Peek", &[]), "-1");

    let writer = must(c.new_object("System.IO.StringWriter", &[]));
    must(c.call(&writer, "WriteLine", &[s("a")]));
    must(c.call(&writer, "Write", &[s("b")]));
    assert_value!(
        c,
        "StringWriter",
        c.call(&writer, "ToString", &[]),
        &format!("a{NL}b")
    );
    must(c.call(&writer, "WriteLine", &[s("{0}-{1}"), i(1), i(2)]));
    assert_value!(
        c,
        "StringWriter format",
        c.call(&writer, "ToString", &[]),
        &format!("a{NL}b1-2{NL}")
    );

    let file_writer = must(c.new_object("System.IO.StreamWriter", &[s("w.txt")]));
    must(c.call(&file_writer, "WriteLine", &[s("hi")]));
    must(c.call(&file_writer, "Close", &[]));
    assert_value!(
        c,
        "StreamWriter content",
        c.static_call("System.IO.File", "ReadAllText", &[s("w.txt")]),
        &format!("hi{NL}")
    );
    let file_reader = must(c.new_object("System.IO.StreamReader", &[s("w.txt")]));
    assert_value!(
        c,
        "StreamReader line",
        c.call(&file_reader, "ReadLine", &[]),
        "hi"
    );
    assert_value!(
        c,
        "EndOfStream",
        c.prop(&file_reader, "EndOfStream"),
        "True"
    );
    must(c.call(&file_reader, "Close", &[]));

    let create = en(&mut c, "System.IO.FileMode", "Create");
    let stream = must(c.new_object("System.IO.FileStream", &[s("f.bin"), create]));
    must(c.call(&stream, "WriteByte", &[i(1)]));
    must(c.call(&stream, "Write", &[bytes(&[2, 3]), i(0), i(2)]));
    must(c.call(&stream, "Close", &[]));
    assert_value!(
        c,
        "FileStream bytes",
        c.static_call("System.IO.File", "ReadAllBytes", &[s("f.bin")]),
        "[1,2,3]"
    );
    let reopened = must(c.static_call("System.IO.File", "OpenRead", &[s("f.bin")]));
    assert_value!(
        c,
        "OpenRead ReadByte",
        c.call(&reopened, "ReadByte", &[]),
        "1"
    );
    assert_value!(c, "OpenRead Length", c.prop(&reopened, "Length"), "3");

    let backing = must(c.new_object("System.IO.MemoryStream", &[]));
    let binary = must(c.new_object("System.IO.BinaryWriter", std::slice::from_ref(&backing)));
    must(c.call(&binary, "Write", &[i(258)]));
    must(c.call(&binary, "Write", &[s("hi")]));
    assert_value!(
        c,
        "BinaryWriter",
        c.call(&backing, "ToArray", &[]),
        "[2,1,0,0,2,104,105]"
    );
    must(c.call(&backing, "Seek", &[l(0), begin]));
    let binary_reader = must(c.new_object("System.IO.BinaryReader", &[backing]));
    assert_value!(
        c,
        "BinaryReader int",
        c.call(&binary_reader, "ReadInt32", &[]),
        "258"
    );
    assert_value!(
        c,
        "BinaryReader string",
        c.call(&binary_reader, "ReadString", &[]),
        "hi"
    );
    assert_error!(
        "BinaryReader end",
        c.call(&binary_reader, "ReadByte", &[]),
        "EndOfStreamException"
    );
}

/// The variables of the test context (`HOME`, `USER`) are those of a Unix
/// account, and the paths of the special folders and the platform follow
/// them; on Windows the line terminator is checked by
/// `the_line_terminator_of_windows_is_crlf`.
#[cfg(unix)]
#[test]
pub(super) fn environment_and_console() {
    let mut c = ctx();
    let env = "System.Environment";
    assert_value!(c, "NewLine", c.static_get(env, "NewLine"), "\n");
    assert_value!(
        c,
        "GetEnvironmentVariable",
        c.static_call(env, "GetEnvironmentVariable", &[s("HOME")]),
        "/home/user"
    );
    must(c.static_call(env, "SetEnvironmentVariable", &[s("NURT_TEST"), s("1")]));
    assert_value!(
        c,
        "Set and Get",
        c.static_call(env, "GetEnvironmentVariable", &[s("NURT_TEST")]),
        "1"
    );
    must(c.static_call(
        env,
        "SetEnvironmentVariable",
        &[s("NURT_TEST"), Value::Null],
    ));
    assert_value!(
        c,
        "Removed",
        c.static_call(env, "GetEnvironmentVariable", &[s("NURT_TEST")]),
        "$null"
    );
    assert_value!(
        c,
        "Missing",
        c.static_call(env, "GetEnvironmentVariable", &[s("NURT_MISSING")]),
        "$null"
    );
    assert_value!(
        c,
        "ExpandEnvironmentVariables",
        c.static_call(env, "ExpandEnvironmentVariables", &[s("%USER%!")]),
        "user!"
    );
    let cores = must(c.static_get(env, "ProcessorCount"));
    assert!(c.text(&cores).parse::<i32>().unwrap() > 0);
    assert_value!(
        c,
        "Is64BitOperatingSystem",
        c.static_get(env, "Is64BitOperatingSystem"),
        "True"
    );
    let home = en(&mut c, "System.Environment+SpecialFolder", "UserProfile");
    assert_value!(
        c,
        "GetFolderPath",
        c.static_call(env, "GetFolderPath", &[home]),
        "/home/user"
    );
    let app = en(
        &mut c,
        "System.Environment+SpecialFolder",
        "ApplicationData",
    );
    assert_value!(
        c,
        "ApplicationData",
        c.static_call(env, "GetFolderPath", &[app]),
        "/home/user/.config"
    );
    let name = must(c.static_get(env, "MachineName"));
    assert!(!c.text(&name).is_empty());
    let table = must(c.static_call(env, "GetEnvironmentVariables", &[]));
    if let Value::Hashtable(t) = &table {
        assert!(t.len() >= 3);
    } else {
        panic!("expected a hashtable");
    }
    let platform = must(c.static_get(env, "OSVersion"));
    assert_value!(
        c,
        "OSVersion platform",
        c.prop(&platform, "Platform"),
        "Unix"
    );

    let console = "System.Console";
    must(c.static_call(console, "WriteLine", &[s("x")]));
    assert_eq!(c.host.output, "x\n");
    must(c.static_call(console, "Write", &[s("a")]));
    must(c.static_call(console, "Write", &[s("b")]));
    assert_eq!(c.host.output, "x\nab");
    must(c.static_call(console, "WriteLine", &[]));
    must(c.static_call(console, "WriteLine", &[s("{0}-{1}"), i(1), i(2)]));
    assert_eq!(c.host.output, "x\nab\n1-2\n");
    c.host.input.push("typed".to_owned());
    assert_value!(
        c,
        "ReadLine",
        c.static_call(console, "ReadLine", &[]),
        "typed"
    );
    assert_value!(
        c,
        "ReadLine end",
        c.static_call(console, "ReadLine", &[]),
        "$null"
    );
    let red = en(&mut c, "System.ConsoleColor", "Red");
    assert_value!(
        c,
        "ConsoleColor",
        Ok::<Value, RuntimeError>(red.clone()),
        "Red"
    );
    let console_type = must(c.ty(console).map(Value::Type));
    if let Value::Type(ty) = &console_type {
        ty.set_static("ForegroundColor", red, &mut c).ok();
    }
    assert_value!(
        c,
        "ForegroundColor",
        c.static_get(console, "ForegroundColor"),
        "Red"
    );
    must(c.static_call(console, "ResetColor", &[]));
    assert_value!(
        c,
        "ResetColor",
        c.static_get(console, "ForegroundColor"),
        "Gray"
    );
}

#[cfg(windows)]
#[test]
pub(super) fn the_line_terminator_of_windows_is_crlf() {
    let mut c = ctx();
    assert_value!(
        c,
        "NewLine",
        c.static_get("System.Environment", "NewLine"),
        "\r\n"
    );
    must(c.static_call("System.Console", "WriteLine", &[s("x")]));
    assert_eq!(c.host.output, "x\r\n");
}

#[test]
pub(super) fn string_builders() {
    let mut c = ctx();
    let sb = must(c.new_object("System.Text.StringBuilder", &[]));
    let first = must(c.call(&sb, "Append", &[s("a")]));
    must(c.call(&first, "Append", &[s("b")]));
    assert_value!(c, "chained Append", c.call(&sb, "ToString", &[]), "ab");
    assert_value!(c, "Length", c.prop(&sb, "Length"), "2");
    must(c.call(&sb, "AppendLine", &[s("x")]));
    assert_value!(
        c,
        "AppendLine",
        c.call(&sb, "ToString", &[]),
        &format!("abx{NL}")
    );
    must(c.call(&sb, "Insert", &[i(0), s("Z")]));
    assert_value!(
        c,
        "Insert",
        c.call(&sb, "ToString", &[]),
        &format!("Zabx{NL}")
    );
    must(c.call(&sb, "Remove", &[i(0), i(1)]));
    assert_value!(
        c,
        "Remove",
        c.call(&sb, "ToString", &[]),
        &format!("abx{NL}")
    );
    must(c.call(&sb, "Replace", &[s("a"), s("A")]));
    assert_value!(
        c,
        "Replace",
        c.call(&sb, "ToString", &[]),
        &format!("Abx{NL}")
    );
    must(c.call(&sb, "Clear", &[]));
    assert_value!(c, "Clear", c.prop(&sb, "Length"), "0");
    must(c.call(&sb, "Append", &[ch('c')]));
    must(c.call(&sb, "Append", &[i(5)]));
    must(c.call(&sb, "AppendFormat", &[s("{0}-{1}"), i(1), i(2)]));
    assert_value!(c, "Append kinds", c.call(&sb, "ToString", &[]), "c51-2");
    assert_value!(c, "indexer", idx(&mut c, &sb, i(0)), "c");
    must(set_idx(&mut c, &sb, i(0), ch('C')));
    assert_value!(
        c,
        "indexer set",
        c.call(&sb, "ToString", &[s_zero(), i(1)]),
        "C"
    );
    let seeded = must(c.new_object("System.Text.StringBuilder", &[s("seed")]));
    assert_value!(c, "seeded", c.call(&seeded, "ToString", &[]), "seed");
    must(c.call(&seeded, "Append", &[s("xyz"), i(1), i(2)]));
    assert_value!(
        c,
        "Append substring",
        c.call(&seeded, "ToString", &[]),
        "seedyz"
    );
    must(c.call(&seeded, "Append", &[ch('-'), i(3)]));
    assert_value!(
        c,
        "Append repeated",
        c.call(&seeded, "ToString", &[]),
        "seedyz---"
    );
    must(c.call(&seeded, "AppendJoin", &[s(","), ints(&[1, 2])]));
    assert_value!(
        c,
        "AppendJoin",
        c.call(&seeded, "ToString", &[]),
        "seedyz---1,2"
    );
}

pub(super) fn s_zero() -> Value {
    i(0)
}

#[test]
pub(super) fn secure_strings_credentials_and_wildcards() {
    let mut c = ctx();
    let secret = nurt_ps_bcl::new_secure_string("pw").unwrap();
    assert_value!(c, "SecureString Length", c.prop(&secret, "Length"), "2");
    assert_eq!(
        nurt_ps_bcl::secure_string_text(&secret),
        Some("pw".to_owned())
    );
    must(c.call(&secret, "AppendChar", &[ch('!')]));
    assert_eq!(
        nurt_ps_bcl::secure_string_text(&secret),
        Some("pw!".to_owned())
    );
    let copy = must(c.call(&secret, "Copy", &[]));
    must(c.call(&copy, "MakeReadOnly", &[]));
    assert_error!(
        "read-only",
        c.call(&copy, "AppendChar", &[ch('x')]),
        "InvalidOperationException"
    );
    assert_value!(c, "IsReadOnly", c.call(&copy, "IsReadOnly", &[]), "True");
    let cred = must(c.new_object(
        "System.Management.Automation.PSCredential",
        &[s("DOM\\u"), secret.clone()],
    ));
    assert_value!(c, "UserName", c.prop(&cred, "UserName"), "DOM\\u");
    let net = must(c.call(&cred, "GetNetworkCredential", &[]));
    assert_value!(c, "Password", c.prop(&net, "Password"), "pw!");
    assert_value!(c, "Domain", c.prop(&net, "Domain"), "DOM");
    assert_value!(
        c,
        "NetworkCredential UserName",
        c.prop(&net, "UserName"),
        "u"
    );
    assert_error!(
        "plain password",
        c.new_object(
            "System.Management.Automation.PSCredential",
            &[s("u"), s("p")]
        ),
        "MethodException"
    );

    let ignore = en(
        &mut c,
        "System.Management.Automation.WildcardOptions",
        "IgnoreCase",
    );
    let pattern = must(c.new_object(
        "System.Management.Automation.WildcardPattern",
        &[s("a*"), ignore],
    ));
    assert_value!(
        c,
        "wildcard ignore case",
        c.call(&pattern, "IsMatch", &[s("ABC")]),
        "True"
    );
    let strict = must(c.new_object("System.Management.Automation.WildcardPattern", &[s("a*")]));
    assert_value!(
        c,
        "wildcard case sensitive",
        c.call(&strict, "IsMatch", &[s("ABC")]),
        "False"
    );
    let single = must(c.new_object("System.Management.Automation.WildcardPattern", &[s("a?c")]));
    assert_value!(
        c,
        "wildcard question",
        c.call(&single, "IsMatch", &[s("abc")]),
        "True"
    );
    let class = must(c.new_object(
        "System.Management.Automation.WildcardPattern",
        &[s("[a-c]x")],
    ));
    assert_value!(
        c,
        "wildcard class",
        c.call(&class, "IsMatch", &[s("bx")]),
        "True"
    );
    let w = "System.Management.Automation.WildcardPattern";
    assert_value!(c, "Escape", c.static_call(w, "Escape", &[s("a*b")]), "a`*b");
    assert_value!(
        c,
        "ContainsWildcardCharacters",
        c.static_call(w, "ContainsWildcardCharacters", &[s("a*")]),
        "True"
    );
    assert_value!(
        c,
        "no wildcard",
        c.static_call(w, "ContainsWildcardCharacters", &[s("abc")]),
        "False"
    );
    assert_value!(
        c,
        "Unescape",
        c.static_call(w, "Unescape", &[s("a`*b")]),
        "a*b"
    );
}

#[test]
pub(super) fn enumerations() {
    let mut c = ctx();
    let friday = en(&mut c, "System.DayOfWeek", "Friday");
    assert_value!(
        c,
        "text",
        Ok::<Value, RuntimeError>(friday.clone()),
        "Friday"
    );
    if let Value::Enum(e) = &friday {
        assert_eq!(e.value, 5);
    } else {
        panic!("expected an enum");
    }
    let day_type = Value::Type(must(c.ty("System.DayOfWeek").map(Value::Type)).clone_type());
    assert_value!(
        c,
        "GetNames",
        c.static_call("System.Enum", "GetNames", std::slice::from_ref(&day_type)),
        "[Sunday,Monday,Tuesday,Wednesday,Thursday,Friday,Saturday]"
    );
    assert_value!(
        c,
        "Parse",
        c.static_call("System.Enum", "Parse", &[day_type.clone(), s("Monday")]),
        "Monday"
    );
    assert_error!(
        "Parse case",
        c.static_call("System.Enum", "Parse", &[day_type.clone(), s("monday")]),
        "ArgumentException"
    );
    assert_value!(
        c,
        "Parse ignore case",
        c.static_call(
            "System.Enum",
            "Parse",
            &[day_type.clone(), s("monday"), b(true)]
        ),
        "Monday"
    );
    assert_value!(
        c,
        "IsDefined name",
        c.static_call("System.Enum", "IsDefined", &[day_type.clone(), s("Friday")]),
        "True"
    );
    assert_value!(
        c,
        "IsDefined number",
        c.static_call("System.Enum", "IsDefined", &[day_type.clone(), i(9)]),
        "False"
    );
    assert_value!(
        c,
        "GetName",
        c.static_call("System.Enum", "GetName", &[day_type.clone(), i(3)]),
        "Wednesday"
    );
    let options_type = c
        .ty("System.Text.RegularExpressions.RegexOptions")
        .expect("RegexOptions");
    let both = Value::Enum(EnumValue {
        enum_type: options_type.clone(),
        value: 3,
    });
    let ignore = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "IgnoreCase",
    );
    assert_value!(c, "HasFlag", c.call(&both, "HasFlag", &[ignore]), "True");
    assert_value!(
        c,
        "flags text",
        c.call(&both, "ToString", &[]),
        "IgnoreCase, Multiline"
    );
    let ordinal = en(&mut c, "System.StringComparison", "Ordinal");
    if let Value::Enum(e) = &ordinal {
        assert_eq!(e.value, 4);
    }
    assert_value!(
        c,
        "enum parse text",
        c.static_call(
            "System.StringComparison",
            "Parse",
            &[s("OrdinalIgnoreCase")]
        ),
        "OrdinalIgnoreCase"
    );
}

#[test]
pub(super) fn arrays() {
    let mut c = ctx();
    let a = "System.Array";
    let items = ints(&[1, 2, 3]);
    must(c.static_call(a, "Reverse", std::slice::from_ref(&items)));
    assert_eq!(show(&mut c, &items), "[3,2,1]");
    assert_value!(
        c,
        "IndexOf",
        c.static_call(a, "IndexOf", &[items.clone(), i(2)]),
        "1"
    );
    let unsorted = ints(&[3, 1, 2]);
    must(c.static_call(a, "Sort", std::slice::from_ref(&unsorted)));
    assert_eq!(show(&mut c, &unsorted), "[1,2,3]");
    let target = ints(&[0, 0, 0]);
    must(c.static_call(a, "Copy", &[items.clone(), target.clone(), i(2)]));
    assert_eq!(show(&mut c, &target), "[3,2,0]");
    let (reference, cell) = out();
    *cell.write() = ints(&[1, 2]);
    must(c.static_call(a, "Resize", &[reference, i(4)]));
    let resized = cell.read().clone();
    assert_eq!(show(&mut c, &resized), "[1,2,$null,$null]");
    let cleared = ints(&[1, 2, 3]);
    must(c.static_call(a, "Clear", &[cleared.clone(), i(0), i(2)]));
    assert_eq!(show(&mut c, &cleared), "[$null,$null,3]");
    assert_value!(c, "Empty", c.static_call(a, "Empty", &[]), "[]");
    let int_type = Value::Type(must(c.ty("System.Int32").map(Value::Type)).clone_type());
    assert_value!(
        c,
        "CreateInstance",
        c.static_call(a, "CreateInstance", &[int_type, i(3)]),
        "[0,0,0]"
    );
    assert_value!(c, "Length", c.prop(&items, "Length"), "3");
    assert_value!(c, "GetValue", c.call(&items, "GetValue", &[i(1)]), "2");
    must(c.call(&items, "SetValue", &[i(9), i(0)]));
    assert_eq!(show(&mut c, &items), "[9,2,1]");
    let copy = must(c.call(&items, "Clone", &[]));
    must(c.call(&items, "SetValue", &[i(0), i(0)]));
    assert_eq!(show(&mut c, &copy), "[9,2,1]");
    assert_value!(c, "Contains", c.call(&items, "Contains", &[i(2)]), "True");
    assert_value!(
        c,
        "BinarySearch",
        c.static_call(a, "BinarySearch", &[ints(&[1, 3, 5]), i(3)]),
        "1"
    );
    assert_value!(c, "GetLength", c.call(&items, "GetLength", &[i(0)]), "3");
    must(c.static_call(a, "Fill", &[items.clone(), i(7)]));
    assert_eq!(show(&mut c, &items), "[7,7,7]");
}

#[test]
pub(super) fn enumerable_helpers() {
    let mut c = ctx();
    let q = "System.Linq.Enumerable";
    assert_value!(
        c,
        "Range",
        c.static_call(q, "Range", &[i(1), i(5)]),
        "[1,2,3,4,5]"
    );
    assert_value!(
        c,
        "Repeat",
        c.static_call(q, "Repeat", &[s("x"), i(3)]),
        "[x,x,x]"
    );
    assert_value!(c, "Sum", c.static_call(q, "Sum", &[ints(&[1, 2, 3])]), "6");
    assert_value!(
        c,
        "Sum doubles",
        c.static_call(q, "Sum", &[arr(vec![d(1.5), d(2.5)])]),
        "4"
    );
    assert_value!(c, "Max", c.static_call(q, "Max", &[ints(&[3, 9, 2])]), "9");
    assert_value!(c, "Min", c.static_call(q, "Min", &[ints(&[3, 9, 2])]), "2");
    assert_value!(
        c,
        "Count",
        c.static_call(q, "Count", &[ints(&[3, 9, 2])]),
        "3"
    );
    assert_value!(
        c,
        "Any empty",
        c.static_call(q, "Any", &[arr(vec![])]),
        "False"
    );
    assert_value!(c, "Any", c.static_call(q, "Any", &[ints(&[1])]), "True");
    assert_value!(
        c,
        "Reverse",
        c.static_call(q, "Reverse", &[ints(&[1, 2, 3])]),
        "[3,2,1]"
    );
    assert_value!(
        c,
        "Skip",
        c.static_call(q, "Skip", &[ints(&[1, 2, 3]), i(2)]),
        "[3]"
    );
    assert_value!(
        c,
        "Take",
        c.static_call(q, "Take", &[ints(&[1, 2, 3]), i(2)]),
        "[1,2]"
    );
    assert_value!(
        c,
        "Distinct",
        c.static_call(q, "Distinct", &[ints(&[1, 1, 2])]),
        "[1,2]"
    );
    assert_value!(
        c,
        "Order",
        c.static_call(q, "Order", &[ints(&[3, 1, 2])]),
        "[1,2,3]"
    );
    assert_value!(
        c,
        "OrderDescending",
        c.static_call(q, "OrderDescending", &[ints(&[3, 1, 2])]),
        "[3,2,1]"
    );
    assert_value!(c, "First", c.static_call(q, "First", &[ints(&[4, 5])]), "4");
    assert_value!(c, "Last", c.static_call(q, "Last", &[ints(&[4, 5])]), "5");
    assert_error!(
        "First empty",
        c.static_call(q, "First", &[arr(vec![])]),
        "InvalidOperationException"
    );
    assert_value!(
        c,
        "FirstOrDefault empty",
        c.static_call(q, "FirstOrDefault", &[arr(vec![])]),
        "$null"
    );
    let list = must(c.static_call(q, "ToList", &[ints(&[1, 2])]));
    assert_value!(c, "ToList Count", c.prop(&list, "Count"), "2");
    assert_value!(
        c,
        "Concat",
        c.static_call(q, "Concat", &[ints(&[1]), ints(&[2])]),
        "[1,2]"
    );
    assert_value!(
        c,
        "Contains",
        c.static_call(q, "Contains", &[ints(&[1, 2]), i(2)]),
        "True"
    );
    assert_value!(
        c,
        "Union",
        c.static_call(q, "Union", &[ints(&[1, 2]), ints(&[2, 3])]),
        "[1,2,3]"
    );
    assert_value!(
        c,
        "Intersect",
        c.static_call(q, "Intersect", &[ints(&[1, 2]), ints(&[2, 3])]),
        "[2]"
    );
    assert_value!(
        c,
        "Except",
        c.static_call(q, "Except", &[ints(&[1, 2]), ints(&[2, 3])]),
        "[1]"
    );
    assert_value!(
        c,
        "ElementAt",
        c.static_call(q, "ElementAt", &[ints(&[5, 6]), i(1)]),
        "6"
    );
    assert_value!(
        c,
        "Average",
        c.static_call(q, "Average", &[ints(&[1, 2, 3, 4])]),
        "2.5"
    );
    assert_value!(
        c,
        "SequenceEqual",
        c.static_call(q, "SequenceEqual", &[ints(&[1, 2]), ints(&[1, 2])]),
        "True"
    );
    assert_value!(
        c,
        "Chunk",
        c.static_call(q, "Chunk", &[ints(&[1, 2, 3]), i(2)]),
        "[[1,2],[3]]"
    );
    assert_value!(
        c,
        "Append",
        c.static_call(q, "Append", &[ints(&[1]), i(2)]),
        "[1,2]"
    );
    assert_value!(
        c,
        "Zip",
        c.static_call(q, "Zip", &[ints(&[1, 2]), ints(&[3, 4])]),
        "[[1,3],[2,4]]"
    );
}

#[test]
pub(super) fn bit_converter_and_random() {
    let mut c = ctx();
    let bc = "System.BitConverter";
    assert_value!(
        c,
        "GetBytes int",
        c.static_call(bc, "GetBytes", &[i(1)]),
        "[1,0,0,0]"
    );
    assert_value!(
        c,
        "GetBytes long",
        c.static_call(bc, "GetBytes", &[l(258)]),
        "[2,1,0,0,0,0,0,0]"
    );
    assert_value!(
        c,
        "GetBytes bool",
        c.static_call(bc, "GetBytes", &[b(true)]),
        "[1]"
    );
    assert_value!(
        c,
        "ToInt32",
        c.static_call(bc, "ToInt32", &[bytes(&[1, 0, 0, 0]), i(0)]),
        "1"
    );
    assert_value!(
        c,
        "ToString",
        c.static_call(bc, "ToString", &[bytes(&[1, 171])]),
        "01-AB"
    );
    assert_value!(
        c,
        "IsLittleEndian",
        c.static_get(bc, "IsLittleEndian"),
        "True"
    );
    let packed = must(c.static_call(bc, "GetBytes", &[d(1.5)]));
    assert_value!(
        c,
        "ToDouble",
        c.static_call(bc, "ToDouble", &[packed, i(0)]),
        "1.5"
    );
    assert_value!(
        c,
        "DoubleToInt64Bits",
        c.static_call(bc, "DoubleToInt64Bits", &[d(1.0)]),
        "4607182418800017408"
    );
    assert_error!(
        "ToInt32 short",
        c.static_call(bc, "ToInt32", &[bytes(&[1, 0]), i(0)]),
        "ArgumentException"
    );

    let first = must(c.new_object("System.Random", &[i(42)]));
    let second = must(c.new_object("System.Random", &[i(42)]));
    for round in 0..5 {
        let a = must(c.call(&first, "Next", &[i(1000)]));
        let b2 = must(c.call(&second, "Next", &[i(1000)]));
        assert_eq!(c.text(&a), c.text(&b2), "round {round}");
    }
    let bounded = must(c.call(&first, "Next", &[i(10)]));
    let n = c.text(&bounded).parse::<i32>().unwrap();
    assert!((0..10).contains(&n));
    let unit = must(c.call(&first, "NextDouble", &[]));
    let x = c.text(&unit).parse::<f64>().unwrap();
    assert!((0.0..1.0).contains(&x));
    assert_value!(c, "empty range", c.call(&first, "Next", &[i(5), i(5)]), "5");
    assert_error!(
        "negative bound",
        c.call(&first, "Next", &[i(-1)]),
        "ArgumentOutOfRangeException"
    );
    let buffer = bytes(&[0, 0, 0, 0]);
    must(c.call(&first, "NextBytes", std::slice::from_ref(&buffer)));
    if let Value::Array(a) = &buffer {
        assert!(a.to_vec().iter().all(|v| matches!(v, Value::Byte(_))));
    }
}

#[test]
pub(super) fn cultures() {
    let mut c = ctx();
    let inv = invariant(&mut c);
    assert_value!(c, "Invariant name", c.prop(&inv, "Name"), "");
    let pl = polish(&mut c);
    assert_value!(c, "pl name", c.prop(&pl, "Name"), "pl-PL");
    let current = en(&mut c, "System.Globalization.CultureInfo", "CurrentCulture");
    assert_value!(c, "current name", c.prop(&current, "Name"), "en-US");
    let info = must(c.prop(&pl, "TextInfo"));
    assert_value!(
        c,
        "ToTitleCase",
        c.call(&info, "ToTitleCase", &[s("hello world")]),
        "Hello World"
    );
    let format = must(c.prop(&pl, "NumberFormat"));
    assert_value!(
        c,
        "decimal separator",
        c.prop(&format, "NumberDecimalSeparator"),
        ","
    );
    let german = must(c.static_call(
        "System.Globalization.CultureInfo",
        "GetCultureInfo",
        &[s("de-DE")],
    ));
    let dates = must(c.prop(&german, "DateTimeFormat"));
    let days = must(c.prop(&dates, "DayNames"));
    assert!(show(&mut c, &days).starts_with("[Sonntag,Montag"));
    assert_error!(
        "unknown culture",
        c.new_object("System.Globalization.CultureInfo", &[s("xx-YY")]),
        "CultureNotFoundException"
    );
    let cast = must(c.convert_to(&s("pl-PL"), "System.Globalization.CultureInfo"));
    assert_value!(c, "cast", c.prop(&cast, "Name"), "pl-PL");
    assert_value!(c, "Equals", c.call(&pl, "Equals", &[cast]), "True");
}

#[test]
pub(super) fn provider_resolution() {
    let p = nurt_ps_bcl::provider();
    assert_eq!(p.name(), "nurt-ps-bcl");
    let c = ctx();
    assert!(p.resolve("system.string", &[]).is_some());
    assert!(p.resolve("System.NoSuchType", &[]).is_none());
    assert!(p.resolve("System.Windows.Forms.Form", &[]).is_none());
    let int_type = must(c.ty("System.Int32").map(Value::Type)).clone_type();
    let list = p
        .resolve(
            "System.Collections.Generic.List`1",
            std::slice::from_ref(&int_type),
        )
        .map(|t| t.full_name().to_owned());
    assert_eq!(
        list.as_deref(),
        Some("System.Collections.Generic.List[System.Int32]")
    );
    assert!(
        p.resolve("System.Collections.Generic.List`1", &[])
            .is_none()
    );
    assert!(
        p.resolve("System.String", std::slice::from_ref(&int_type))
            .is_none()
    );
    assert!(
        p.resolve("System.Func`2", &[int_type.clone(), int_type.clone()])
            .is_some()
    );
    assert!(p.type_names().iter().any(|n| n == "System.Math"));
    assert!(int_type.is_instance(&i(1)));
    assert!(!int_type.is_instance(&s("1")));
    let object = must(c.ty("System.Object").map(Value::Type)).clone_type();
    assert!(object.is_instance(&s("x")));
    assert!(!object.is_instance(&Value::Null));
    let enumerable = must(c.ty("System.Collections.IEnumerable").map(Value::Type)).clone_type();
    assert!(enumerable.is_instance(&ints(&[1])));
    assert_eq!(
        int_type
            .base_type()
            .map(|t| t.full_name().to_owned())
            .as_deref(),
        Some("System.ValueType")
    );
    let day = must(c.ty("System.DayOfWeek").map(Value::Type)).clone_type();
    assert_eq!(day.enum_values().map(|v| v.len()), Some(7));
    assert!(matches!(day.kind(), nurt_ps_runtime::types::TypeKind::Enum));
    let options = must(
        c.ty("System.Text.RegularExpressions.RegexOptions")
            .map(Value::Type),
    )
    .clone_type();
    assert!(options.is_flags());
    let math = must(c.ty("System.Math").map(Value::Type)).clone_type();
    assert!(math.static_members().iter().any(|m| m.name == "Round"));
    let string = must(c.ty("System.String").map(Value::Type)).clone_type();
    let sub = string
        .instance_members()
        .into_iter()
        .find(|m| m.name == "Substring");
    assert!(sub.is_some_and(|m| m.definition.contains("string Substring(int startIndex)")));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
