// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::cmdlets::content_and_web_cmdlets
// Responsibility:   Tests of the cmdlets for the content of files, secure strings, output files and web requests.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn type_data_is_recorded_and_listed() {
    let out = run(
        "Update-TypeData",
        vec![
            ("TypeName", text("My.Type")),
            ("MemberType", text("NoteProperty")),
            ("MemberName", text("n")),
            ("Value", Value::Int32(1)),
        ],
        vec![],
    );
    no_failure(&out);
    let mut out = run_in(out.context, &registry(), "Get-TypeData", vec![], vec![]);
    assert_eq!(out.output.len(), 1);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "TypeName"), "My.Type");
}

#[test]
pub(super) fn format_data_lists_known_types() {
    let out = run(
        "Get-FormatData",
        vec![("TypeName", text("System.IO.FileInfo"))],
        vec![],
    );
    assert_eq!(out.output.len(), 1);
    let out = run(
        "Get-FormatData",
        vec![("TypeName", text("Nothing.Here"))],
        vec![],
    );
    assert!(out.output.is_empty());
}

// ---------------------------------------------------------------- secure strings, execution policy

#[test]
pub(super) fn secure_string_from_plain_text() {
    let out = run(
        "ConvertTo-SecureString",
        vec![
            ("String", text("abc")),
            ("AsPlainText", on()),
            ("Force", on()),
        ],
        vec![],
    );
    assert_eq!(secure_text(&out.output[0]).as_deref(), Some("abc"));
    assert!(secure_text(&Value::from("abc")).is_none());
    assert_eq!(secure_text(&secure_string("x")).as_deref(), Some("x"));
}

#[test]
pub(super) fn secure_string_round_trip_with_a_key() {
    let key = Value::array((1..=16).map(Value::Int32).collect());
    let secret = secure_string("p4ss");
    let sealed = run(
        "ConvertFrom-SecureString",
        vec![("SecureString", secret), ("Key", key.clone())],
        vec![],
    );
    no_failure(&sealed);
    let sealed_text = s(&sealed, 0);
    assert!(sealed_text.starts_with("nurt-ss1|"));
    let opened = run(
        "ConvertTo-SecureString",
        vec![("String", text(&sealed_text)), ("Key", key)],
        vec![],
    );
    assert_eq!(secure_text(&opened.output[0]).as_deref(), Some("p4ss"));
}

#[test]
pub(super) fn secure_string_rejects_bad_keys() {
    let short = Value::array(ints(&[1, 2, 3]));
    let out = run(
        "ConvertFrom-SecureString",
        vec![("SecureString", secure_string("a")), ("Key", short)],
        vec![],
    );
    assert_eq!(
        failure_of(&out).exception_type,
        "System.Security.Cryptography.CryptographicException"
    );
    let key = Value::array((1..=16).map(Value::Int32).collect());
    let other = Value::array((2..=17).map(Value::Int32).collect());
    let sealed = run(
        "ConvertFrom-SecureString",
        vec![("SecureString", secure_string("a")), ("Key", key)],
        vec![],
    );
    let wrong = run(
        "ConvertTo-SecureString",
        vec![("String", text(&s(&sealed, 0))), ("Key", other)],
        vec![],
    );
    assert!(wrong.failure.is_some());
}

#[test]
pub(super) fn execution_policy_is_bypass() {
    let out = run("Get-ExecutionPolicy", vec![], vec![]);
    assert_eq!(out.output, vec![Value::from("Bypass")]);
    let out = run(
        "Set-ExecutionPolicy",
        vec![("ExecutionPolicy", text("RemoteSigned"))],
        vec![],
    );
    no_failure(&out);
    assert!(out.output.is_empty());
    let out = run(
        "Set-ExecutionPolicy",
        vec![("ExecutionPolicy", text("Whatever"))],
        vec![],
    );
    assert!(out.failure.is_some());
    let out = run("Get-ExecutionPolicy", vec![("List", on())], vec![]);
    assert_eq!(out.output.len(), 5);
}

// ---------------------------------------------------------------- content of files

#[test]
pub(super) fn get_content_splits_lines() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "l1\nl2\n"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"read "/tmp/a.txt""#]);
    assert_eq!(out.texts(), vec!["l1", "l2"]);
}

#[test]
pub(super) fn get_content_raw_is_one_string() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "l1\nl2\n"})]);
    let out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("Raw", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("l1\nl2\n")]);
}

#[test]
pub(super) fn get_content_tail_reads_the_last_lines() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "l2\nl3\n"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("Tail", Value::Int32(2))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"read "/tmp/a.txt" last: 2"#]);
    assert_eq!(out.texts(), vec!["l2", "l3"]);
}

#[test]
pub(super) fn get_content_total_count_reads_the_first_lines() {
    let context = FakeContext::new();
    with_gateway(&context).answer("lines", vec![json!({"text": "a"}), json!({"text": "b"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![
            ("Path", text("/tmp/a.txt")),
            ("TotalCount", Value::Int32(2)),
        ],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"lines "/tmp/a.txt" |> first 2"#]);
    assert_eq!(out.texts(), vec!["a", "b"]);
}

#[test]
pub(super) fn get_content_read_count_groups_lines() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "a\nb\nc\n"})]);
    let out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("ReadCount", Value::Int32(2))],
        vec![],
    );
    assert_eq!(out.output.len(), 2);
    assert!(matches!(&out.output[0], Value::Array(items) if items.len() == 2));
    assert!(matches!(&out.output[1], Value::Array(items) if items.len() == 1));
}

#[test]
pub(super) fn get_content_delimiter_and_bytes() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "a;b;c"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("Delimiter", text(";"))],
        vec![],
    );
    assert_eq!(out.texts(), vec!["a", "b", "c"]);
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "A"})]);
    let out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("AsByteStream", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Byte(65)]);
}

#[test]
pub(super) fn get_content_encoding_reaches_the_command() {
    let out = run(
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("Encoding", text("utf8"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"read "/tmp/a.txt" encoding: "utf-8""#]
    );
}

#[test]
pub(super) fn get_content_expands_wildcards_through_the_engine() {
    let context = FakeContext::new();
    let gateway = with_gateway(&context);
    gateway.answer(
        "list",
        vec![json!({"name": "a.txt"}), json!({"name": "b.md"})],
    );
    gateway.answer("info", vec![json!({"exists": true})]);
    gateway.answer("read", vec![json!({"text": "x\n"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/*.txt"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"list "/tmp" hidden: true"#,
            r#"info "/tmp/a.txt""#,
            r#"read "/tmp/a.txt""#
        ]
    );
    assert_eq!(out.texts(), vec!["x"]);
}

#[test]
pub(super) fn get_content_literal_path_does_not_expand() {
    let out = run(
        "Get-Content",
        vec![("LiteralPath", text("/tmp/[a]*.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"read "/tmp/[a]*.txt""#]);
}

#[test]
pub(super) fn get_content_wildcard_without_matches_is_an_error() {
    let out = run("Get-Content", vec![("Path", text("/tmp/*.none"))], vec![]);
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].error_id, "PathNotFound");
}

#[test]
pub(super) fn set_content_writes_with_a_trailing_newline() {
    let out = run(
        "Set-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", text("hello"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "hello\n" mode: overwrite"#]
    );
}

#[test]
pub(super) fn set_content_variants() {
    let out = run(
        "Set-Content",
        vec![
            ("Path", text("/tmp/o.txt")),
            ("Value", text("hello")),
            ("NoNewline", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "hello" mode: overwrite"#]
    );
    let out = run(
        "Set-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", texts(&["a", "b"]))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\nb\n" mode: overwrite"#]
    );
    let out = run(
        "Set-Content",
        vec![
            ("Path", text("/tmp/o.txt")),
            ("Value", text("x")),
            ("Encoding", text("utf8")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "x\n" mode: overwrite encoding: "utf-8" bom: false"#]
    );
    let out = run(
        "Set-Content",
        vec![
            ("Path", text("/tmp/o.txt")),
            ("Value", text("x")),
            ("Encoding", text("ascii")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "x\n" mode: overwrite encoding: "us-ascii""#]
    );
}

#[test]
pub(super) fn set_content_takes_the_value_from_the_pipeline() {
    let out = run(
        "Set-Content",
        vec![("Path", text("/tmp/o.txt"))],
        strs(&["a", "b"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\nb\n" mode: overwrite"#]
    );
}

#[test]
pub(super) fn set_content_what_if_runs_a_preview() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Set-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", text("x"))],
        vec![],
    );
    assert!(out.calls()[0].preview);
    assert_eq!(
        out.context.asked,
        vec![("/tmp/o.txt".to_owned(), "Set Content".to_owned())]
    );
}

#[test]
pub(super) fn set_content_declined_confirmation_runs_nothing() {
    let mut context = FakeContext::new();
    context.confirm = false;
    let out = run_in(
        context,
        &registry(),
        "Set-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", text("x"))],
        vec![],
    );
    assert!(out.programs().is_empty());
}

#[test]
pub(super) fn add_content_appends() {
    let out = run(
        "Add-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", text("more"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "more\n" mode: append"#]
    );
}

#[test]
pub(super) fn add_content_on_windows_uses_crlf() {
    let mut context = FakeContext::new();
    context.os = nurt_ps_runtime::Platform::Windows;
    let out = run_in(
        context,
        &registry(),
        "Add-Content",
        vec![("Path", text("C:/t/o.txt")), ("Value", text("x"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "C:/t/o.txt" "x\r\n" mode: append"#]
    );
}

#[test]
pub(super) fn clear_content_empties_an_existing_file() {
    let context = FakeContext::new();
    with_gateway(&context).answer("info", vec![json!({"exists": true})]);
    let out = run_in(
        context,
        &registry(),
        "Clear-Content",
        vec![("Path", text("/tmp/o.txt"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"info "/tmp/o.txt""#,
            r#"write "/tmp/o.txt" "" mode: overwrite"#
        ]
    );
}

#[test]
pub(super) fn clear_content_of_a_missing_file_is_an_error() {
    let out = run("Clear-Content", vec![("Path", text("/tmp/o.txt"))], vec![]);
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].error_id, "PathNotFound");
    assert_eq!(out.programs(), vec![r#"info "/tmp/o.txt""#]);
}

#[test]
pub(super) fn out_file_writes_one_line_per_object() {
    let out = run(
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt"))],
        strs(&["a", "b"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\nb\n" mode: overwrite"#]
    );
}

#[test]
pub(super) fn out_file_modes() {
    let out = run(
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt")), ("Append", on())],
        strs(&["a"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\n" mode: append"#]
    );
    let out = run(
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt")), ("NoClobber", on())],
        strs(&["a"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\n" mode: create"#]
    );
    let out = run(
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt")), ("NoNewline", on())],
        strs(&["a", "b"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\nb" mode: overwrite"#]
    );
}

#[test]
pub(super) fn out_file_what_if() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt"))],
        strs(&["a"]),
    );
    assert!(out.calls()[0].preview);
}

#[test]
pub(super) fn file_hash_builds_the_hash_command() {
    let context = FakeContext::new();
    with_gateway(&context).answer(
        "hash",
        vec![json!({"path": "/tmp/a.txt", "hash": "sha256:ab12"})],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Get-FileHash",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"hash "/tmp/a.txt" algorithm: sha256"#]
    );
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Algorithm"), "SHA256");
    assert_eq!(property(&mut out.context, &first, "Hash"), "AB12");
    assert_eq!(property(&mut out.context, &first, "Path"), "/tmp/a.txt");
}

#[test]
pub(super) fn file_hash_algorithms() {
    for (name, engine) in [("SHA1", "sha1"), ("MD5", "md5"), ("SHA512", "sha512")] {
        let out = run(
            "Get-FileHash",
            vec![("Path", text("/tmp/a.txt")), ("Algorithm", text(name))],
            vec![],
        );
        assert_eq!(
            out.programs(),
            vec![format!(r#"hash "/tmp/a.txt" algorithm: {engine}"#)]
        );
    }
    let out = run(
        "Get-FileHash",
        vec![("Path", text("/tmp/a.txt")), ("Algorithm", text("SHA384"))],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
pub(super) fn file_hash_error_of_the_engine_becomes_a_path_error() {
    let context = FakeContext::new();
    with_gateway(&context).fail(
        "hash",
        RuntimeError::new(
            "System.Management.Automation.ItemNotFoundException",
            "Cannot find path '/tmp/none' because it does not exist.",
        )
        .with_id("PathNotFound"),
    );
    let out = run_in(
        context,
        &registry(),
        "Get-FileHash",
        vec![("Path", text("/tmp/none"))],
        vec![],
    );
    assert_eq!(failure_of(&out).error_id, "PathNotFound");
}

#[test]
pub(super) fn content_cmdlets_need_the_engine() {
    let mut context = FakeContext::new();
    context.gateway = None;
    let out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(failure_of(&out).error_id, "EngineUnavailable");
}

// ---------------------------------------------------------------- web cmdlets

pub(super) fn answer_json(body: &str, content_type: &str) -> serde_json::Value {
    json!({
        "url": "https://x.test/api",
        "status": 200,
        "headers": {"content-type": content_type, "x-id": "7"},
        "body": body,
        "bytes": body.len(),
        "final_url": "https://x.test/api"
    })
}

pub(super) fn web_context(answer: serde_json::Value) -> FakeContext {
    let context = FakeContext::new();
    with_gateway(&context).answer("http.request", vec![answer]);
    context
}

#[test]
pub(super) fn rest_method_parses_json() {
    let context = web_context(answer_json(r#"{"a":1}"#, "application/json"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(
        out.programs(),
        vec![r#"http.request "https://x.test/api" method: get"#]
    );
    assert_eq!(note(&out.output[0], "a"), Some(Value::Int64(1)));
}

#[test]
pub(super) fn rest_method_enumerates_json_arrays() {
    let context = web_context(answer_json("[1,2,3]", "application/json; charset=utf-8"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    assert_eq!(
        out.output,
        vec![Value::Int64(1), Value::Int64(2), Value::Int64(3)]
    );
}

#[test]
pub(super) fn rest_method_returns_text_for_other_types() {
    let context = web_context(answer_json("plain", "text/plain"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("plain")]);
}

#[test]
pub(super) fn rest_method_sets_the_status_and_header_variables() {
    let context = web_context(answer_json("{}", "application/json"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![
            ("Uri", text("https://x.test/api")),
            ("StatusCodeVariable", text("code")),
            ("ResponseHeadersVariable", text("hdr")),
        ],
        vec![],
    );
    assert_eq!(
        CallContext::get_variable(&out.context, "code"),
        Some(Value::Int32(200))
    );
    match CallContext::get_variable(&out.context, "hdr") {
        Some(Value::Hashtable(found)) => assert!(found.get_str("X-Id").is_some()),
        other => panic!("headers: {other:?}"),
    }
}

#[test]
pub(super) fn web_request_builds_headers_method_and_body() {
    let context = web_context(answer_json("ok", "text/plain"));
    let headers = table(vec![("A", text("b"))]);
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Method", text("Post")),
            ("Headers", headers),
            ("ContentType", text("application/json")),
            ("Body", text(r#"{"a":1}"#)),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: post headers: {"A": "b", "Content-Type": "application/json"} body: "{\"a\":1}""#
        ]
    );
}

#[test]
pub(super) fn web_request_form_encodes_a_hashtable_body() {
    let context = web_context(answer_json("ok", "text/plain"));
    let body = table(vec![("a", Value::Int32(1)), ("b", text("x y"))]);
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Method", text("Post")),
            ("Body", body),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: post headers: {"Content-Type": "application/x-www-form-urlencoded"} body: "a=1&b=x+y""#
        ]
    );
}

#[test]
pub(super) fn web_request_options() {
    let context = web_context(answer_json("ok", "text/plain"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("UserAgent", text("nurt")),
            ("TimeoutSec", Value::Int32(5)),
            ("SkipCertificateCheck", on()),
            ("MaximumRedirection", Value::Int32(0)),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: get headers: {"User-Agent": "nurt"} timeout: 5s verify_tls: false follow_redirects: false"#
        ]
    );
}

#[test]
pub(super) fn web_request_bearer_and_basic_authentication() {
    let context = web_context(answer_json("ok", "text/plain"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Authentication", text("Bearer")),
            ("Token", secure_string("tok")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: get headers: {"Authorization": "Bearer tok"}"#
        ]
    );
    let credential = object(vec![
        ("UserName", text("u")),
        ("Password", secure_string("p")),
    ]);
    let context = web_context(answer_json("ok", "text/plain"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Credential", credential),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: get headers: {"Authorization": "Basic dTpw"}"#
        ]
    );
}

#[test]
pub(super) fn web_request_response_object() {
    let context = web_context(answer_json("hello", "text/plain"));
    let mut out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    let response = out.output[0].clone();
    assert_eq!(property(&mut out.context, &response, "StatusCode"), "200");
    assert_eq!(
        property(&mut out.context, &response, "StatusDescription"),
        "OK"
    );
    assert_eq!(property(&mut out.context, &response, "Content"), "hello");
    assert_eq!(
        property(&mut out.context, &response, "RawContent"),
        "HTTP/1.1 200 OK\nContent-Type: text/plain\nX-Id: 7\n\nhello"
    );
    assert_eq!(
        property(&mut out.context, &response, "RawContentLength"),
        "5"
    );
    match note(&response, "Headers") {
        Some(Value::Hashtable(found)) => assert!(found.get_str("Content-Type").is_some()),
        other => panic!("headers: {other:?}"),
    }
}

#[test]
pub(super) fn web_request_http_errors() {
    let mut answer = answer_json("missing", "text/plain");
    answer["status"] = json!(404);
    let out = run_in(
        web_context(answer.clone()),
        &registry(),
        "Invoke-WebRequest",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    let error = failure_of(&out);
    assert_eq!(
        error.exception_type,
        "Microsoft.PowerShell.Commands.HttpResponseException"
    );
    assert_eq!(
        error.message,
        "Response status code does not indicate success: 404 (Not Found)."
    );
    let mut out = run_in(
        web_context(answer),
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("SkipHttpErrorCheck", on()),
        ],
        vec![],
    );
    no_failure(&out);
    let response = out.output[0].clone();
    assert_eq!(property(&mut out.context, &response, "StatusCode"), "404");
}

#[test]
pub(super) fn web_request_download_uses_http_download() {
    let out = run(
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/a.zip")),
            ("OutFile", text("/tmp/a.zip")),
        ],
        vec![],
    );
    no_failure(&out);
    assert_eq!(
        out.programs(),
        vec![r#"http.download "https://x.test/a.zip" "/tmp/a.zip""#]
    );
    assert!(out.output.is_empty());
}

#[test]
pub(super) fn web_request_download_what_if_previews() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/a.zip")),
            ("OutFile", text("/tmp/a.zip")),
        ],
        vec![],
    );
    assert!(out.calls()[0].preview);
}

#[test]
pub(super) fn web_request_pass_thru_download_saves_through_the_request() {
    let context = web_context(answer_json("", "application/zip"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("OutFile", text("/tmp/a.zip")),
            ("PassThru", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"http.request "https://x.test/api" method: get save: "/tmp/a.zip""#]
    );
    assert_eq!(out.output.len(), 1);
}

#[test]
pub(super) fn web_request_unsupported_options() {
    let out = run(
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Form", table(vec![("a", text("b"))])),
        ],
        vec![],
    );
    assert!(failure_of(&out).message.contains("-Form"));
    let out = run(
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Method", text("Merge")),
        ],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
pub(super) fn web_request_what_if_sends_nothing() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    assert!(out.programs().is_empty());
}

// ---------------------------------------------------------------- registration

#[test]
pub(super) fn every_utility_cmdlet_is_registered_with_its_aliases() {
    let registry = registry();
    for name in [
        "Select-Object",
        "Sort-Object",
        "Group-Object",
        "Measure-Object",
        "Compare-Object",
        "Tee-Object",
        "Get-Unique",
        "ConvertTo-Json",
        "ConvertFrom-Json",
        "ConvertTo-Csv",
        "ConvertFrom-Csv",
        "Export-Csv",
        "Import-Csv",
        "ConvertTo-Xml",
        "Export-Clixml",
        "Import-Clixml",
        "ConvertFrom-StringData",
        "ConvertTo-Html",
        "ConvertFrom-Markdown",
        "Show-Markdown",
        "Select-String",
        "Get-Date",
        "Set-Date",
        "New-TimeSpan",
        "Get-Random",
        "New-Guid",
        "New-Object",
        "Get-FileHash",
        "Start-Sleep",
        "Read-Host",
        "Get-Host",
        "Get-Culture",
        "Get-UICulture",
        "Get-Uptime",
        "Join-String",
        "Get-Error",
        "Get-TypeData",
        "Update-TypeData",
        "Get-FormatData",
        "Invoke-RestMethod",
        "Invoke-WebRequest",
        "Out-File",
        "Set-Content",
        "Add-Content",
        "Clear-Content",
        "Get-Content",
        "ConvertTo-SecureString",
        "ConvertFrom-SecureString",
        "Get-ExecutionPolicy",
        "Set-ExecutionPolicy",
    ] {
        assert!(registry.get(name).is_some(), "{name} is not registered");
    }
    assert_eq!(registry.alias_target("select"), Some("Select-Object"));
    assert_eq!(registry.alias_target("group"), Some("Group-Object"));
    assert_eq!(registry.alias_target("measure"), Some("Measure-Object"));
    assert_eq!(registry.alias_target("gc"), Some("Get-Content"));
    assert_eq!(registry.alias_target("sls"), Some("Select-String"));
    assert_eq!(registry.alias_target("irm"), Some("Invoke-RestMethod"));
    assert_eq!(registry.alias_target("iwr"), Some("Invoke-WebRequest"));
    assert_eq!(registry.alias_target("sleep"), None);
    assert_eq!(registry.alias_target("sort"), None);
}

#[test]
pub(super) fn windows_only_aliases_exist_on_windows() {
    let mut windows = nurt_ps_runtime::CommandRegistry::new();
    nurt_ps_cmdlets::register(&mut windows, nurt_ps_runtime::Platform::Windows);
    assert_eq!(windows.alias_target("sort"), Some("Sort-Object"));
    assert_eq!(windows.alias_target("sleep"), Some("Start-Sleep"));
    assert_eq!(windows.alias_target("tee"), Some("Tee-Object"));
    assert_eq!(windows.alias_target("compare"), Some("Compare-Object"));
    assert_eq!(windows.alias_target("cat"), Some("Get-Content"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
