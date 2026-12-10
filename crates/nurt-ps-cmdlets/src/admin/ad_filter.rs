// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::ad_filter
// Responsibility:   Translation of the -Filter language of the ActiveDirectory cmdlets to LDAP filters.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the `-Filter` language of the ActiveDirectory cmdlets to
//! LDAP filters (RFC 4515).
//!
//! The language is the PowerShell expression language restricted to
//! comparisons of a property with a value, joined by `-and`, `-or` and
//! `-not`:
//!
//! ```text
//! Name -like "john*" -and Enabled -eq $true
//! (Surname -eq $last) -or (GivenName -eq $user.GivenName)
//! ```
//!
//! Operators: `-eq -ne -like -notlike -gt -ge -lt -le -approx
//! -recursivematch -band -bor` and the case-sensitive forms `-ceq -cne
//! -clike -cnotlike`. `-and` binds tighter than `-or`; `-not` and `!` bind
//! tighter than `-and`. Values are quoted texts (`'…'` or `"…"`), numbers,
//! `$true`, `$false`, `$null`, variables (`$x`, `$x.Prop`) and bare words.
//! Variables are resolved by the function given to [`translate_filter`], in
//! the session through `CallContext::get_variable`. A double-quoted text
//! expands `$name` and `$name.Prop`.
//!
//! Property names of PowerShell become LDAP attributes (`Surname` becomes
//! `sn`); properties that stand for a bit of `userAccountControl` or
//! `groupType` become a bitwise match (`Enabled -eq $true` becomes
//! `(!(userAccountControl:1.2.840.113556.1.4.803:=2))`). A property that has
//! no PowerShell name is taken as an LDAP attribute.

use std::fmt;

use nurt_ps_runtime::Value;

use super::support::property;

/// Error of a filter that cannot be translated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterError {
    /// What is wrong.
    pub message: String,
    /// Offset of the offending element in the filter text, in characters.
    pub position: usize,
}

impl fmt::Display for FilterError {
    /// Writes the filter error with its position to the formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at position {})", self.message, self.position)
    }
}

impl std::error::Error for FilterError {}

/// Builds the filter error with the message and the position.
fn error<T>(message: impl Into<String>, position: usize) -> Result<T, FilterError> {
    Err(FilterError {
        message: message.into(),
        position,
    })
}

/// Object identifier of the matching rule for a bitwise AND.
const BIT_AND: &str = "1.2.840.113556.1.4.803";
/// Object identifier of the matching rule for a bitwise OR.
const BIT_OR: &str = "1.2.840.113556.1.4.804";
/// Object identifier of the matching rule that follows nested groups.
const IN_CHAIN: &str = "1.2.840.113556.1.4.1941";
/// 100-nanosecond ticks between 0001-01-01 and 1601-01-01.
const FILETIME_EPOCH_TICKS: i64 = 504_911_232_000_000_000;

/// Attributes that hold a Windows file time.
const FILETIME_ATTRIBUTES: &[&str] = &[
    "accountExpires",
    "lastLogon",
    "lastLogonTimestamp",
    "pwdLastSet",
    "badPasswordTime",
    "lockoutTime",
];

/// Properties of PowerShell and the LDAP attributes they stand for, with the
/// property name in lower case.
const ATTRIBUTES: &[(&str, &str)] = &[
    ("name", "name"),
    ("cn", "cn"),
    ("objectclass", "objectClass"),
    ("objectcategory", "objectCategory"),
    ("samaccountname", "sAMAccountName"),
    ("samaccounttype", "sAMAccountType"),
    ("givenname", "givenName"),
    ("surname", "sn"),
    ("sn", "sn"),
    ("initials", "initials"),
    ("userprincipalname", "userPrincipalName"),
    ("displayname", "displayName"),
    ("description", "description"),
    ("emailaddress", "mail"),
    ("mail", "mail"),
    ("department", "department"),
    ("division", "division"),
    ("title", "title"),
    ("company", "company"),
    ("manager", "manager"),
    ("managedby", "managedBy"),
    ("memberof", "memberOf"),
    ("member", "member"),
    ("distinguishedname", "distinguishedName"),
    ("objectguid", "objectGUID"),
    ("objectsid", "objectSid"),
    ("sid", "objectSid"),
    ("accountexpirationdate", "accountExpires"),
    ("lastlogondate", "lastLogonTimestamp"),
    ("lastlogon", "lastLogon"),
    ("whencreated", "whenCreated"),
    ("whenchanged", "whenChanged"),
    ("created", "whenCreated"),
    ("modified", "whenChanged"),
    ("passwordlastset", "pwdLastSet"),
    ("badpasswordtime", "badPasswordTime"),
    ("logoncount", "logonCount"),
    ("badlogoncount", "badPwdCount"),
    ("operatingsystem", "operatingSystem"),
    ("operatingsystemversion", "operatingSystemVersion"),
    ("dnshostname", "dNSHostName"),
    ("office", "physicalDeliveryOfficeName"),
    ("city", "l"),
    ("state", "st"),
    ("country", "c"),
    ("postalcode", "postalCode"),
    ("streetaddress", "streetAddress"),
    ("officephone", "telephoneNumber"),
    ("mobilephone", "mobile"),
    ("homephone", "homePhone"),
    ("fax", "facsimileTelephoneNumber"),
    ("employeeid", "employeeID"),
    ("employeenumber", "employeeNumber"),
    ("profilepath", "profilePath"),
    ("homedirectory", "homeDirectory"),
    ("homedrive", "homeDrive"),
    ("scriptpath", "scriptPath"),
    ("primarygroupid", "primaryGroupID"),
    ("useraccountcontrol", "userAccountControl"),
    ("serviceprincipalnames", "servicePrincipalName"),
    ("serviceprincipalname", "servicePrincipalName"),
    ("userworkstations", "userWorkstations"),
    ("admincount", "adminCount"),
    ("location", "location"),
];

/// Properties that are one bit of an attribute: the attribute, the bit and
/// whether the property is true when the bit is set.
const BIT_PROPERTIES: &[(&str, &str, u64, bool)] = &[
    ("enabled", "userAccountControl", 2, false),
    ("passwordneverexpires", "userAccountControl", 65_536, true),
    ("passwordnotrequired", "userAccountControl", 32, true),
    ("trustedfordelegation", "userAccountControl", 524_288, true),
    (
        "trustedtoauthfordelegation",
        "userAccountControl",
        16_777_216,
        true,
    ),
    (
        "smartcardlogonrequired",
        "userAccountControl",
        262_144,
        true,
    ),
    (
        "doesnotrequirepreauth",
        "userAccountControl",
        4_194_304,
        true,
    ),
    ("usedeseyonly", "userAccountControl", 2_097_152, true),
    (
        "allowreversiblepasswordencryption",
        "userAccountControl",
        128,
        true,
    ),
    ("accountnotdelegated", "userAccountControl", 1_048_576, true),
    ("homedirrequired", "userAccountControl", 8, true),
    (
        "passwordexpired",
        "msDS-User-Account-Control-Computed",
        8_388_608,
        true,
    ),
];

/// The LDAP attribute that a property of a PowerShell object stands for; a
/// name without a PowerShell meaning is returned unchanged.
#[must_use]
pub fn ldap_attribute(property: &str) -> String {
    let lower = property.to_ascii_lowercase();
    if let Some((_, attribute)) = ATTRIBUTES.iter().find(|(name, _)| *name == lower) {
        return (*attribute).to_owned();
    }
    if let Some((_, attribute, _, _)) = BIT_PROPERTIES.iter().find(|(name, ..)| *name == lower) {
        return (*attribute).to_owned();
    }
    property.to_owned()
}

/// How a property of a filter is matched.
enum Mapped {
    /// An attribute compared with a value.
    Attribute(String),
    /// A bit of an attribute.
    Bit {
        attribute: &'static str,
        bit: u64,
        on_when_true: bool,
    },
    /// `LockedOut`.
    Locked,
    /// `GroupScope`.
    GroupScope,
    /// `GroupCategory`.
    GroupCategory,
}

/// Maps the property name of the filter to the directory attribute.
fn map_property(name: &str) -> Mapped {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "lockedout" => return Mapped::Locked,
        "groupscope" => return Mapped::GroupScope,
        "groupcategory" => return Mapped::GroupCategory,
        _ => {}
    }
    if let Some((_, attribute, bit, on_when_true)) = BIT_PROPERTIES
        .iter()
        .find(|(property, ..)| *property == lower)
    {
        return Mapped::Bit {
            attribute,
            bit: *bit,
            on_when_true: *on_when_true,
        };
    }
    Mapped::Attribute(ldap_attribute(name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Eq,
    Ne,
    Like,
    NotLike,
    Gt,
    Ge,
    Lt,
    Le,
    Approx,
    RecursiveMatch,
    BitAnd,
    BitOr,
}

/// Returns the comparison operator of the word.
fn comparison_operator(word: &str) -> Option<Op> {
    match word {
        "eq" | "ceq" | "ieq" => Some(Op::Eq),
        "ne" | "cne" | "ine" => Some(Op::Ne),
        "like" | "clike" | "ilike" => Some(Op::Like),
        "notlike" | "cnotlike" | "inotlike" => Some(Op::NotLike),
        "gt" | "cgt" => Some(Op::Gt),
        "ge" | "cge" => Some(Op::Ge),
        "lt" | "clt" => Some(Op::Lt),
        "le" | "cle" => Some(Op::Le),
        "approx" => Some(Op::Approx),
        "recursivematch" => Some(Op::RecursiveMatch),
        "band" => Some(Op::BitAnd),
        "bor" => Some(Op::BitOr),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    LeftParen,
    RightParen,
    Bang,
    Word(String),
    Operator(String),
    Single(String),
    Double(String),
    Number(String),
    Variable(String),
}

#[derive(Clone, Debug)]
struct Spanned {
    token: Token,
    position: usize,
}

/// Returns whether the character can be a part of a word.
fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '.' | '-' | ':' | '@' | '/' | '\\')
}

/// Splits the filter text into tokens with positions.
fn tokenize(text: &str) -> Result<Vec<Spanned>, FilterError> {
    let characters: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    let at = |position: usize| characters.get(position).copied();
    while let Some(character) = at(index) {
        let start = index;
        if character.is_whitespace() {
            index += 1;
            continue;
        }
        match character {
            '(' => {
                tokens.push(Spanned {
                    token: Token::LeftParen,
                    position: start,
                });
                index += 1;
            }
            ')' => {
                tokens.push(Spanned {
                    token: Token::RightParen,
                    position: start,
                });
                index += 1;
            }
            '!' => {
                tokens.push(Spanned {
                    token: Token::Bang,
                    position: start,
                });
                index += 1;
            }
            '\'' | '"' => {
                let quote = character;
                index += 1;
                let mut content = String::new();
                let mut closed = false;
                while let Some(current) = at(index) {
                    if current == quote {
                        if characters.get(index + 1) == Some(&quote) {
                            content.push(quote);
                            index += 2;
                            continue;
                        }
                        closed = true;
                        index += 1;
                        break;
                    }
                    if quote == '"'
                        && current == '`'
                        && let Some(escaped) = at(index + 1)
                    {
                        content.push(escaped);
                        index += 2;
                        continue;
                    }
                    content.push(current);
                    index += 1;
                }
                if !closed {
                    return error("unterminated quoted text", start);
                }
                tokens.push(Spanned {
                    token: if quote == '\'' {
                        Token::Single(content)
                    } else {
                        Token::Double(content)
                    },
                    position: start,
                });
            }
            '$' => {
                index += 1;
                let mut name = String::new();
                while let Some(current) = at(index) {
                    let continues_path = current == '.'
                        && at(index + 1).is_some_and(|next| next.is_alphanumeric() || next == '_');
                    if current.is_alphanumeric()
                        || matches!(current, '_' | ':' | '?')
                        || continues_path
                    {
                        name.push(current);
                        index += 1;
                    } else {
                        break;
                    }
                }
                if name.is_empty() {
                    return error("a variable has no name", start);
                }
                tokens.push(Spanned {
                    token: Token::Variable(name),
                    position: start,
                });
            }
            '-' => {
                let next = characters.get(index + 1).copied();
                if next.is_some_and(|value| value.is_ascii_digit()) {
                    index += 1;
                    let mut number = String::from("-");
                    while let Some(digit) =
                        at(index).filter(|value| value.is_ascii_digit() || *value == '.')
                    {
                        number.push(digit);
                        index += 1;
                    }
                    tokens.push(Spanned {
                        token: Token::Number(number),
                        position: start,
                    });
                } else if next.is_some_and(char::is_alphabetic) {
                    index += 1;
                    let mut word = String::new();
                    while let Some(letter) = at(index).filter(|value| value.is_alphanumeric()) {
                        word.push(letter);
                        index += 1;
                    }
                    tokens.push(Spanned {
                        token: Token::Operator(word.to_ascii_lowercase()),
                        position: start,
                    });
                } else {
                    return error("a dash that does not start an operator or a number", start);
                }
            }
            other if other.is_ascii_digit() => {
                let mut number = String::new();
                while let Some(digit) =
                    at(index).filter(|value| value.is_ascii_digit() || *value == '.')
                {
                    number.push(digit);
                    index += 1;
                }
                if at(index).is_some_and(is_word_character) {
                    while let Some(letter) = at(index).filter(|value| is_word_character(*value)) {
                        number.push(letter);
                        index += 1;
                    }
                    tokens.push(Spanned {
                        token: Token::Word(number),
                        position: start,
                    });
                } else {
                    tokens.push(Spanned {
                        token: Token::Number(number),
                        position: start,
                    });
                }
            }
            other if is_word_character(other) || other == '*' => {
                let mut word = String::new();
                while let Some(letter) =
                    at(index).filter(|value| is_word_character(*value) || *value == '*')
                {
                    word.push(letter);
                    index += 1;
                }
                tokens.push(Spanned {
                    token: Token::Word(word),
                    position: start,
                });
            }
            other => {
                return error(format!("unexpected character '{other}'"), start);
            }
        }
    }
    Ok(tokens)
}

/// The value of a comparison.
#[derive(Clone, Debug, PartialEq)]
enum Operand {
    Text(String),
    Number(String),
    Bool(bool),
    Null,
    Date(i64),
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    And(Vec<Node>),
    Or(Vec<Node>),
    Not(Box<Node>),
    Compare {
        property: String,
        op: Op,
        operand: Operand,
        position: usize,
    },
}

type Resolver<'a> = &'a dyn Fn(&str) -> Option<Value>;

struct Parser<'a> {
    tokens: Vec<Spanned>,
    index: usize,
    variables: Resolver<'a>,
    end: usize,
}

/// Returns the text of the numeric value.
fn number_text(value: &Value) -> Option<String> {
    match value {
        Value::SByte(number) => Some(number.to_string()),
        Value::Byte(number) => Some(number.to_string()),
        Value::Int16(number) => Some(number.to_string()),
        Value::UInt16(number) => Some(number.to_string()),
        Value::Int32(number) => Some(number.to_string()),
        Value::UInt32(number) => Some(number.to_string()),
        Value::Int64(number) => Some(number.to_string()),
        Value::UInt64(number) => Some(number.to_string()),
        Value::Single(number) => Some(number.to_string()),
        Value::Double(number) => Some(number.to_string()),
        _ => None,
    }
}

/// Converts the value to an operand of the filter.
fn operand_from_value(value: &Value, position: usize) -> Result<Operand, FilterError> {
    if let Some(number) = number_text(value) {
        return Ok(Operand::Number(number));
    }
    match value {
        Value::Null | Value::AutomationNull => Ok(Operand::Null),
        Value::Bool(flag) | Value::Switch(flag) => Ok(Operand::Bool(*flag)),
        Value::String(text) => Ok(Operand::Text(text.to_string())),
        Value::Char(unit) => Ok(Operand::Text(
            char::from_u32(u32::from(*unit))
                .map(String::from)
                .unwrap_or_default(),
        )),
        Value::DateTime(date) => Ok(Operand::Date(date.ticks)),
        Value::Object(_) | Value::Hashtable(_) => {
            for name in ["DistinguishedName", "SamAccountName", "Name"] {
                if let Some(found) = property(value, name)
                    && let Value::String(text) = found
                {
                    return Ok(Operand::Text(text.to_string()));
                }
            }
            error(
                "the variable holds an object without a distinguished name",
                position,
            )
        }
        _ => error(
            "the variable holds a value that a filter cannot compare",
            position,
        ),
    }
}

/// Resolves the variable of the filter to a value.
fn resolve_variable(
    variables: Resolver<'_>,
    path: &str,
    position: usize,
) -> Result<Value, FilterError> {
    let mut parts = path.split('.');
    let name = parts.next().unwrap_or(path);
    match name.to_ascii_lowercase().as_str() {
        "true" if path.len() == name.len() => return Ok(Value::Bool(true)),
        "false" if path.len() == name.len() => return Ok(Value::Bool(false)),
        "null" if path.len() == name.len() => return Ok(Value::Null),
        _ => {}
    }
    let Some(mut value) = variables(name) else {
        return error(format!("the variable ${name} is not defined"), position);
    };
    for member in parts {
        match property(&value, member) {
            Some(next) => value = next,
            None => {
                return error(
                    format!("the variable ${name} has no property '{member}'"),
                    position,
                );
            }
        }
    }
    Ok(value)
}

/// Returns the text of the value.
fn value_as_text(value: &Value) -> String {
    if let Some(number) = number_text(value) {
        return number;
    }
    match value {
        Value::String(text) => text.to_string(),
        Value::Bool(flag) | Value::Switch(flag) => {
            if *flag {
                "True".to_owned()
            } else {
                "False".to_owned()
            }
        }
        _ => String::new(),
    }
}

/// Expands `$name` and `$name.Prop` in a double-quoted text.
fn interpolate(
    text: &str,
    variables: Resolver<'_>,
    position: usize,
) -> Result<String, FilterError> {
    let characters: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut index = 0usize;
    while let Some(character) = characters.get(index).copied() {
        if character != '$' {
            result.push(character);
            index += 1;
            continue;
        }
        let mut end = index + 1;
        let mut path = String::new();
        while let Some(current) = characters.get(end).copied() {
            let continues_path = current == '.'
                && characters
                    .get(end + 1)
                    .is_some_and(|next| next.is_alphanumeric() || *next == '_');
            if current.is_alphanumeric() || current == '_' || continues_path {
                path.push(current);
                end += 1;
            } else {
                break;
            }
        }
        if path.is_empty() {
            result.push('$');
            index += 1;
            continue;
        }
        let value = resolve_variable(variables, &path, position)?;
        result.push_str(&value_as_text(&value));
        index = end;
    }
    Ok(result)
}

impl Parser<'_> {
    /// Returns the current token without consuming it.
    fn peek(&self) -> Option<&Spanned> {
        self.tokens.get(self.index)
    }

    /// Returns the position of the current token.
    fn position(&self) -> usize {
        self.peek().map_or(self.end, |spanned| spanned.position)
    }

    /// Returns whether the current token is the boolean operator.
    fn is_boolean_operator(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Spanned { token: Token::Operator(found), .. }) if found == word)
    }

    /// Parses the disjunction of conjunctions.
    fn parse_or(&mut self) -> Result<Node, FilterError> {
        let mut nodes = vec![self.parse_and()?];
        while self.is_boolean_operator("or") {
            self.index += 1;
            nodes.push(self.parse_and()?);
        }
        Ok(if nodes.len() == 1 {
            nodes.remove(0)
        } else {
            Node::Or(nodes)
        })
    }

    /// Parses the conjunction of negations.
    fn parse_and(&mut self) -> Result<Node, FilterError> {
        let mut nodes = vec![self.parse_not()?];
        while self.is_boolean_operator("and") {
            self.index += 1;
            nodes.push(self.parse_not()?);
        }
        Ok(if nodes.len() == 1 {
            nodes.remove(0)
        } else {
            Node::And(nodes)
        })
    }

    /// Parses the negation or the primary expression.
    fn parse_not(&mut self) -> Result<Node, FilterError> {
        if self.is_boolean_operator("not")
            || matches!(self.peek().map(|s| &s.token), Some(Token::Bang))
        {
            self.index += 1;
            let inner = self.parse_not()?;
            return Ok(Node::Not(Box::new(inner)));
        }
        self.parse_primary()
    }

    /// Parses the parenthesized expression or the comparison.
    fn parse_primary(&mut self) -> Result<Node, FilterError> {
        let position = self.position();
        let Some(spanned) = self.peek().cloned() else {
            return error("the filter ends where a condition is expected", position);
        };
        match spanned.token {
            Token::LeftParen => {
                self.index += 1;
                let inner = self.parse_or()?;
                let closes = matches!(
                    self.peek(),
                    Some(Spanned {
                        token: Token::RightParen,
                        ..
                    })
                );
                if closes {
                    self.index += 1;
                    Ok(inner)
                } else {
                    error("a closing parenthesis is missing", self.position())
                }
            }
            Token::Word(property) => {
                self.index += 1;
                self.parse_comparison(property, spanned.position)
            }
            Token::Single(property) | Token::Double(property) => {
                self.index += 1;
                self.parse_comparison(property, spanned.position)
            }
            Token::Operator(word) => error(
                format!("the operator -{word} is not a condition"),
                spanned.position,
            ),
            _ => error("a property name is expected", spanned.position),
        }
    }

    /// Parses the comparison of the property with the operand.
    fn parse_comparison(&mut self, property: String, position: usize) -> Result<Node, FilterError> {
        let operator_position = self.position();
        let op = match self.peek().cloned() {
            Some(Spanned {
                token: Token::Operator(word),
                ..
            }) => match comparison_operator(&word) {
                Some(op) => op,
                None => {
                    let message = if matches!(
                        word.as_str(),
                        "match" | "notmatch" | "in" | "notin" | "contains" | "notcontains"
                    ) {
                        format!(
                            "the operator -{word} is not supported by the filter language of the ActiveDirectory cmdlets"
                        )
                    } else {
                        format!("unknown operator -{word}")
                    };
                    return error(message, operator_position);
                }
            },
            _ => {
                return error(
                    format!("an operator is expected after '{property}'"),
                    operator_position,
                );
            }
        };
        self.index += 1;
        let operand = self.parse_operand()?;
        Ok(Node::Compare {
            property,
            op,
            operand,
            position,
        })
    }

    /// Parses the operand of the comparison.
    fn parse_operand(&mut self) -> Result<Operand, FilterError> {
        let position = self.position();
        let Some(spanned) = self.peek().cloned() else {
            return error("a value is missing", position);
        };
        self.index += 1;
        match spanned.token {
            Token::Single(text) => Ok(Operand::Text(text)),
            Token::Double(text) => Ok(Operand::Text(interpolate(&text, self.variables, position)?)),
            Token::Number(number) => Ok(Operand::Number(number)),
            Token::Word(word) => Ok(Operand::Text(word)),
            Token::Variable(path) => {
                let value = resolve_variable(self.variables, &path, position)?;
                operand_from_value(&value, position)
            }
            _ => error("a value is expected", position),
        }
    }
}

/// Escapes the special characters of the text for the directory filter.
fn escape(text: &str, keep_wildcard: bool) -> String {
    let mut result = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => result.push_str("\\5c"),
            '(' => result.push_str("\\28"),
            ')' => result.push_str("\\29"),
            '\0' => result.push_str("\\00"),
            '*' if !keep_wildcard => result.push_str("\\2a"),
            other => result.push(other),
        }
    }
    result
}

/// Returns the escaped hexadecimal form of the bytes.
fn hex_bytes(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len() * 3);
    for byte in bytes {
        result.push_str(&format!("\\{byte:02x}"));
    }
    result
}

/// Escaped octets of a GUID in the byte order of Active Directory.
fn guid_octets(text: &str) -> Option<String> {
    let digits: String = text
        .trim_matches(|c| c == '{' || c == '}')
        .chars()
        .filter(|c| *c != '-')
        .collect();
    if digits.len() != 32 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Vec<u8> = (0..16)
        .map(|pair| {
            digits
                .get(pair * 2..pair * 2 + 2)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        })
        .collect::<Option<_>>()?;
    let [
        b0,
        b1,
        b2,
        b3,
        b4,
        b5,
        b6,
        b7,
        b8,
        b9,
        b10,
        b11,
        b12,
        b13,
        b14,
        b15,
    ]: [u8; 16] = bytes.try_into().ok()?;
    let ordered = [
        b3, b2, b1, b0, b5, b4, b7, b6, b8, b9, b10, b11, b12, b13, b14, b15,
    ];
    Some(hex_bytes(&ordered))
}

/// Escaped octets of a security identifier in the form `S-1-5-…`.
fn sid_octets(text: &str) -> Option<String> {
    let mut parts = text.split('-');
    if !parts.next()?.eq_ignore_ascii_case("s") {
        return None;
    }
    let revision: u8 = parts.next()?.parse().ok()?;
    let authority: u64 = parts.next()?.parse().ok()?;
    let sub_authorities: Vec<u32> = parts
        .map(|part| part.parse::<u32>().ok())
        .collect::<Option<Vec<u32>>>()?;
    let count = u8::try_from(sub_authorities.len()).ok()?;
    let mut bytes = vec![revision, count];
    bytes.extend_from_slice(&authority.to_be_bytes()[2..]);
    for sub in sub_authorities {
        bytes.extend_from_slice(&sub.to_le_bytes());
    }
    Some(hex_bytes(&bytes))
}

/// Generalized time (`20240131120000.0Z`) of ticks since 0001-01-01.
fn generalized_time(ticks: i64) -> String {
    let seconds_since_epoch = (ticks - 621_355_968_000_000_000).div_euclid(10_000_000);
    let days = seconds_since_epoch.div_euclid(86_400);
    let rest = seconds_since_epoch.rem_euclid(86_400);
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    format!(
        "{year:04}{month:02}{day:02}{:02}{:02}{:02}.0Z",
        rest / 3_600,
        (rest % 3_600) / 60,
        rest % 60
    )
}

/// Returns the text of the operand for the attribute.
fn operand_text(
    attribute: &str,
    operand: &Operand,
    keep_wildcard: bool,
    position: usize,
) -> Result<String, FilterError> {
    match operand {
        Operand::Text(text) => {
            if attribute == "objectGUID" {
                return guid_octets(text)
                    .map_or_else(|| error("the value is not a GUID", position), Ok);
            }
            if attribute == "objectSid" && !text.contains('*') {
                return sid_octets(text).map_or_else(
                    || error("the value is not a security identifier", position),
                    Ok,
                );
            }
            Ok(escape(text, keep_wildcard))
        }
        Operand::Number(number) => Ok(number.clone()),
        Operand::Bool(flag) => Ok(if *flag { "TRUE" } else { "FALSE" }.to_owned()),
        Operand::Date(ticks) => {
            if FILETIME_ATTRIBUTES.contains(&attribute) {
                Ok((ticks - FILETIME_EPOCH_TICKS).to_string())
            } else {
                Ok(generalized_time(*ticks))
            }
        }
        Operand::Null => error("$null cannot be compared with this operator", position),
    }
}

/// Returns the truth value of the operator for the operand.
fn truth_of(op: Op, operand: &Operand, position: usize) -> Result<bool, FilterError> {
    let wanted = match operand {
        Operand::Bool(flag) => *flag,
        Operand::Text(text) if text.eq_ignore_ascii_case("true") => true,
        Operand::Text(text) if text.eq_ignore_ascii_case("false") => false,
        Operand::Number(number) if number == "1" => true,
        Operand::Number(number) if number == "0" => false,
        _ => return error("the property is compared with $true or $false", position),
    };
    match op {
        Op::Eq | Op::Like => Ok(wanted),
        Op::Ne | Op::NotLike => Ok(!wanted),
        _ => error("only -eq and -ne apply to this property", position),
    }
}

/// Builds the bitwise match clause of the attribute.
fn bit_match(attribute: &str, bit: u64, present: bool) -> String {
    let positive = format!("({attribute}:{BIT_AND}:={bit})");
    if present {
        positive
    } else {
        format!("(!{positive})")
    }
}

/// Renders the comparison of the attribute with the operand.
fn render_attribute(
    attribute: &str,
    op: Op,
    operand: &Operand,
    position: usize,
) -> Result<String, FilterError> {
    if *operand == Operand::Null {
        return match op {
            Op::Eq | Op::Like => Ok(format!("(!({attribute}=*))")),
            Op::Ne | Op::NotLike => Ok(format!("({attribute}=*)")),
            _ => error("$null can be compared only with -eq and -ne", position),
        };
    }
    let keep_wildcard = matches!(op, Op::Eq | Op::Ne | Op::Like | Op::NotLike);
    let value = operand_text(attribute, operand, keep_wildcard, position)?;
    Ok(match op {
        Op::Eq | Op::Like => format!("({attribute}={value})"),
        Op::Ne | Op::NotLike => format!("(!({attribute}={value}))"),
        Op::Ge => format!("({attribute}>={value})"),
        Op::Le => format!("({attribute}<={value})"),
        Op::Gt => format!("(&({attribute}>={value})(!({attribute}={value})))"),
        Op::Lt => format!("(&({attribute}<={value})(!({attribute}={value})))"),
        Op::Approx => format!("({attribute}~={value})"),
        Op::RecursiveMatch => format!("({attribute}:{IN_CHAIN}:={value})"),
        Op::BitAnd => format!("({attribute}:{BIT_AND}:={value})"),
        Op::BitOr => format!("({attribute}:{BIT_OR}:={value})"),
    })
}

/// Renders the comparison of the property with the operand.
fn render_compare(
    property: &str,
    op: Op,
    operand: &Operand,
    position: usize,
) -> Result<String, FilterError> {
    match map_property(property) {
        Mapped::Attribute(attribute) => render_attribute(&attribute, op, operand, position),
        Mapped::Bit {
            attribute,
            bit,
            on_when_true,
        } => {
            let truth = truth_of(op, operand, position)?;
            Ok(bit_match(attribute, bit, truth == on_when_true))
        }
        Mapped::Locked => {
            let truth = truth_of(op, operand, position)?;
            Ok(if truth {
                "(lockoutTime>=1)".to_owned()
            } else {
                "(!(lockoutTime>=1))".to_owned()
            })
        }
        Mapped::GroupScope => {
            let Operand::Text(text) = operand else {
                return error(
                    "GroupScope is compared with Global, DomainLocal or Universal",
                    position,
                );
            };
            let bit = match text.to_ascii_lowercase().as_str() {
                "global" => 2,
                "domainlocal" => 4,
                "universal" => 8,
                _ => return error("GroupScope is Global, DomainLocal or Universal", position),
            };
            match op {
                Op::Eq | Op::Like => Ok(bit_match("groupType", bit, true)),
                Op::Ne | Op::NotLike => Ok(bit_match("groupType", bit, false)),
                _ => error("only -eq and -ne apply to GroupScope", position),
            }
        }
        Mapped::GroupCategory => {
            let Operand::Text(text) = operand else {
                return error(
                    "GroupCategory is compared with Security or Distribution",
                    position,
                );
            };
            let security = match text.to_ascii_lowercase().as_str() {
                "security" => true,
                "distribution" => false,
                _ => return error("GroupCategory is Security or Distribution", position),
            };
            let truth = match op {
                Op::Eq | Op::Like => security,
                Op::Ne | Op::NotLike => !security,
                _ => return error("only -eq and -ne apply to GroupCategory", position),
            };
            Ok(bit_match("groupType", 2_147_483_648, truth))
        }
    }
}

/// Renders the node of the filter as the directory filter text.
fn render(node: &Node) -> Result<String, FilterError> {
    match node {
        Node::And(children) => {
            let mut text = String::from("(&");
            for child in children {
                text.push_str(&render(child)?);
            }
            text.push(')');
            Ok(text)
        }
        Node::Or(children) => {
            let mut text = String::from("(|");
            for child in children {
                text.push_str(&render(child)?);
            }
            text.push(')');
            Ok(text)
        }
        Node::Not(inner) => Ok(format!("(!{})", render(inner)?)),
        Node::Compare {
            property,
            op,
            operand,
            position,
        } => render_compare(property, *op, operand, *position),
    }
}

/// Translates a `-Filter` of the ActiveDirectory cmdlets to an LDAP filter.
///
/// `variables` returns the value of a variable by name (without `$`), as the
/// session of the script has it.
///
/// A filter that is only `*` matches every object (`(objectClass=*)`); the
/// braces of a script block around the filter are removed.
///
/// # Errors
///
/// A [`FilterError`] with the position of the element that cannot be
/// translated: an unknown operator, an operator without a value, an
/// unbalanced parenthesis, an undefined variable or a value that the
/// property cannot be compared with.
pub fn translate_filter(
    filter: &str,
    variables: &dyn Fn(&str) -> Option<Value>,
) -> Result<String, FilterError> {
    let mut text = filter.trim();
    if text.len() >= 2 && text.starts_with('{') && text.ends_with('}') {
        text = text[1..text.len() - 1].trim();
    }
    if text.is_empty() {
        return error("the filter is empty", 0);
    }
    if text == "*" {
        return Ok("(objectClass=*)".to_owned());
    }
    let tokens = tokenize(text)?;
    let mut parser = Parser {
        tokens,
        index: 0,
        variables,
        end: text.chars().count(),
    };
    let node = parser.parse_or()?;
    if parser.index < parser.tokens.len() {
        return error("unexpected text after the condition", parser.position());
    }
    render(&node)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
