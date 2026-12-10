// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_ad_filter
// Responsibility:   Tests of the translation of the -Filter language of the ActiveDirectory cmdlets to LDAP filters.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the translation of `-Filter` to LDAP filters on 90 filters.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

use nurt_ps_cmdlets::admin::ad_filter::{ldap_attribute, translate_filter};
use nurt_ps_runtime::value::DateTimeKind;
use nurt_ps_runtime::{PsDateTime, PsHashtable, Value};

const UAC: &str = "userAccountControl:1.2.840.113556.1.4.803";
const GROUP_TYPE: &str = "groupType:1.2.840.113556.1.4.803";

fn no_variables(_name: &str) -> Option<Value> {
    None
}

fn translate(filter: &str) -> String {
    match translate_filter(filter, &no_variables) {
        Ok(ldap) => ldap,
        Err(error) => format!("ERROR: {error}"),
    }
}

fn table(entries: Vec<(&str, Value)>) -> Value {
    let table = PsHashtable::new(false);
    for (key, value) in entries {
        table.insert(Value::from(key), value);
    }
    Value::Hashtable(table)
}

fn december_third() -> Value {
    Value::DateTime(PsDateTime::new(639_318_888_000_000_000, DateTimeKind::Utc))
}

fn with_variables(filter: &str) -> Result<String, String> {
    let resolver = |name: &str| -> Option<Value> {
        match name.to_ascii_lowercase().as_str() {
            "n" => Some(Value::from("john")),
            "user" => Some(table(vec![
                ("Surname", Value::from("Smith")),
                ("GivenName", Value::from("John")),
            ])),
            "flag" => Some(Value::Bool(true)),
            "count" => Some(Value::Int32(5)),
            "boss" => Some(table(vec![(
                "DistinguishedName",
                Value::from("CN=Boss,DC=corp"),
            )])),
            "d" => Some(december_third()),
            "nothing" => Some(Value::Null),
            _ => None,
        }
    };
    translate_filter(filter, &resolver).map_err(|error| error.to_string())
}

#[test]
fn ninety_filters_translate() {
    let uac_on = |bit: u64| format!("({UAC}:={bit})");
    let uac_off = |bit: u64| format!("(!({UAC}:={bit}))");
    let cases: Vec<(&str, String)> = vec![
        ("Name -eq \"john\"", "(name=john)".to_owned()),
        ("Name -eq 'john'", "(name=john)".to_owned()),
        ("Name -eq john", "(name=john)".to_owned()),
        ("Name -ne \"john\"", "(!(name=john))".to_owned()),
        ("Name -like \"jo*\"", "(name=jo*)".to_owned()),
        ("Name -notlike \"jo*\"", "(!(name=jo*))".to_owned()),
        ("Name -like \"*smith\"", "(name=*smith)".to_owned()),
        ("Name -like \"*mit*\"", "(name=*mit*)".to_owned()),
        (
            "SamAccountName -eq \"jsmith\"",
            "(sAMAccountName=jsmith)".to_owned(),
        ),
        ("GivenName -eq \"John\"", "(givenName=John)".to_owned()),
        ("Surname -eq \"Smith\"", "(sn=Smith)".to_owned()),
        (
            "UserPrincipalName -like \"*@corp.example\"",
            "(userPrincipalName=*@corp.example)".to_owned(),
        ),
        (
            "EmailAddress -like \"*@corp.example\"",
            "(mail=*@corp.example)".to_owned(),
        ),
        (
            "DisplayName -eq \"John Smith\"",
            "(displayName=John Smith)".to_owned(),
        ),
        (
            "Description -like \"*test*\"",
            "(description=*test*)".to_owned(),
        ),
        ("Department -eq \"IT\"", "(department=IT)".to_owned()),
        ("Title -eq \"Manager\"", "(title=Manager)".to_owned()),
        ("Company -eq \"Contoso\"", "(company=Contoso)".to_owned()),
        (
            "Office -eq \"W1\"",
            "(physicalDeliveryOfficeName=W1)".to_owned(),
        ),
        ("City -eq \"Warsaw\"", "(l=Warsaw)".to_owned()),
        ("Country -eq \"PL\"", "(c=PL)".to_owned()),
        (
            "Manager -eq \"CN=Boss,OU=Staff,DC=corp,DC=example\"",
            "(manager=CN=Boss,OU=Staff,DC=corp,DC=example)".to_owned(),
        ),
        (
            "DistinguishedName -like \"*OU=Staff*\"",
            "(distinguishedName=*OU=Staff*)".to_owned(),
        ),
        (
            "MemberOf -eq \"CN=Admins,DC=corp\"",
            "(memberOf=CN=Admins,DC=corp)".to_owned(),
        ),
        ("ObjectClass -eq \"user\"", "(objectClass=user)".to_owned()),
        (
            "ObjectCategory -eq \"person\"",
            "(objectCategory=person)".to_owned(),
        ),
        ("Enabled -eq $true", uac_off(2)),
        ("Enabled -eq $false", uac_on(2)),
        ("Enabled -ne $true", uac_on(2)),
        ("Enabled -ne $false", uac_off(2)),
        ("Enabled -eq 1", uac_off(2)),
        ("PasswordNeverExpires -eq $true", uac_on(65_536)),
        ("PasswordNeverExpires -eq $false", uac_off(65_536)),
        ("PasswordNotRequired -eq $true", uac_on(32)),
        ("TrustedForDelegation -eq $true", uac_on(524_288)),
        ("SmartcardLogonRequired -eq $true", uac_on(262_144)),
        ("DoesNotRequirePreAuth -eq $true", uac_on(4_194_304)),
        ("LockedOut -eq $true", "(lockoutTime>=1)".to_owned()),
        ("LockedOut -eq $false", "(!(lockoutTime>=1))".to_owned()),
        (
            "PasswordExpired -eq $true",
            "(msDS-User-Account-Control-Computed:1.2.840.113556.1.4.803:=8388608)".to_owned(),
        ),
        ("GroupScope -eq \"Global\"", format!("({GROUP_TYPE}:=2)")),
        (
            "GroupScope -eq \"DomainLocal\"",
            format!("({GROUP_TYPE}:=4)"),
        ),
        ("GroupScope -eq \"Universal\"", format!("({GROUP_TYPE}:=8)")),
        ("GroupScope -ne \"Global\"", format!("(!({GROUP_TYPE}:=2))")),
        (
            "GroupCategory -eq \"Security\"",
            format!("({GROUP_TYPE}:=2147483648)"),
        ),
        (
            "GroupCategory -eq \"Distribution\"",
            format!("(!({GROUP_TYPE}:=2147483648))"),
        ),
        (
            "Name -like \"a*\" -and Enabled -eq $true",
            format!("(&(name=a*){})", uac_off(2)),
        ),
        (
            "Name -like \"a*\" -or Name -like \"b*\"",
            "(|(name=a*)(name=b*))".to_owned(),
        ),
        (
            "Name -eq a -or Name -eq b -and Name -eq c",
            "(|(name=a)(&(name=b)(name=c)))".to_owned(),
        ),
        (
            "Name -eq a -and Name -eq b -or Name -eq c",
            "(|(&(name=a)(name=b))(name=c))".to_owned(),
        ),
        (
            "(Name -eq a -or Name -eq b) -and Enabled -eq $true",
            format!("(&(|(name=a)(name=b)){})", uac_off(2)),
        ),
        ("-not (Name -eq a)", "(!(name=a))".to_owned()),
        (
            "-not (Name -eq a -or Name -eq b)",
            "(!(|(name=a)(name=b)))".to_owned(),
        ),
        ("!(Name -eq a)", "(!(name=a))".to_owned()),
        (
            "Name -eq a -and -not (Enabled -eq $true)",
            format!("(&(name=a)(!{}))", uac_off(2)),
        ),
        (
            "Name -eq a -and Surname -eq b -and Title -eq c",
            "(&(name=a)(sn=b)(title=c))".to_owned(),
        ),
        (
            "Name -eq a -or Name -eq b -or Name -eq c",
            "(|(name=a)(name=b)(name=c))".to_owned(),
        ),
        ("{ Name -eq \"john\" }", "(name=john)".to_owned()),
        ("{Name -eq \"john\"}", "(name=john)".to_owned()),
        ("*", "(objectClass=*)".to_owned()),
        ("Surname -ge \"M\"", "(sn>=M)".to_owned()),
        ("Surname -le \"M\"", "(sn<=M)".to_owned()),
        ("Surname -gt \"M\"", "(&(sn>=M)(!(sn=M)))".to_owned()),
        ("Surname -lt \"M\"", "(&(sn<=M)(!(sn=M)))".to_owned()),
        (
            "LogonCount -gt 5",
            "(&(logonCount>=5)(!(logonCount=5)))".to_owned(),
        ),
        ("BadLogonCount -ge 3", "(badPwdCount>=3)".to_owned()),
        ("Description -eq $null", "(!(description=*))".to_owned()),
        ("Description -ne $null", "(description=*)".to_owned()),
        ("Description -like \"*\"", "(description=*)".to_owned()),
        ("Name -eq \"a(b)\"", "(name=a\\28b\\29)".to_owned()),
        ("Name -eq \"a\\b\"", "(name=a\\5cb)".to_owned()),
        ("Name -ceq \"John\"", "(name=John)".to_owned()),
        ("Name -clike \"J*\"", "(name=J*)".to_owned()),
        ("Name -cne \"John\"", "(!(name=John))".to_owned()),
        ("Name -EQ \"John\"", "(name=John)".to_owned()),
        ("name -eq \"x\"", "(name=x)".to_owned()),
        ("Cn -eq \"x\"", "(cn=x)".to_owned()),
        ("msDS-SomeAttr -eq \"x\"", "(msDS-SomeAttr=x)".to_owned()),
        (
            "ServicePrincipalNames -eq \"HTTP/web\"",
            "(servicePrincipalName=HTTP/web)".to_owned(),
        ),
        (
            "MemberOf -recursivematch \"CN=A,DC=x\"",
            "(memberOf:1.2.840.113556.1.4.1941:=CN=A,DC=x)".to_owned(),
        ),
        (
            "UserAccountControl -band 2",
            "(userAccountControl:1.2.840.113556.1.4.803:=2)".to_owned(),
        ),
        (
            "UserAccountControl -bor 2",
            "(userAccountControl:1.2.840.113556.1.4.804:=2)".to_owned(),
        ),
        ("Name -approx \"jon\"", "(name~=jon)".to_owned()),
        (
            "ObjectGUID -eq \"12345678-9abc-def0-1234-56789abcdef0\"",
            "(objectGUID=\\78\\56\\34\\12\\bc\\9a\\f0\\de\\12\\34\\56\\78\\9a\\bc\\de\\f0)"
                .to_owned(),
        ),
        (
            "ObjectSid -eq \"S-1-5-21\"",
            "(objectSid=\\01\\01\\00\\00\\00\\00\\00\\05\\15\\00\\00\\00)".to_owned(),
        ),
        (
            "SID -eq \"S-1-5-21\"",
            "(objectSid=\\01\\01\\00\\00\\00\\00\\00\\05\\15\\00\\00\\00)".to_owned(),
        ),
        ("Name -eq \"O'Brien\"", "(name=O'Brien)".to_owned()),
        ("Name -eq 'O''Brien'", "(name=O'Brien)".to_owned()),
        ("Name -eq \"a*b\"", "(name=a*b)".to_owned()),
        (
            "Name -eq \"\u{105}\u{142}\u{f3}\"",
            "(name=\u{105}\u{142}\u{f3})".to_owned(),
        ),
        ("  Name   -eq   \"x\"  ", "(name=x)".to_owned()),
        ("((Name -eq a))", "(name=a)".to_owned()),
        (
            "Name -eq a -and (Surname -eq b -or Surname -eq c)",
            "(&(name=a)(|(sn=b)(sn=c)))".to_owned(),
        ),
        ("'Name' -eq x", "(name=x)".to_owned()),
        (
            "msExchHideFromAddressLists -eq $true",
            "(msExchHideFromAddressLists=TRUE)".to_owned(),
        ),
    ];
    assert!(cases.len() >= 90, "{} cases", cases.len());
    for (filter, expected) in cases {
        assert_eq!(translate(filter), expected, "filter: {filter}");
    }
}

#[test]
fn variable_filters_translate() {
    let cases = [
        ("Name -eq $n", "(name=john)"),
        ("Surname -eq $user.Surname", "(sn=Smith)"),
        (
            "GivenName -eq $user.GivenName -and Surname -eq $user.Surname",
            "(&(givenName=John)(sn=Smith))",
        ),
        ("Name -eq \"$n*\"", "(name=john*)"),
        ("Name -eq \"$user.Surname-x\"", "(name=Smith-x)"),
        ("Name -like \"*$n*\"", "(name=*john*)"),
        (
            "LogonCount -gt $count",
            "(&(logonCount>=5)(!(logonCount=5)))",
        ),
        ("Manager -eq $boss", "(manager=CN=Boss,DC=corp)"),
        ("Created -ge $d", "(whenCreated>=20261203100000.0Z)"),
        (
            "LastLogonDate -lt $d",
            "(&(lastLogonTimestamp<=134407656000000000)(!(lastLogonTimestamp=134407656000000000)))",
        ),
        (
            "AccountExpirationDate -le $d",
            "(accountExpires<=134407656000000000)",
        ),
        ("Name -eq $nothing", "(!(name=*))"),
    ];
    for (filter, expected) in cases {
        assert_eq!(
            with_variables(filter).unwrap_or_else(|error| error),
            expected,
            "filter: {filter}"
        );
    }
}

#[test]
fn enabled_accepts_a_boolean_variable() {
    let expected = format!("(!({UAC}:=2))");
    assert_eq!(with_variables("Enabled -eq $flag"), Ok(expected));
}

#[test]
fn an_undefined_variable_is_an_error() {
    let error = with_variables("Name -eq $missing").unwrap_err();
    assert!(error.contains("$missing"), "{error}");
}

#[test]
fn a_property_that_a_variable_lacks_is_an_error() {
    let error = with_variables("Name -eq $user.Nothing").unwrap_err();
    assert!(error.contains("Nothing"), "{error}");
}

#[test]
fn invalid_filters_are_errors() {
    let cases = [
        "",
        "   ",
        "Name -eq",
        "Name \"john\"",
        "(Name -eq a",
        "Name -eq a)",
        "Name -eq \"unterminated",
        "Name -foo a",
        "Enabled -gt $true",
        "GroupScope -eq \"Weird\"",
        "GroupCategory -eq \"Odd\"",
        "ObjectGUID -eq \"nonsense\"",
        "ObjectSid -eq \"not-a-sid\"",
        "Name -gt $null",
        "-and Name -eq a",
        "Name -eq a -and",
        "Name -eq $",
        "Name -eq a -and Surname",
    ];
    for filter in cases {
        assert!(
            translate(filter).starts_with("ERROR: "),
            "filter: {filter:?} gave {}",
            translate(filter)
        );
    }
}

#[test]
fn unsupported_operators_name_themselves() {
    for operator in [
        "match",
        "notmatch",
        "in",
        "notin",
        "contains",
        "notcontains",
    ] {
        let result = translate(&format!("Name -{operator} a"));
        assert!(result.contains(&format!("-{operator}")), "{result}");
    }
}

#[test]
fn error_reports_the_position_of_a_missing_value() {
    let error = translate_filter("Name -eq", &no_variables).unwrap_err();
    assert_eq!(error.position, 8);
    assert!(error.message.contains("value"));
}

#[test]
fn error_reports_the_position_of_an_unbalanced_parenthesis() {
    let error = translate_filter("(Name -eq a", &no_variables).unwrap_err();
    assert_eq!(error.position, 11);
    assert!(error.to_string().contains("(at position 11)"));
}

#[test]
fn error_reports_the_position_of_an_unknown_operator() {
    let error = translate_filter("Name -foo a", &no_variables).unwrap_err();
    assert_eq!(error.position, 5);
}

#[test]
fn ldap_attribute_maps_powershell_properties() {
    let cases = [
        ("Name", "name"),
        ("Surname", "sn"),
        ("GivenName", "givenName"),
        ("SamAccountName", "sAMAccountName"),
        ("EmailAddress", "mail"),
        ("Enabled", "userAccountControl"),
        ("givenname", "givenName"),
        ("LastLogonDate", "lastLogonTimestamp"),
        ("ObjectSID", "objectSid"),
        ("SID", "objectSid"),
        ("Office", "physicalDeliveryOfficeName"),
        ("DNSHostName", "dNSHostName"),
        ("OperatingSystem", "operatingSystem"),
        ("whenCreated", "whenCreated"),
        ("customAttribute1", "customAttribute1"),
    ];
    for (property, attribute) in cases {
        assert_eq!(ldap_attribute(property), attribute, "{property}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
