// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::unit_tests
// Responsibility:   Unit tests of the formatting, parsing and translation helpers.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Unit tests of the helpers that the member implementations share. The
//! expected values come from the documentation of .NET.

use nurt_ps_runtime::value::{DateTimeKind, PsDateTime, PsTimeSpan, UNIX_EPOCH_TICKS};
use rust_decimal::Decimal;

use crate::crypto::{HashKind, hmac, pbkdf2};
use crate::culture::{EN_US, INVARIANT, by_name, culture_compare, title_case};
use crate::datefmt::{
    civil_from_days, days_from_civil, days_in_month, format_datetime, format_timespan, make_ticks,
    parse_flexible, parse_pattern, parse_timespan, parts_of,
};
use crate::diag::split_arguments;
use crate::enums::{REGEX_OPTIONS, enum_text};
use crate::files::pattern_matches;
use crate::net::{html_decode, html_encode, url_decode, url_encode};
use crate::numfmt::{Num, Style, format_num, group_digits, parse_number};
use crate::path::{
    Rules, combine2, directory_name, extension, file_name, full_path, normalize, stem,
};
use crate::psmisc::wildcard_match;
use crate::regex::{escape_pattern, translate};
use crate::string::{compare_strings, find_units, rfind_units};
use crate::util::u16s;
use crate::xml::Tree;
use crate::xpath;

/// Builds the integer number with the bit width.
fn int(value: i128, bits: u32) -> Num {
    Num::Int { value, bits }
}

/// Builds the double precision number.
fn double(value: f64) -> Num {
    Num::Float {
        value,
        single: false,
    }
}

/// Formats the number with the format specifier.
fn fmt(num: &Num, spec: &str) -> String {
    format_num(num, spec, &EN_US).unwrap_or_else(|e| format!("error: {e}"))
}

/// Covers the case: number standard formats.
#[test]
fn number_standard_formats() {
    assert_eq!(fmt(&int(1234, 32), "N0"), "1,234");
    assert_eq!(fmt(&double(1234.5), "N2"), "1,234.50");
    assert_eq!(fmt(&double(0.125), "F2"), "0.13");
    assert_eq!(fmt(&double(2.5), "F0"), "3");
    assert_eq!(fmt(&double(1.005), "F2"), "1.00");
    assert_eq!(fmt(&double(-1234.5), "C"), "-$1,234.50");
    assert_eq!(fmt(&double(0.256), "P1"), "25.6%");
    assert_eq!(fmt(&int(255, 32), "X"), "FF");
    assert_eq!(fmt(&int(-1, 32), "X"), "FFFFFFFF");
    assert_eq!(fmt(&int(10, 32), "x4"), "000a");
    assert_eq!(fmt(&int(5, 32), "D3"), "005");
    assert_eq!(fmt(&int(-5, 32), "D3"), "-005");
    assert_eq!(fmt(&double(12345.6789), "E2"), "1.23E+004");
    assert_eq!(fmt(&double(0.00012), "e3"), "1.200e-004");
    assert_eq!(fmt(&int(5, 32), "B8"), "00000101");
}

/// Covers the case: number default text.
#[test]
fn number_default_text() {
    assert_eq!(fmt(&double(1e15), ""), "1E+15");
    assert_eq!(fmt(&double(123_456_789_012_345.0), ""), "123456789012345");
    assert_eq!(fmt(&double(0.1 + 0.2), ""), "0.30000000000000004");
    assert_eq!(fmt(&double(1e-5), ""), "1E-05");
    assert_eq!(fmt(&double(0.0001), ""), "0.0001");
    assert_eq!(fmt(&double(2.5), ""), "2.5");
    assert_eq!(fmt(&double(-0.5), ""), "-0.5");
    assert_eq!(fmt(&double(f64::NAN), ""), "NaN");
    assert_eq!(fmt(&double(f64::INFINITY), ""), "Infinity");
    assert_eq!(
        fmt(
            &Num::Float {
                value: f64::from(0.1f32),
                single: true
            },
            ""
        ),
        "0.1"
    );
    assert_eq!(fmt(&Num::Dec(Decimal::new(110, 2)), ""), "1.10");
}

/// Covers the case: number custom formats.
#[test]
fn number_custom_formats() {
    assert_eq!(fmt(&double(1234.5), "0.00"), "1234.50");
    assert_eq!(fmt(&double(1_234_567.891), "#,##0"), "1,234,568");
    assert_eq!(fmt(&double(0.5), "0%"), "50%");
    assert_eq!(fmt(&double(2.34567), "0.##"), "2.35");
    assert_eq!(fmt(&double(2.0), "0.##"), "2");
    assert_eq!(fmt(&int(42, 32), "00000"), "00042");
    assert_eq!(fmt(&double(1234.5), "#,##0.00"), "1,234.50");
    assert_eq!(fmt(&int(-5, 32), "0;(0)"), "(5)");
    assert_eq!(fmt(&int(0, 32), "0;-0;zero"), "zero");
    assert_eq!(fmt(&int(1234, 32), "0.0e+0"), "1.2e+3");
    assert_eq!(fmt(&int(1_234_567, 32), "0.00E+00"), "1.23E+06");
    assert_eq!(fmt(&int(5, 32), "'n'0"), "n5");
    assert_eq!(fmt(&int(1_000_000, 32), "0,"), "1000");
    assert_eq!(fmt(&int(7, 32), "#"), "7");
}

/// Covers the case: number grouping.
#[test]
fn number_grouping() {
    assert_eq!(group_digits("1234567", ","), "1,234,567");
    assert_eq!(group_digits("123", ","), "123");
    assert_eq!(group_digits("1234", "."), "1.234");
}

/// Covers the case: number parsing.
#[test]
fn number_parsing() {
    let float = Style::float_default();
    let parsed = parse_number("1,234.5", &EN_US, &float);
    assert_eq!(parsed.and_then(|p| p.to_f64()), Some(1234.5));
    let integer = Style::integer();
    assert_eq!(
        parse_number(" -12 ", &EN_US, &integer).and_then(|p| p.to_integer()),
        Some(-12)
    );
    assert!(parse_number("12abc", &EN_US, &integer).is_none());
    assert!(parse_number("", &EN_US, &integer).is_none());
    assert!(parse_number("1.5", &EN_US, &integer).is_none());
    let exp = Style::from_flags(167);
    assert_eq!(
        parse_number("1e3", &EN_US, &exp).and_then(|p| p.to_f64()),
        Some(1000.0)
    );
    assert!(parse_number("12,5", &INVARIANT, &Style::from_flags(7 | 32)).is_none());
    assert_eq!(
        parse_number("2.50", &EN_US, &Style::number()).and_then(|p| p.to_decimal()),
        Some(Decimal::new(250, 2))
    );
}

/// Covers the case: calendar arithmetic.
#[test]
fn calendar_arithmetic() {
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(civil_from_days(0), (1970, 1, 1));
    assert_eq!(civil_from_days(19_723), (2024, 1, 1));
    assert_eq!(make_ticks(1, 1, 1, 0, 0, 0, 0), Some(0));
    assert_eq!(make_ticks(2024, 2, 30, 0, 0, 0, 0), None);
    assert_eq!(make_ticks(1970, 1, 1, 0, 0, 0, 0), Some(UNIX_EPOCH_TICKS));
    assert_eq!(parts_of(0).dow, 1);
    assert_eq!(parts_of(UNIX_EPOCH_TICKS).dow, 4);
    assert_eq!(days_in_month(2100, 2), 28);
    assert_eq!(days_in_month(2000, 2), 29);
    assert_eq!(parts_of(UNIX_EPOCH_TICKS).doy, 1);
}

/// Builds the date and time from the parts.
fn date(y: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> PsDateTime {
    let ticks = make_ticks(y, m, d, h, mi, s, 0).unwrap_or(0);
    PsDateTime::new(ticks, DateTimeKind::Unspecified)
}

/// Formats the date and time with the format specifier.
fn show(dt: PsDateTime, spec: &str) -> String {
    format_datetime(dt, None, spec, &EN_US).unwrap_or_else(|e| format!("error: {e}"))
}

/// Covers the case: date formats.
#[test]
fn date_formats() {
    let dt = date(2024, 3, 5, 14, 7, 9);
    assert_eq!(show(dt, "yyyy-MM-dd"), "2024-03-05");
    assert_eq!(show(dt, "dd/MM/yyyy HH:mm:ss"), "05/03/2024 14:07:09");
    assert_eq!(show(dt, "hh:mm tt"), "02:07 PM");
    assert_eq!(show(dt, "MMMM d, yyyy"), "March 5, 2024");
    assert_eq!(show(dt, "ddd"), "Tue");
    assert_eq!(show(dt, "s"), "2024-03-05T14:07:09");
    assert_eq!(show(dt, "o"), "2024-03-05T14:07:09.0000000");
    assert_eq!(show(dt, "d"), "3/5/2024");
    assert_eq!(show(dt, "D"), "Tuesday, March 5, 2024");
    assert_eq!(show(dt, "G"), "3/5/2024 2:07:09 PM");
    assert_eq!(show(dt, "yy"), "24");
    assert_eq!(show(dt, "'Q'q"), "Qq");
    assert_eq!(show(dt, "%d"), "5");
    let utc = PsDateTime::new(dt.ticks, DateTimeKind::Utc);
    assert_eq!(show(utc, "o"), "2024-03-05T14:07:09.0000000Z");
    assert!(format_datetime(dt, None, "Z", &EN_US).is_err());
}

/// Covers the case: date parsing.
#[test]
fn date_parsing() {
    let parts = parse_pattern("15/01/2024", "dd/MM/yyyy", &EN_US);
    assert_eq!(parts.as_ref().and_then(|p| p.year), Some(2024));
    assert_eq!(parts.as_ref().and_then(|p| p.month), Some(1));
    assert_eq!(parts.as_ref().and_then(|p| p.day), Some(15));
    assert!(parse_pattern("1/1/2024", "dd/MM/yyyy", &EN_US).is_none());
    let flexible = parse_flexible("2024-01-15", &EN_US, 0).map(|d| d.ticks);
    assert_eq!(flexible, make_ticks(2024, 1, 15, 0, 0, 0, 0));
    let long = parse_flexible("January 15, 2024", &EN_US, 0).map(|d| d.ticks);
    assert_eq!(long, make_ticks(2024, 1, 15, 0, 0, 0, 0));
    let with_time = parse_flexible("2024-01-15 10:20:30", &EN_US, 0).map(|d| d.ticks);
    assert_eq!(with_time, make_ticks(2024, 1, 15, 10, 20, 30, 0));
    let twelve = parse_flexible("1/15/2024 3:05 PM", &EN_US, 0).map(|d| d.ticks);
    assert_eq!(twelve, make_ticks(2024, 1, 15, 15, 5, 0, 0));
    assert!(parse_flexible("garbage", &EN_US, 0).is_none());
}

/// Covers the case: time spans.
#[test]
fn time_spans() {
    let ts = PsTimeSpan::from_ticks(90 * 10_000_000);
    assert_eq!(
        format_timespan(ts, "", &EN_US).unwrap_or_default(),
        "00:01:30"
    );
    assert_eq!(
        format_timespan(ts, "g", &EN_US).unwrap_or_default(),
        "0:01:30"
    );
    assert_eq!(
        format_timespan(ts, "hh\\:mm", &EN_US).unwrap_or_default(),
        "00:01"
    );
    let negative = PsTimeSpan::from_ticks(-5 * 10_000_000);
    assert_eq!(
        format_timespan(negative, "c", &EN_US).unwrap_or_default(),
        "-00:00:05"
    );
    assert_eq!(
        parse_timespan("1.02:03:04", &EN_US).map(|t| t.ticks).ok(),
        Some(((86_400 + 2 * 3600 + 3 * 60 + 4) as i64) * 10_000_000)
    );
    assert_eq!(
        parse_timespan("-00:00:05", &EN_US).map(|t| t.ticks).ok(),
        Some(-5 * 10_000_000)
    );
    assert_eq!(
        parse_timespan("00:00:01.5", &EN_US).map(|t| t.ticks).ok(),
        Some(15_000_000)
    );
    assert!(parse_timespan("25:00:00", &EN_US).is_err());
    assert!(parse_timespan("abc", &EN_US).is_err());
}

/// Covers the case: regex translation.
#[test]
fn regex_translation() {
    assert_eq!(translate("(?<n>a)", 0).unwrap_or_default(), "(?<n>a)");
    assert_eq!(translate("a$", 0).unwrap_or_default(), "a(?=\\n?\\z)");
    assert_eq!(translate("a$", 2).unwrap_or_default(), "(?m)a$");
    assert_eq!(translate("a", 1).unwrap_or_default(), "(?i)a");
    assert_eq!(translate("(?'n'a)", 0).unwrap_or_default(), "(?<n>a)");
    assert_eq!(translate("a{2}", 0).unwrap_or_default(), "a{2}");
    assert_eq!(translate("{", 0).unwrap_or_default(), "\\{");
    assert_eq!(translate("(a)", 4).unwrap_or_default(), "(?:a)");
    assert_eq!(translate("(?#note)a", 0).unwrap_or_default(), "a");
    assert_eq!(translate("(?i:a)", 0).unwrap_or_default(), "(?i:a)");
    assert_eq!(translate("\\Z", 0).unwrap_or_default(), "(?=\\n?\\z)");
    assert!(translate("\\G", 0).is_err());
    assert!(translate("[a-z-[aeiou]]", 0).is_err());
    assert!(translate("a", 64).is_err());
    assert_eq!(escape_pattern(" a.b*c"), "\\ a\\.b\\*c");
}

/// Covers the case: text helpers.
#[test]
fn text_helpers() {
    assert_eq!(culture_compare("a", "B"), std::cmp::Ordering::Less);
    assert_eq!(culture_compare("a", "A"), std::cmp::Ordering::Less);
    assert_eq!(culture_compare("b", "a"), std::cmp::Ordering::Greater);
    assert_eq!(title_case("hello WORLD it's"), "Hello WORLD It's");
    assert!(by_name("pl_PL").is_some());
    assert!(by_name("xx-YY").is_none());
    assert_eq!(by_name("").map(|c| c.name), Some(""));
    assert_eq!(compare_strings("a", "b", None, false), -1);
    assert_eq!(compare_strings("a", "A", None, true), 0);
    let hay = u16s("Hello");
    assert_eq!(find_units(&hay, &u16s("l"), 0, false), Some(2));
    assert_eq!(find_units(&hay, &u16s("L"), 0, true), Some(2));
    assert_eq!(find_units(&hay, &u16s("L"), 0, false), None);
    assert_eq!(rfind_units(&hay, &u16s("l"), 5, false), Some(3));
    assert_eq!(find_units(&hay, &[], 5, false), Some(5));
}

/// Covers the case: file name patterns.
#[test]
fn file_name_patterns() {
    assert!(pattern_matches("*.txt", "a.txt", false));
    assert!(pattern_matches("a?c", "abc", false));
    assert!(!pattern_matches("*.TXT", "a.txt", false));
    assert!(pattern_matches("*.TXT", "a.txt", true));
    assert!(pattern_matches("a*b*c", "aXXbYYc", false));
    assert!(pattern_matches("*.*", "noext", false));
    assert!(!pattern_matches("a*", "ba", false));
}

/// Covers the case: wildcards.
#[test]
fn wildcards() {
    assert_eq!(wildcard_match("a*", "ABC", true).ok(), Some(true));
    assert_eq!(wildcard_match("a*", "ABC", false).ok(), Some(false));
    assert_eq!(wildcard_match("[a-c]x", "bx", false).ok(), Some(true));
    assert_eq!(wildcard_match("[^a-c]x", "bx", false).ok(), Some(false));
    assert_eq!(wildcard_match("a`*b", "a*b", false).ok(), Some(true));
    assert_eq!(wildcard_match("a`*b", "aXb", false).ok(), Some(false));
    assert_eq!(wildcard_match("?", "", false).ok(), Some(false));
    assert!(wildcard_match("[a", "a", false).is_err());
}

/// Covers the case: unix paths.
#[test]
fn unix_paths() {
    let r = Rules { windows: false };
    assert_eq!(combine2(r, "a", "b"), "a/b");
    assert_eq!(combine2(r, "a/", "b"), "a/b");
    assert_eq!(combine2(r, "/a", "/b"), "/b");
    assert_eq!(combine2(r, "", "b"), "b");
    assert_eq!(file_name(r, "/a/b.txt"), "b.txt");
    assert_eq!(extension(r, "/a/b.txt"), ".txt");
    assert_eq!(extension(r, "/a/.hidden"), ".hidden");
    assert_eq!(stem(r, "/a/b.tar.gz"), "b.tar");
    assert_eq!(directory_name(r, "/a/b.txt"), Some("/a".to_owned()));
    assert_eq!(directory_name(r, "/a"), Some("/".to_owned()));
    assert_eq!(directory_name(r, "/"), None);
    assert_eq!(normalize(r, "/a/./b/../c"), "/a/c");
    assert_eq!(full_path(r, "x/../y", "/base"), "/base/y");
    assert!(r.is_rooted("/a"));
    assert!(!r.is_rooted("a"));
}

/// Covers the case: windows paths.
#[test]
fn windows_paths() {
    let r = Rules { windows: true };
    assert_eq!(combine2(r, "C:\\a", "b"), "C:\\a\\b");
    assert_eq!(file_name(r, "C:\\a\\b.txt"), "b.txt");
    assert_eq!(directory_name(r, "C:\\a\\b.txt"), Some("C:\\a".to_owned()));
    assert_eq!(normalize(r, "C:/a/../b"), "C:\\b");
    assert!(r.is_rooted("C:\\"));
    assert!(r.is_fully_qualified("C:\\x"));
    assert!(!r.is_fully_qualified("C:x"));
}

/// Covers the case: enum text of flags.
#[test]
fn enum_text_of_flags() {
    assert_eq!(enum_text(REGEX_OPTIONS, true, 0), "None");
    assert_eq!(enum_text(REGEX_OPTIONS, true, 1), "IgnoreCase");
    assert_eq!(enum_text(REGEX_OPTIONS, true, 3), "IgnoreCase, Multiline");
    assert_eq!(enum_text(REGEX_OPTIONS, true, 4096), "4096");
}

/// Covers the case: command line splitting.
#[test]
fn command_line_splitting() {
    assert_eq!(split_arguments("a b  c"), vec!["a", "b", "c"]);
    assert_eq!(split_arguments("\"a b\" c"), vec!["a b", "c"]);
    assert_eq!(split_arguments("a\\\"b"), vec!["a\"b"]);
    assert_eq!(split_arguments("\"a\\\\\" b"), vec!["a\\", "b"]);
    assert_eq!(split_arguments("x \"\""), vec!["x", ""]);
    assert_eq!(split_arguments("  "), Vec::<String>::new());
    assert_eq!(
        split_arguments("C:\\dir\\file.exe"),
        vec!["C:\\dir\\file.exe"]
    );
}

/// Covers the case: percent and html coding.
#[test]
fn percent_and_html_coding() {
    assert_eq!(url_encode("a b~", true), "a+b%7E");
    assert_eq!(url_encode("a b~", false), "a+b%7e");
    assert_eq!(url_decode("100%25+%zz%"), "100% %zz%");
    assert_eq!(url_decode("%E2%82%AC"), "\u{20ac}");
    assert_eq!(html_encode("\u{e9}<"), "&#233;&lt;");
    assert_eq!(
        html_decode("&euro;&#8364;&amp;amp;"),
        "\u{20ac}\u{20ac}&amp;"
    );
}

/// Covers the case: rfc hmac and pbkdf2 vectors.
#[test]
fn rfc_hmac_and_pbkdf2_vectors() {
    let hex = |bytes: Vec<u8>| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    assert_eq!(
        hex(hmac(HashKind::Md5, &[0x0b; 16], b"Hi There")),
        "9294727a3638bb1c13f48ef8158bfc9d"
    );
    assert_eq!(
        hex(hmac(HashKind::Sha1, &[0x0b; 20], b"Hi There")),
        "b617318655057264e28bc0b6fb378c8ef146be00"
    );
    assert_eq!(
        hex(hmac(HashKind::Sha256, &[0x0b; 20], b"Hi There")),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );
    assert_eq!(
        hex(hmac(HashKind::Sha512, &[0x0b; 20], b"Hi There")),
        "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cdedaa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854"
    );
    assert_eq!(
        hex(pbkdf2(
            HashKind::Sha1,
            b"passwordPASSWORDpassword",
            b"saltSALTsaltSALTsaltSALTsaltSALTsalt",
            4096,
            25
        )),
        "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038"
    );
    assert_eq!(
        hex(pbkdf2(HashKind::Sha256, b"password", b"salt", 1, 32)),
        "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );
}

/// Builds the XML tree used by the tests.
fn xml_fixture() -> Tree {
    let mut tree = Tree::new();
    tree.load("<r><a n=\"1\"><b/>t</a><a n=\"2\"/><c><a n=\"3\"/></c></r>")
        .unwrap();
    tree
}

/// Returns the names of the nodes with the identifiers.
fn names(tree: &Tree, ids: &[usize]) -> Vec<String> {
    ids.iter()
        .map(|id| {
            let rec = tree.rec(*id);
            format!("{}{}", rec.name, tree.string_value(*id))
        })
        .collect()
}

/// Covers the case: xpath axes and functions.
#[test]
fn xpath_axes_and_functions() {
    let tree = xml_fixture();
    let select = |expression: &str| -> Vec<String> {
        names(&tree, &xpath::select(&tree, 0, expression).unwrap())
    };
    assert_eq!(select("//a"), vec!["at", "a", "a"]);
    assert_eq!(select("/r/a[2]"), vec!["a"]);
    assert_eq!(select("//a[@n=3]/ancestor::*"), vec!["rt", "c"]);
    assert_eq!(select("//a[@n=1]/b/following::a"), vec!["a", "a"]);
    assert_eq!(select("//c/preceding::a"), vec!["at", "a"]);
    assert_eq!(select("/r/a[position() < last()]"), vec!["at"]);
    assert_eq!(select("//a[count(b)=1]"), vec!["at"]);
    assert_eq!(select("//a[not(@n='1') and @n != 3]"), vec!["a"]);
    assert_eq!(select("/r/*[2 + 1 = 3]").len(), 3);
    assert_eq!(select("//a/@n"), vec!["n1", "n2", "n3"]);
    assert_eq!(select("/descendant-or-self::node()[self::c]"), vec!["c"]);
    assert!(xpath::select(&tree, 0, "//a[").is_err());
    assert!(xpath::select(&tree, 0, "unknown()").is_err());
    assert!(xpath::select(&tree, 0, "1 + 1").is_err());
}

/// Covers the case: xml parser reports positions.
#[test]
fn xml_parser_reports_positions() {
    let mut tree = Tree::new();
    let error = tree.load("<a>\n  <b></a>").unwrap_err();
    assert!(
        error.message.contains("does not match the end tag of 'a'"),
        "{}",
        error.message
    );
    assert!(
        error.message.ends_with("Line 2, position 6."),
        "{}",
        error.message
    );
    assert!(tree.load("<a>&nope;</a>").is_err());
    assert!(tree.load("").is_err());
    assert!(tree.load("text").is_err());
    assert!(tree.load("<!-->").is_err());
    assert!(tree.load("<a b=\"1\" b=\"2\"/>").is_err());
    assert!(tree.load("<a>&#65;&#x42;<![CDATA[<c>]]></a>").is_ok());
    assert_eq!(tree.string_value(0), "AB<c>");
    assert_eq!(tree.outer_xml(0, false), "<a>AB<![CDATA[<c>]]></a>");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
