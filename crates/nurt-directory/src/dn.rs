// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::dn
// Responsibility:   Distinguished names: escaping, splitting, parents and the conversion between domain names and base names.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Distinguished names: escaping, splitting, parents and the conversion
//! between domain names and base names.
//!
//! The rules are those of RFC 4514. A value that a program writes into a
//! distinguished name goes through [`escape_rdn_value`], so a name such as
//! `Smith, John` cannot change the structure of the name.

use nurt_contracts::error::{Error, ErrorCode, Result};

/// Longest distinguished name that the module accepts, in characters.
pub const MAX_DN_LENGTH: usize = 2_048;

fn invalid(dn: &str, problem: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{dn}` is not a distinguished name: {problem}"),
    )
    .with_found(dn)
}

/// Escapes a value for use in a relative distinguished name.
///
/// ```
/// use nurt_directory::dn::escape_rdn_value;
///
/// assert_eq!(escape_rdn_value("Smith, John"), "Smith\\, John");
/// assert_eq!(escape_rdn_value("#1 team"), "\\#1 team");
/// assert_eq!(escape_rdn_value("end "), "end\\ ");
/// ```
#[must_use]
pub fn escape_rdn_value(value: &str) -> String {
    let last = value.chars().count().saturating_sub(1);
    let mut out = String::with_capacity(value.len() + 4);
    for (index, c) in value.chars().enumerate() {
        match c {
            '"' | '+' | ',' | ';' | '<' | '>' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '#' | ' ' if index == 0 => {
                out.push('\\');
                out.push(c);
            }
            ' ' if index == last => {
                out.push('\\');
                out.push(c);
            }
            '\0' => out.push_str("\\00"),
            _ => out.push(c),
        }
    }
    out
}

/// Escapes a value for use in an LDAP search filter (RFC 4515); the
/// characters `*`, `(`, `)`, `\` and NUL become `\hh` sequences.
///
/// ```
/// use nurt_directory::dn::escape_filter_value;
///
/// assert_eq!(escape_filter_value("a*(b)"), "a\\2a\\28b\\29");
/// ```
#[must_use]
pub fn escape_filter_value(value: &str) -> String {
    escape_filter(value, false)
}

/// Escapes a value for a search filter but keeps `*` as the wildcard.
///
/// ```
/// use nurt_directory::dn::escape_filter_pattern;
///
/// assert_eq!(escape_filter_pattern("sales-*(x)"), "sales-*\\28x\\29");
/// ```
#[must_use]
pub fn escape_filter_pattern(value: &str) -> String {
    escape_filter(value, true)
}

fn escape_filter(value: &str, keep_wildcard: bool) -> String {
    let mut out = String::with_capacity(value.len() + 4);
    for c in value.chars() {
        match c {
            '*' if keep_wildcard => out.push('*'),
            '*' => out.push_str("\\2a"),
            '(' => out.push_str("\\28"),
            ')' => out.push_str("\\29"),
            '\\' => out.push_str("\\5c"),
            '\0' => out.push_str("\\00"),
            _ => out.push(c),
        }
    }
    out
}

/// Splits a distinguished name into its relative names at the commas that
/// are not escaped. The empty name (the root of the server) gives no parts.
///
/// # Errors
///
/// `E_INVALID_VALUE` when a part has no attribute type, no `=`, an escape
/// without a character, or when the name is longer than [`MAX_DN_LENGTH`].
///
/// ```
/// use nurt_directory::dn::split;
///
/// let parts = split("CN=Smith\\, John,OU=Staff,DC=corp,DC=example").unwrap();
/// assert_eq!(parts, ["CN=Smith\\, John", "OU=Staff", "DC=corp", "DC=example"]);
/// assert!(split("OU=Staff,broken").is_err());
/// ```
pub fn split(dn: &str) -> Result<Vec<String>> {
    if dn.chars().count() > MAX_DN_LENGTH {
        return Err(invalid(dn, "the name is too long"));
    }
    if dn.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut chars = dn.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                current.push(c);
                match chars.next() {
                    Some(next) => current.push(next),
                    None => return Err(invalid(dn, "an escape ends the name")),
                }
            }
            ',' => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    parts.push(current);
    for part in &parts {
        check_rdn(dn, part)?;
    }
    Ok(parts)
}

fn check_rdn(dn: &str, part: &str) -> Result<()> {
    let Some((attribute, _)) = part.split_once('=') else {
        return Err(invalid(dn, &format!("`{part}` has no `=`")));
    };
    let attribute = attribute.trim();
    let mut chars = attribute.chars();
    let well_formed = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'));
    if well_formed {
        Ok(())
    } else {
        Err(invalid(
            dn,
            &format!("`{attribute}` is not an attribute type"),
        ))
    }
}

/// Whether `text` is a well-formed, non-empty distinguished name.
///
/// ```
/// use nurt_directory::dn::is_distinguished_name;
///
/// assert!(is_distinguished_name("CN=Alice,DC=corp,DC=example"));
/// assert!(!is_distinguished_name("alice"));
/// ```
#[must_use]
pub fn is_distinguished_name(text: &str) -> bool {
    split(text).is_ok_and(|parts| !parts.is_empty())
}

/// The parent of `dn`: the name without its first relative name.
///
/// # Errors
///
/// The error of [`split`], and `E_INVALID_VALUE` for the empty name.
///
/// ```
/// use nurt_directory::dn::parent;
///
/// assert_eq!(parent("CN=a,OU=b,DC=c").unwrap(), "OU=b,DC=c");
/// assert_eq!(parent("DC=c").unwrap(), "");
/// ```
pub fn parent(dn: &str) -> Result<String> {
    let parts = split(dn)?;
    if parts.is_empty() {
        return Err(invalid(dn, "the name is empty"));
    }
    Ok(parts[1..].join(","))
}

/// The first relative name of `dn` as the attribute type and the value, both
/// as written (the value keeps its escapes).
///
/// # Errors
///
/// The error of [`split`], and `E_INVALID_VALUE` for the empty name.
///
/// ```
/// use nurt_directory::dn::rdn;
///
/// let (attribute, value) = rdn("OU=Staff\\, East,DC=c").unwrap();
/// assert_eq!(attribute, "OU");
/// assert_eq!(value, "Staff\\, East");
/// ```
pub fn rdn(dn: &str) -> Result<(String, String)> {
    let parts = split(dn)?;
    let Some(first) = parts.first() else {
        return Err(invalid(dn, "the name is empty"));
    };
    let (attribute, value) = first
        .split_once('=')
        .ok_or_else(|| invalid(dn, "the first part has no `=`"))?;
    Ok((attribute.trim().to_owned(), value.to_owned()))
}

/// Joins a relative name and a parent into a distinguished name.
///
/// ```
/// use nurt_directory::dn::join;
///
/// assert_eq!(join("CN=a", "OU=b,DC=c"), "CN=a,OU=b,DC=c");
/// assert_eq!(join("DC=c", ""), "DC=c");
/// ```
#[must_use]
pub fn join(rdn: &str, parent: &str) -> String {
    if parent.is_empty() {
        rdn.to_owned()
    } else {
        format!("{rdn},{parent}")
    }
}

/// Removes the escapes of a value of a relative name: `\,` becomes `,` and
/// `\hh` becomes the byte with that value.
///
/// ```
/// use nurt_directory::dn::unescape;
///
/// assert_eq!(unescape("Smith\\, John"), "Smith, John");
/// assert_eq!(unescape("a\\2cb"), "a,b");
/// ```
#[must_use]
pub fn unescape(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'\\' && at + 1 < bytes.len() {
            // Two hex digits only: `from_str_radix` would also read `+b`.
            let pair = bytes
                .get(at + 1..at + 3)
                .filter(|digits| digits.iter().all(u8::is_ascii_hexdigit))
                .and_then(|digits| std::str::from_utf8(digits).ok())
                .and_then(|digits| u8::from_str_radix(digits, 16).ok());
            if let Some(byte) = pair {
                out.push(byte);
                at += 3;
            } else {
                out.push(bytes[at + 1]);
                at += 2;
            }
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The DNS name of the domain of a base name: `DC=corp,DC=example,DC=com`
/// gives `corp.example.com`; `None` when the name has no domain component.
///
/// ```
/// use nurt_directory::dn::domain_of;
///
/// assert_eq!(domain_of("OU=a,DC=corp,DC=example"), Some("corp.example".to_owned()));
/// assert_eq!(domain_of("OU=a"), None);
/// ```
#[must_use]
pub fn domain_of(dn: &str) -> Option<String> {
    let parts = split(dn).ok()?;
    let labels: Vec<String> = parts
        .iter()
        .filter_map(|part| part.split_once('='))
        .filter(|(attribute, _)| attribute.trim().eq_ignore_ascii_case("dc"))
        .map(|(_, value)| unescape(value))
        .collect();
    if labels.is_empty() {
        None
    } else {
        Some(labels.join("."))
    }
}

/// The base name of a DNS domain: `corp.example.com` gives
/// `DC=corp,DC=example,DC=com`.
///
/// # Errors
///
/// `E_INVALID_VALUE` when a label is empty or has a character that a host
/// name does not allow.
///
/// ```
/// use nurt_directory::dn::base_of_domain;
///
/// assert_eq!(base_of_domain("corp.example.com").unwrap(), "DC=corp,DC=example,DC=com");
/// assert!(base_of_domain("corp..com").is_err());
/// ```
pub fn base_of_domain(domain: &str) -> Result<String> {
    let mut parts = Vec::new();
    for label in domain.trim().trim_end_matches('.').split('.') {
        let well_formed = !label.is_empty()
            && label.len() <= 63
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !well_formed {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!("`{domain}` is not a DNS domain name"),
            )
            .with_found(domain));
        }
        parts.push(format!("DC={label}"));
    }
    Ok(parts.join(","))
}

/// Whether `dn` equals `ancestor` or lies below it, compared without regard
/// to case and to spaces around the commas.
///
/// ```
/// use nurt_directory::dn::is_within;
///
/// assert!(is_within("CN=a,OU=b,DC=c", "ou=b, dc=c"));
/// assert!(!is_within("CN=a,OU=b,DC=c", "OU=x,DC=c"));
/// ```
#[must_use]
pub fn is_within(dn: &str, ancestor: &str) -> bool {
    let normalize = |text: &str| -> Option<Vec<String>> {
        split(text).ok().map(|parts| {
            parts
                .iter()
                .map(|part| {
                    part.split_once('=').map_or_else(
                        || part.trim().to_lowercase(),
                        |(attribute, value)| {
                            format!(
                                "{}={}",
                                attribute.trim().to_lowercase(),
                                value.trim().to_lowercase()
                            )
                        },
                    )
                })
                .collect()
        })
    };
    match (normalize(dn), normalize(ancestor)) {
        (Some(child), Some(root)) if child.len() >= root.len() => {
            child[child.len() - root.len()..] == root[..]
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rdn_values_are_escaped_and_unescaped_symmetrically() {
        for value in [
            "plain",
            "Smith, John",
            "a+b",
            "x;y",
            "<z>",
            "q\"q",
            "back\\slash",
        ] {
            let escaped = escape_rdn_value(value);
            assert_eq!(unescape(&escaped), value, "{escaped}");
        }
        assert_eq!(escape_rdn_value(" lead"), "\\ lead");
        assert_eq!(escape_rdn_value("trail "), "trail\\ ");
        assert_eq!(escape_rdn_value(" "), "\\ ");
    }

    #[test]
    fn filter_values_hide_the_special_characters() {
        assert_eq!(escape_filter_value("*)(uid=*"), "\\2a\\29\\28uid=\\2a");
        assert_eq!(escape_filter_pattern("*)(uid=*"), "*\\29\\28uid=*");
        assert_eq!(escape_filter_value("a\\b"), "a\\5cb");
    }

    #[test]
    fn splitting_respects_escaped_commas() {
        let parts = split("CN=Doe\\, Jane,OU=Staff,DC=corp,DC=example").unwrap();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], "CN=Doe\\, Jane");
        assert!(split("").unwrap().is_empty());
        assert!(split("CN=a,").is_err());
        assert!(split("CN=a\\").is_err());
        assert!(split("=a").is_err());
    }

    #[test]
    fn parent_and_rdn_follow_the_first_part() {
        let dn = "CN=Doe\\, Jane,OU=Staff,DC=corp";
        assert_eq!(parent(dn).unwrap(), "OU=Staff,DC=corp");
        let (attribute, value) = rdn(dn).unwrap();
        assert_eq!(attribute, "CN");
        assert_eq!(unescape(&value), "Doe, Jane");
        assert!(parent("").is_err());
    }

    #[test]
    fn domains_and_bases_convert_both_ways() {
        let base = base_of_domain("corp.example.com.").unwrap();
        assert_eq!(base, "DC=corp,DC=example,DC=com");
        assert_eq!(domain_of(&base).unwrap(), "corp.example.com");
        assert!(base_of_domain("").is_err());
        assert!(base_of_domain("a b.com").is_err());
    }

    #[test]
    fn containment_ignores_case_and_spaces() {
        assert!(is_within("CN=a,OU=b,DC=c", "OU=B, DC=C"));
        assert!(is_within("DC=c", "DC=c"));
        assert!(!is_within("DC=c", "OU=b,DC=c"));
    }

    #[test]
    fn hex_escapes_decode_to_bytes() {
        assert_eq!(unescape("a\\2Cb"), "a,b");
        assert_eq!(unescape("\\c3\\a9"), "\u{e9}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
