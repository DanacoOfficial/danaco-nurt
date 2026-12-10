// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::filter
// Responsibility:   LDAP search filters: building from escaped values, parsing and checking the text of a filter.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! LDAP search filters: building from escaped values, parsing and checking
//! the text of a filter.
//!
//! A filter that a user writes is parsed against the grammar of RFC 4515
//! before it is sent, so a malformed filter fails on the machine of the user
//! with the position of the problem and never reaches the server. Filters
//! that the commands build themselves use [`equals`], [`and`] and [`or`],
//! which escape every value.

use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::dn::{escape_filter_pattern, escape_filter_value};

/// Builder of a comparison node from an attribute and a value.
type NodeBuilder = fn(String, Vec<u8>) -> Node;

/// Deepest nesting of a filter that the check accepts.
pub const MAX_DEPTH: usize = 32;

/// Longest filter that the check accepts, in bytes.
pub const MAX_LENGTH: usize = 8_192;

/// Matching rule of a bitwise AND on an integer attribute.
pub const BIT_AND: &str = "1.2.840.113556.1.4.803";

/// Matching rule of a search through nested group membership.
pub const IN_CHAIN: &str = "1.2.840.113556.1.4.1941";

/// `(attribute=value)` with the value escaped.
///
/// ```
/// use nurt_directory::filter::equals;
///
/// assert_eq!(equals("cn", "a*b"), "(cn=a\\2ab)");
/// ```
/// The example shows the use of `equals`.
#[must_use]
pub fn equals(attribute: &str, value: &str) -> String {
    format!("({attribute}={})", escape_filter_value(value))
}

/// `(attribute=pattern)` where `*` in the pattern is a wildcard.
///
/// ```
/// use nurt_directory::filter::matches;
///
/// assert_eq!(matches("cn", "sales-*"), "(cn=sales-*)");
/// ```
/// The example shows the use of `matches`.
#[must_use]
pub fn matches(attribute: &str, pattern: &str) -> String {
    format!("({attribute}={})", escape_filter_pattern(pattern))
}

/// `(attribute:rule:=value)` with the value escaped.
///
/// ```
/// use nurt_directory::filter::{BIT_AND, extensible};
///
/// assert_eq!(
///     extensible("userAccountControl", BIT_AND, "2"),
///     "(userAccountControl:1.2.840.113556.1.4.803:=2)"
/// );
/// ```
/// The example shows the use of `extensible`.
#[must_use]
pub fn extensible(attribute: &str, rule: &str, value: &str) -> String {
    format!("({attribute}:{rule}:={})", escape_filter_value(value))
}

/// The conjunction of the filters; one filter is returned as it is and no
/// filter gives the filter that matches every object.
///
/// ```
/// use nurt_directory::filter::and;
///
/// assert_eq!(and(&["(a=1)".to_owned(), "(b=2)".to_owned()]), "(&(a=1)(b=2))");
/// assert_eq!(and(&[]), "(objectClass=*)");
/// ```
/// The example shows the use of `and`.
#[must_use]
pub fn and(parts: &[String]) -> String {
    match parts {
        [] => "(objectClass=*)".to_owned(),
        [only] => only.clone(),
        _ => format!("(&{})", parts.concat()),
    }
}

/// The disjunction of the filters; one filter is returned as it is.
///
/// ```
/// use nurt_directory::filter::or;
///
/// assert_eq!(or(&["(a=1)".to_owned(), "(b=2)".to_owned()]), "(|(a=1)(b=2))");
/// ```
/// The example shows the use of `or`.
#[must_use]
pub fn or(parts: &[String]) -> String {
    match parts {
        [] => "(!(objectClass=*))".to_owned(),
        [only] => only.clone(),
        _ => format!("(|{})", parts.concat()),
    }
}

/// `(!filter)`.
///
/// ```
/// use nurt_directory::filter::not;
///
/// assert_eq!(not("(a=1)"), "(!(a=1))");
/// ```
/// The example shows the use of `not`.
#[must_use]
pub fn not(part: &str) -> String {
    format!("(!{part})")
}

/// Syntax tree of a filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// All of the filters.
    And(Vec<Node>),
    /// Any of the filters.
    Or(Vec<Node>),
    /// The filter does not match.
    Not(Box<Node>),
    /// The attribute has a value: `(attribute=*)`.
    Present(String),
    /// The attribute has the value: `(attribute=value)`.
    Equal(String, Vec<u8>),
    /// The attribute has a value of the form `initial*any*final`; the parts
    /// between the stars, the first and the last possibly empty.
    Substring(String, Vec<Vec<u8>>),
    /// The attribute is greater than or equal to the value.
    GreaterOrEqual(String, Vec<u8>),
    /// The attribute is less than or equal to the value.
    LessOrEqual(String, Vec<u8>),
    /// The attribute sounds like the value.
    Approximate(String, Vec<u8>),
    /// Match by a rule: `(attribute:dn:rule:=value)`.
    Extensible {
        /// Attribute, absent in `(:rule:=value)`.
        attribute: Option<String>,
        /// Matching rule, absent when the default rule of the attribute is used.
        rule: Option<String>,
        /// The attributes of the distinguished name take part in the match.
        dn_attributes: bool,
        /// Value to match.
        value: Vec<u8>,
    },
}

/// Creates the error of a filter problem at the position.
fn problem(filter: &str, at: usize, text: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{filter}` is not an LDAP filter: {text} at byte {at}"),
    )
    .with_found(filter)
    .with_detail("position", serde_json::Value::from(at))
}

/// Checks the text of a filter against the grammar of RFC 4515.
///
/// # Errors
///
/// `E_INVALID_VALUE` with the byte position of the first problem: an
/// unbalanced parenthesis, an empty set, a missing attribute or operator, an
/// unescaped special character in a value, a `\` not followed by two
/// hexadecimal digits, nesting deeper than [`MAX_DEPTH`] or a filter longer
/// than [`MAX_LENGTH`].
///
/// ```
/// use nurt_directory::filter::validate;
///
/// assert!(validate("(&(objectClass=user)(|(cn=a*)(mail=*@x.org)))").is_ok());
/// assert!(validate("(cn=a").is_err());
/// assert!(validate("(cn=a)(sn=b)").is_err());
/// assert!(validate("(cn=(a))").is_err());
/// ```
/// The example shows the use of `validate`.
pub fn validate(filter: &str) -> Result<()> {
    parse(filter).map(|_| ())
}

/// Parses the text of a filter.
///
/// # Errors
///
/// The errors of [`validate`].
///
/// ```
/// use nurt_directory::filter::{Node, parse};
///
/// let node = parse("(&(cn=a)(!(sn=b)))").unwrap();
/// assert!(matches!(node, Node::And(parts) if parts.len() == 2));
/// assert_eq!(parse("(cn=*)").unwrap(), Node::Present("cn".to_owned()));
/// ```
/// The example shows the use of `parse`.
pub fn parse(filter: &str) -> Result<Node> {
    if filter.len() > MAX_LENGTH {
        return Err(problem(filter, MAX_LENGTH, "the filter is too long"));
    }
    let mut parser = Parser {
        text: filter,
        bytes: filter.as_bytes(),
        at: 0,
        depth: 0,
    };
    let node = parser.filter()?;
    if parser.at != parser.bytes.len() {
        return Err(problem(filter, parser.at, "text follows the filter"));
    }
    Ok(node)
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    depth: usize,
}

impl Parser<'_> {
    /// Creates the error at the current position of the parser.
    fn fail(&self, text: &str) -> Error {
        problem(self.text, self.at, text)
    }

    /// Returns the current byte without consuming it.
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// Consumes the expected byte or fails with an error at the position.
    fn expect_byte(&mut self, byte: u8) -> Result<()> {
        if self.peek() == Some(byte) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.fail(&format!("expected `{}`", char::from(byte))))
        }
    }

    /// Parses a parenthesised filter.
    fn filter(&mut self) -> Result<Node> {
        self.expect_byte(b'(')?;
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.fail("the filter is nested too deeply"));
        }
        let node = match self.peek() {
            Some(operator @ (b'&' | b'|')) => {
                self.at += 1;
                let mut parts = Vec::new();
                while self.peek() == Some(b'(') {
                    parts.push(self.filter()?);
                }
                if parts.is_empty() {
                    return Err(self.fail("the set has no filter"));
                }
                if operator == b'&' {
                    Node::And(parts)
                } else {
                    Node::Or(parts)
                }
            }
            Some(b'!') => {
                self.at += 1;
                Node::Not(Box::new(self.filter()?))
            }
            Some(_) => self.item()?,
            None => return Err(self.fail("the filter ends")),
        };
        self.expect_byte(b')')?;
        self.depth -= 1;
        Ok(node)
    }

    /// Parses a single comparison of the filter.
    fn item(&mut self) -> Result<Node> {
        let start = self.at;
        while let Some(byte) = self.peek() {
            if byte == b'=' || byte == b'(' || byte == b')' {
                break;
            }
            self.at += 1;
        }
        if self.peek() != Some(b'=') {
            return Err(self.fail("expected `=`"));
        }
        let description = self.text[start..self.at].to_owned();
        self.at += 1;
        let segments = self.value()?;
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ';' | '_');
        let comparisons: [(char, NodeBuilder); 3] = [
            ('~', Node::Approximate),
            ('>', Node::GreaterOrEqual),
            ('<', Node::LessOrEqual),
        ];
        for (suffix, build) in comparisons {
            if let Some(attribute) = description.strip_suffix(suffix) {
                self.check_attribute(start, attribute, allowed)?;
                return Ok(build(attribute.to_owned(), segments.concat()));
            }
        }
        if let Some(rest) = description.strip_suffix(':') {
            return self.extensible(start, rest, segments.concat());
        }
        self.check_attribute(start, &description, allowed)?;
        Ok(match segments.as_slice() {
            [only] => Node::Equal(description, only.clone()),
            [first, last] if first.is_empty() && last.is_empty() => Node::Present(description),
            _ => Node::Substring(description, segments),
        })
    }

    /// Checks the attribute name of the filter.
    fn check_attribute(
        &self,
        start: usize,
        attribute: &str,
        allowed: impl Fn(char) -> bool,
    ) -> Result<()> {
        if attribute.is_empty() {
            return Err(problem(self.text, start, "the attribute is missing"));
        }
        if attribute.chars().all(allowed) {
            Ok(())
        } else {
            Err(problem(
                self.text,
                start,
                "the attribute has a character that is not allowed",
            ))
        }
    }

    /// Parses an extensible match of the filter.
    fn extensible(&self, start: usize, description: &str, value: Vec<u8>) -> Result<Node> {
        let mut attribute = None;
        let mut rule = None;
        let mut dn_attributes = false;
        for (index, part) in description.split(':').enumerate() {
            let well_formed = part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ';' | '_'));
            if !well_formed {
                return Err(problem(
                    self.text,
                    start,
                    "the matching rule has a character that is not allowed",
                ));
            }
            if index == 0 && !part.is_empty() {
                attribute = Some(part.to_owned());
            } else if part.eq_ignore_ascii_case("dn") && !dn_attributes && index > 0 {
                dn_attributes = true;
            } else if !part.is_empty() {
                rule = Some(part.to_owned());
            }
        }
        if attribute.is_none() && rule.is_none() {
            return Err(problem(self.text, start, "the attribute is missing"));
        }
        Ok(Node::Extensible {
            attribute,
            rule,
            dn_attributes,
            value,
        })
    }

    /// Reads a value up to the closing parenthesis, split at the stars and
    /// with the `\hh` escapes decoded.
    fn value(&mut self) -> Result<Vec<Vec<u8>>> {
        let mut segments: Vec<Vec<u8>> = vec![Vec::new()];
        loop {
            match self.peek() {
                Some(b')') => return Ok(segments),
                Some(b'(') => return Err(self.fail("`(` in a value must be written `\\28`")),
                Some(0) => return Err(self.fail("NUL in a value must be written `\\00`")),
                Some(b'*') => {
                    segments.push(Vec::new());
                    self.at += 1;
                }
                Some(b'\\') => {
                    let pair = self
                        .bytes
                        .get(self.at + 1..self.at + 3)
                        .and_then(|digits| std::str::from_utf8(digits).ok())
                        .and_then(|digits| u8::from_str_radix(digits, 16).ok());
                    let Some(byte) = pair else {
                        return Err(self.fail("`\\` must be followed by two hexadecimal digits"));
                    };
                    if let Some(last) = segments.last_mut() {
                        last.push(byte);
                    }
                    self.at += 3;
                }
                Some(byte) => {
                    if let Some(last) = segments.last_mut() {
                        last.push(byte);
                    }
                    self.at += 1;
                }
                None => return Err(self.fail("the filter ends inside a value")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: builders escape values.
    #[test]
    fn builders_escape_values() {
        assert_eq!(
            equals("sAMAccountName", "a)(b"),
            "(sAMAccountName=a\\29\\28b)"
        );
        assert_eq!(matches("cn", "a*(b"), "(cn=a*\\28b)");
        assert_eq!(and(&[equals("a", "1")]), "(a=1)");
        assert_eq!(or(&[equals("a", "1"), equals("b", "2")]), "(|(a=1)(b=2))");
        assert_eq!(not("(a=1)"), "(!(a=1))");
    }

    /// Covers the case: valid filters pass.
    #[test]
    fn valid_filters_pass() {
        for filter in [
            "(objectClass=*)",
            "(&(objectCategory=person)(objectClass=user))",
            "(|(cn=a*)(sn=b)(mail=*@x))",
            "(!(userAccountControl:1.2.840.113556.1.4.803:=2))",
            "(memberOf:1.2.840.113556.1.4.1941:=CN=g,DC=x)",
            "(lastLogonTimestamp>=132000000000000000)",
            "(cn~=smith)",
            "(cn=a\\28b\\29)",
            "(description=)",
        ] {
            assert!(validate(filter).is_ok(), "{filter}");
        }
    }

    /// Covers the case: invalid filters report a position.
    #[test]
    fn invalid_filters_report_a_position() {
        for filter in [
            "",
            "cn=a",
            "(cn=a",
            "(cn=a))",
            "(cn=a)(cn=b)",
            "(&)",
            "(&(cn=a)",
            "(=a)",
            "(cn)",
            "(cn=(a))",
            "(cn=a\\zz)",
            "(cn=a\\2)",
            "(c n=a)",
            "(:=a)",
        ] {
            let error = validate(filter).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{filter}");
        }
    }

    /// Covers the case: nesting is limited.
    #[test]
    fn nesting_is_limited() {
        let deep = format!(
            "{}(a=1){}",
            "(!".repeat(MAX_DEPTH + 1),
            ")".repeat(MAX_DEPTH + 1)
        );
        assert!(validate(&deep).is_err());
        let fine = format!(
            "{}(a=1){}",
            "(!".repeat(MAX_DEPTH - 1),
            ")".repeat(MAX_DEPTH - 1)
        );
        assert!(validate(&fine).is_ok());
    }

    /// Covers the case: the tree keeps the structure of the filter.
    #[test]
    fn the_tree_keeps_the_structure_of_the_filter() {
        assert_eq!(
            parse("(cn=a*b*c)").unwrap(),
            Node::Substring(
                "cn".to_owned(),
                vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()]
            )
        );
        assert_eq!(
            parse("(cn=a\\2ab)").unwrap(),
            Node::Equal("cn".to_owned(), b"a*b".to_vec())
        );
        assert_eq!(
            parse("(memberOf:1.2.840.113556.1.4.1941:=g)").unwrap(),
            Node::Extensible {
                attribute: Some("memberOf".to_owned()),
                rule: Some(IN_CHAIN.to_owned()),
                dn_attributes: false,
                value: b"g".to_vec(),
            }
        );
        assert_eq!(
            parse("(:dn:2.4.6:=x)").unwrap(),
            Node::Extensible {
                attribute: None,
                rule: Some("2.4.6".to_owned()),
                dn_attributes: true,
                value: b"x".to_vec(),
            }
        );
        assert_eq!(
            parse("(age>=18)").unwrap(),
            Node::GreaterOrEqual("age".to_owned(), b"18".to_vec())
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
