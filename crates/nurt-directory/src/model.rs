// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::model
// Responsibility:   Kinds of directory objects, entries, searches, modifications and the connection trait of the directory commands.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Kinds of directory objects, entries, searches, modifications and the
//! connection trait of the directory commands.
//!
//! The commands work on the [`Directory`] trait, not on a network
//! connection, so that the planning of every change is tested against an
//! in-memory directory and the connection is a small layer on top.

use indexmap::IndexMap;
use nurt_contracts::error::Result;

use crate::convert::{escape_bytes, guid_from_text, sid_from_text};
use crate::dn::is_distinguished_name;
use crate::filter::{self, and, equals, matches, or};

/// Kind of a directory object that a command selects or creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A user account.
    User,
    /// A group.
    Group,
    /// A computer account.
    Computer,
    /// An organizational unit.
    Unit,
    /// Objects of any kind.
    Any,
}

impl Kind {
    /// The kind named by `text`, in lower case.
    ///
    /// ```
    /// use nurt_directory::model::Kind;
    ///
    /// assert_eq!(Kind::parse("computer"), Some(Kind::Computer));
    /// assert_eq!(Kind::parse("printer"), None);
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "user" => Some(Self::User),
            "group" => Some(Self::Group),
            "computer" => Some(Self::Computer),
            "unit" => Some(Self::Unit),
            "any" => Some(Self::Any),
            _ => None,
        }
    }

    /// The name of the kind in the catalog.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Group => "group",
            Self::Computer => "computer",
            Self::Unit => "unit",
            Self::Any => "any",
        }
    }

    /// Filter that selects the objects of the kind.
    ///
    /// ```
    /// use nurt_directory::model::Kind;
    ///
    /// assert_eq!(Kind::Group.filter(), "(objectCategory=group)");
    /// ```
    /// The example shows the use of `filter`.
    #[must_use]
    pub fn filter(self) -> String {
        match self {
            Self::User => "(&(objectCategory=person)(objectClass=user))".to_owned(),
            Self::Group => "(objectCategory=group)".to_owned(),
            Self::Computer => "(objectCategory=computer)".to_owned(),
            Self::Unit => "(objectClass=organizationalUnit)".to_owned(),
            Self::Any => "(objectClass=*)".to_owned(),
        }
    }

    /// Filter that selects the objects of the kind with the name `name`,
    /// where `*` in the name is a wildcard.
    ///
    /// ```
    /// use nurt_directory::model::Kind;
    ///
    /// let filter = Kind::Group.named("ops*");
    /// assert_eq!(filter, "(&(objectCategory=group)(|(sAMAccountName=ops*)(cn=ops*)))");
    /// ```
    /// The example shows the use of `named`.
    #[must_use]
    pub fn named(self, name: &str) -> String {
        let mut alternatives = match self {
            Self::User => vec![
                matches("sAMAccountName", name),
                matches("userPrincipalName", name),
                matches("cn", name),
            ],
            Self::Group => vec![matches("sAMAccountName", name), matches("cn", name)],
            Self::Computer => {
                let mut parts = vec![matches("sAMAccountName", name)];
                if !name.ends_with('$') {
                    parts.push(matches("sAMAccountName", &format!("{name}$")));
                }
                parts.push(matches("cn", name));
                parts.push(matches("dNSHostName", name));
                parts
            }
            Self::Unit => vec![matches("ou", name)],
            Self::Any => vec![
                matches("sAMAccountName", name),
                matches("userPrincipalName", name),
                matches("cn", name),
                matches("ou", name),
            ],
        };
        alternatives.dedup();
        and(&[self.filter(), or(&alternatives)])
    }

    /// Attribute that names the relative distinguished name of a new object.
    #[must_use]
    pub const fn rdn_attribute(self) -> &'static str {
        match self {
            Self::Unit => "OU",
            _ => "CN",
        }
    }

    /// Object classes of a new object of the kind.
    #[must_use]
    pub const fn object_classes(self) -> &'static [&'static str] {
        match self {
            Self::User => &["top", "person", "organizationalPerson", "user"],
            Self::Group => &["top", "group"],
            Self::Computer => &["top", "person", "organizationalPerson", "user", "computer"],
            Self::Unit => &["top", "organizationalUnit"],
            Self::Any => &[],
        }
    }

    /// Container of a new object when the call names none, relative to the
    /// base name of the domain; empty for the base itself.
    #[must_use]
    pub const fn default_container(self) -> &'static str {
        match self {
            Self::User | Self::Group => "CN=Users",
            Self::Computer => "CN=Computers",
            Self::Unit | Self::Any => "",
        }
    }

    /// Attributes that a search returns when the call names none.
    #[must_use]
    pub const fn default_properties(self) -> &'static [&'static str] {
        match self {
            Self::User => &[
                "name",
                "sAMAccountName",
                "userPrincipalName",
                "displayName",
                "givenName",
                "sn",
                "mail",
                "description",
                "userAccountControl",
                "memberOf",
                "whenCreated",
                "lastLogonTimestamp",
                "pwdLastSet",
                "lockoutTime",
                "objectGUID",
                "objectSid",
            ],
            Self::Group => &[
                "name",
                "sAMAccountName",
                "description",
                "groupType",
                "managedBy",
                "memberOf",
                "whenCreated",
                "objectGUID",
                "objectSid",
            ],
            Self::Computer => &[
                "name",
                "sAMAccountName",
                "dNSHostName",
                "operatingSystem",
                "operatingSystemVersion",
                "userAccountControl",
                "lastLogonTimestamp",
                "description",
                "memberOf",
                "whenCreated",
                "objectGUID",
                "objectSid",
            ],
            Self::Unit => &[
                "name",
                "ou",
                "description",
                "managedBy",
                "whenCreated",
                "objectGUID",
            ],
            Self::Any => &[
                "name",
                "sAMAccountName",
                "description",
                "whenCreated",
                "objectGUID",
            ],
        }
    }
}

/// How a name that a program gives identifies an object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    /// A distinguished name.
    Dn(String),
    /// An identifier such as a GUID or a SID, as a search filter.
    Filter(String),
    /// A name, possibly with wildcards.
    Name(String),
}

impl Identity {
    /// Classifies `text`: a distinguished name, a GUID (with or without
    /// braces), a SID (`S-1-…`) or a name.
    ///
    /// ```
    /// use nurt_directory::model::Identity;
    ///
    /// assert!(matches!(Identity::parse("CN=a,DC=b"), Identity::Dn(_)));
    /// assert!(matches!(Identity::parse("S-1-5-21-1-2-3-500"), Identity::Filter(_)));
    /// assert!(matches!(Identity::parse("alice"), Identity::Name(_)));
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        if is_distinguished_name(text) {
            return Self::Dn(text.to_owned());
        }
        if let Some(guid) = guid_from_text(text) {
            return Self::Filter(format!("(objectGUID={})", escape_bytes(&guid)));
        }
        if let Some(sid) = sid_from_text(text) {
            return Self::Filter(format!("(objectSid={})", escape_bytes(&sid)));
        }
        Self::Name(text.to_owned())
    }
}

/// One object of the directory with the values of the attributes that a
/// search asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    /// Distinguished name.
    pub dn: String,
    /// Values by attribute name, in the order the server gave them.
    pub attributes: IndexMap<String, Vec<Vec<u8>>>,
}

impl Entry {
    /// An entry without attributes.
    #[must_use]
    pub fn new(dn: impl Into<String>) -> Self {
        Self {
            dn: dn.into(),
            attributes: IndexMap::new(),
        }
    }

    /// The entry with the attribute set to the text values.
    #[must_use]
    pub fn with(mut self, attribute: &str, values: &[&str]) -> Self {
        self.attributes.insert(
            attribute.to_owned(),
            values
                .iter()
                .map(|value| value.as_bytes().to_vec())
                .collect(),
        );
        self
    }

    /// The raw values of an attribute; the name is compared without regard
    /// to case.
    #[must_use]
    pub fn values(&self, attribute: &str) -> Option<&Vec<Vec<u8>>> {
        self.attributes
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(attribute))
            .map(|(_, values)| values)
    }

    /// The values of an attribute as text; values that are not UTF-8 are
    /// left out.
    #[must_use]
    pub fn texts(&self, attribute: &str) -> Vec<String> {
        self.values(attribute)
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| String::from_utf8(value.clone()).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The first value of an attribute as text.
    #[must_use]
    pub fn text(&self, attribute: &str) -> Option<String> {
        self.texts(attribute).into_iter().next()
    }

    /// The first value of an attribute as an integer.
    #[must_use]
    pub fn integer(&self, attribute: &str) -> Option<i64> {
        self.text(attribute)
            .and_then(|text| text.trim().parse().ok())
    }

    /// The most specific object class: the last value of `objectClass`.
    #[must_use]
    pub fn class(&self) -> String {
        self.texts("objectClass")
            .pop()
            .unwrap_or_else(|| "unknown".to_owned())
    }
}

/// Part of the tree that a search covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The object named by the base only.
    Base,
    /// The objects directly below the base.
    OneLevel,
    /// The base and everything below it.
    Subtree,
}

impl Scope {
    /// The scope named by `text`.
    ///
    /// ```
    /// use nurt_directory::model::Scope;
    ///
    /// assert_eq!(Scope::parse("onelevel"), Some(Scope::OneLevel));
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "base" => Some(Self::Base),
            "onelevel" => Some(Self::OneLevel),
            "subtree" => Some(Self::Subtree),
            _ => None,
        }
    }
}

/// A search of the directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    /// Distinguished name where the search starts.
    pub base: String,
    /// Part of the tree that the search covers.
    pub scope: Scope,
    /// Filter of the objects.
    pub filter: String,
    /// Attributes to return; `*` for all user attributes.
    pub attributes: Vec<String>,
    /// Most entries to return; the search stops after them.
    pub limit: Option<u64>,
}

impl SearchRequest {
    /// A subtree search below `base`.
    #[must_use]
    pub fn subtree(base: &str, filter: &str, attributes: &[&str]) -> Self {
        Self {
            base: base.to_owned(),
            scope: Scope::Subtree,
            filter: filter.to_owned(),
            attributes: attributes.iter().map(|name| (*name).to_owned()).collect(),
            limit: None,
        }
    }

    /// A search of the single object `dn`.
    #[must_use]
    pub fn object(dn: &str, attributes: &[&str]) -> Self {
        Self {
            base: dn.to_owned(),
            scope: Scope::Base,
            filter: "(objectClass=*)".to_owned(),
            attributes: attributes.iter().map(|name| (*name).to_owned()).collect(),
            limit: None,
        }
    }
}

/// Attributes whose values are secrets: no debug output shows them.
const SECRET_ATTRIBUTES: [&str; 2] = ["unicodePwd", "userPassword"];

/// One change of the attributes of an object.
///
/// The debug form shows the attribute and the number of values, never the
/// values, so that a password cannot reach a log through a plan.
#[derive(Clone, PartialEq, Eq)]
pub enum Modification {
    /// Adds the values to the attribute.
    Add(String, Vec<Vec<u8>>),
    /// Removes the values from the attribute; with no value the whole
    /// attribute goes.
    Delete(String, Vec<Vec<u8>>),
    /// Replaces all values of the attribute; with no value the attribute is
    /// cleared.
    Replace(String, Vec<Vec<u8>>),
}

impl Modification {
    /// The name of the attribute that changes.
    #[must_use]
    pub fn attribute(&self) -> &str {
        match self {
            Self::Add(name, _) | Self::Delete(name, _) | Self::Replace(name, _) => name,
        }
    }

    /// The values that the change carries.
    #[must_use]
    pub fn values(&self) -> &[Vec<u8>] {
        match self {
            Self::Add(_, values) | Self::Delete(_, values) | Self::Replace(_, values) => values,
        }
    }

    /// Returns the name of the operation.
    fn operation(&self) -> &'static str {
        match self {
            Self::Add(..) => "add",
            Self::Delete(..) => "delete",
            Self::Replace(..) => "replace",
        }
    }
}

impl std::fmt::Debug for Modification {
    /// Writes the debug form of the request without the secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let secret = SECRET_ATTRIBUTES
            .iter()
            .any(|name| name.eq_ignore_ascii_case(self.attribute()));
        let mut shown = f.debug_struct("Modification");
        shown
            .field("operation", &self.operation())
            .field("attribute", &self.attribute());
        if secret {
            shown.field("values", &format_args!("{} hidden", self.values().len()));
        } else {
            let texts: Vec<String> = self
                .values()
                .iter()
                .map(|value| String::from_utf8_lossy(value).into_owned())
                .collect();
            shown.field("values", &texts);
        }
        shown.finish()
    }
}

/// An open directory: the operations that the commands need.
pub trait Directory {
    /// The base name of the default naming context (`defaultNamingContext`).
    ///
    /// # Errors
    ///
    /// The error of the connection, or `E_NOT_FOUND` when the server names no
    /// context.
    fn naming_context(&mut self) -> Result<String>;

    /// Entries that match the search, up to its limit.
    ///
    /// # Errors
    ///
    /// The error of the connection or of the server; `E_NOT_FOUND` when the
    /// base does not exist.
    fn search(&mut self, request: &SearchRequest) -> Result<Vec<Entry>>;

    /// Creates an object.
    ///
    /// # Errors
    ///
    /// `E_EXISTS` when the name is taken, `E_NOT_FOUND` when the parent does
    /// not exist, and the error of the server for a constraint it enforces.
    fn add(&mut self, dn: &str, attributes: &[(String, Vec<Vec<u8>>)]) -> Result<()>;

    /// Changes attributes of an object, all or none.
    ///
    /// # Errors
    ///
    /// `E_NOT_FOUND` when the object does not exist, and the error of the
    /// server for a constraint it enforces.
    fn modify(&mut self, dn: &str, changes: &[Modification]) -> Result<()>;

    /// Renames an object and moves it below `new_parent` when one is given.
    ///
    /// # Errors
    ///
    /// `E_NOT_FOUND`, `E_EXISTS` or the error of the server.
    fn rename(&mut self, dn: &str, rdn: &str, new_parent: Option<&str>) -> Result<()>;

    /// Deletes an object; with `subtree` also everything below it.
    ///
    /// # Errors
    ///
    /// `E_NOT_FOUND`, `E_IN_USE` for an object that has children while
    /// `subtree` is not set, or the error of the server.
    fn delete(&mut self, dn: &str, subtree: bool) -> Result<()>;
}

/// The filter that selects the objects of `kind` that `identity` names;
/// `None` for a distinguished name, which the caller reads with a search of
/// that single object.
#[must_use]
pub fn identity_filter(kind: Kind, identity: &Identity) -> Option<String> {
    match identity {
        Identity::Dn(_) => None,
        Identity::Filter(text) => Some(and(&[kind.filter(), text.clone()])),
        Identity::Name(name) => Some(kind.named(name)),
    }
}

/// Filter of the objects whose attribute holds a group, through nested
/// membership when `recursive` is set.
///
/// ```
/// use nurt_directory::model::member_of;
///
/// assert_eq!(member_of("CN=g,DC=x", false), "(memberOf=CN=g,DC=x)");
/// assert!(member_of("CN=g,DC=x", true).contains("1.2.840.113556.1.4.1941"));
/// ```
/// The example shows the use of `member_of`.
#[must_use]
pub fn member_of(group_dn: &str, recursive: bool) -> String {
    if recursive {
        filter::extensible("memberOf", filter::IN_CHAIN, group_dn)
    } else {
        equals("memberOf", group_dn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: kinds have names and filters.
    #[test]
    fn kinds_have_names_and_filters() {
        for kind in [
            Kind::User,
            Kind::Group,
            Kind::Computer,
            Kind::Unit,
            Kind::Any,
        ] {
            assert_eq!(Kind::parse(kind.as_str()), Some(kind));
            assert!(crate::filter::validate(&kind.filter()).is_ok());
            assert!(crate::filter::validate(&kind.named("a*b")).is_ok());
        }
    }

    /// Covers the case: a computer name also matches the account with a dollar.
    #[test]
    fn a_computer_name_also_matches_the_account_with_a_dollar() {
        let filter = Kind::Computer.named("srv01");
        assert!(filter.contains("(sAMAccountName=srv01$)"));
        let with_dollar = Kind::Computer.named("srv01$");
        assert!(!with_dollar.contains("srv01$$"));
    }

    /// Covers the case: names cannot inject filter syntax.
    #[test]
    fn names_cannot_inject_filter_syntax() {
        let filter = Kind::User.named("x)(objectClass=*");
        assert!(crate::filter::validate(&filter).is_ok());
        assert!(filter.contains("x\\29\\28objectClass=*"));
    }

    /// Covers the case: identities are told apart.
    #[test]
    fn identities_are_told_apart() {
        assert!(matches!(
            Identity::parse("CN=Doe\\, Jane,DC=x"),
            Identity::Dn(_)
        ));
        assert!(matches!(
            Identity::parse("{12345678-9abc-def0-0123-456789abcdef}"),
            Identity::Filter(text) if text.starts_with("(objectGUID=\\78\\56")
        ));
        assert!(matches!(Identity::parse("jdoe"), Identity::Name(_)));
        assert_eq!(
            identity_filter(Kind::User, &Identity::parse("CN=a,DC=b")),
            None
        );
    }

    /// Covers the case: entries read attributes without regard to case.
    #[test]
    fn entries_read_attributes_without_regard_to_case() {
        let entry = Entry::new("CN=a,DC=b")
            .with("objectClass", &["top", "user"])
            .with("userAccountControl", &["512"]);
        assert_eq!(entry.class(), "user");
        assert_eq!(entry.integer("USERACCOUNTCONTROL"), Some(512));
        assert!(entry.text("mail").is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
