// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/cim/wql_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (wql_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Class, condition, namespace, properties and the parameter reported
/// in the error.
type InvalidCase<'a> = (&'a str, Option<&'a str>, &'a str, &'a [&'a str], &'a str);

fn query(
    class: &str,
    condition: Option<&str>,
    namespace: &str,
    properties: &[&str],
) -> Result<CimQuery> {
    let properties: Vec<String> = properties.iter().map(|name| (*name).to_owned()).collect();
    CimQuery::new(class, condition, namespace, &properties)
}

#[test]
fn cim_wql_builder_select_where_properties() {
    let all = query("Win32_OperatingSystem", None, "root/cimv2", &[]).unwrap();
    assert_eq!(all.wql(), "SELECT * FROM Win32_OperatingSystem");

    let some = query(
        "Win32_Service",
        Some("State = 'Running'"),
        "root/cimv2",
        &["Name", "State", "name"],
    )
    .unwrap();
    assert_eq!(
        some.wql(),
        "SELECT Name, State FROM Win32_Service WHERE State = 'Running'"
    );

    let blank = query("Win32_Process", Some("   "), "root/cimv2", &[]).unwrap();
    assert_eq!(blank.condition, None);
    assert_eq!(blank.wql(), "SELECT * FROM Win32_Process");

    let trimmed = query("Win32_Process", Some(" ProcessId = 4 "), "root/cimv2", &[]).unwrap();
    assert_eq!(
        trimmed.wql(),
        "SELECT * FROM Win32_Process WHERE ProcessId = 4"
    );
}

#[test]
fn cim_wql_rejects_invalid_identifiers_and_control_chars() {
    let cases: [InvalidCase<'_>; 9] = [
        ("Win32_Service; DROP", None, "root/cimv2", &[], "class"),
        ("1Class", None, "root/cimv2", &[], "class"),
        ("", None, "root/cimv2", &[], "class"),
        (
            "Win32_Service",
            None,
            "root/cimv2",
            &["Name,State"],
            "properties",
        ),
        ("Win32_Service", None, "root/../cimv2", &[], "namespace"),
        ("Win32_Service", None, "", &[], "namespace"),
        (
            "Win32_Service",
            Some("Name = 'a'\nOR 1=1"),
            "root/cimv2",
            &[],
            "where",
        ),
        (
            "Win32_Service",
            Some("Name = 'unterminated"),
            "root/cimv2",
            &[],
            "where",
        ),
        (
            "Win32_Service",
            Some("Name = 'x' ASSOCIATORS  of {Win32_Service}"),
            "root/cimv2",
            &[],
            "where",
        ),
    ];
    for (class, condition, namespace, properties, param) in cases {
        let error = query(class, condition, namespace, properties).unwrap_err();
        assert_eq!(
            error.code(),
            ErrorCode::InvalidValue,
            "{class} {condition:?}"
        );
        assert_eq!(error.details["param"], param, "{class} {condition:?}");
        assert!(error.expected.is_some());
    }
}

#[test]
fn cim_wql_accepts_keywords_and_quotes_inside_literals() {
    let accepted = [
        "Name = 'references of x'",
        "Caption = \"it's\"",
        "Name = 'a\\'b' AND State <> \"Stopped\"",
        "PathName LIKE '%associators of%'",
    ];
    for condition in accepted {
        let built = query("Win32_Service", Some(condition), "root/cimv2", &[]).unwrap();
        assert_eq!(built.condition.as_deref(), Some(condition));
    }
}

#[test]
fn cim_namespace_slash_to_backslash() {
    let built = query("MSFT_Disk", None, "root/Microsoft/Windows/Storage", &[]).unwrap();
    assert_eq!(built.wmi_namespace(), "root\\Microsoft\\Windows\\Storage");
    assert_eq!(wmi_namespace("root\\cimv2"), "root\\cimv2");
    assert_eq!(wmi_namespace("root/cimv2"), "root\\cimv2");
    assert!(query("Win32_Bios", None, "root\\cimv2", &[]).is_ok());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
