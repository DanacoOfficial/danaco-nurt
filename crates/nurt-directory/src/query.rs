// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::query
// Responsibility:   Reading the directory: resolving names, searching objects, reading group members and building the records of the results.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading the directory: resolving names, searching objects, reading group
//! members and building the records of the results.
//!
//! [`find`] is the whole of `directory.find`. The other functions are the
//! reading steps that the changing commands share: [`resolve`] turns a name,
//! an identifier or a distinguished name into one object and fails when there
//! is none or more than one, and [`read_members`] reads the members of a
//! group in the ranges in which Active Directory returns them.

use indexmap::IndexMap;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::CimObject;
use nurt_contracts::value::{Instant, Value};

use crate::convert::{instant_to_filetime, is_enabled, property};
use crate::filter::{self, BIT_AND, and, extensible, not, or};
use crate::model::{
    Directory, Entry, Identity, Kind, Scope, SearchRequest, identity_filter, member_of,
};

/// Seconds in one day.
const SECONDS_PER_DAY: i64 = 86_400;

/// Longest value of `inactive_days`; a larger number would leave the range of
/// a time.
pub const MAX_INACTIVE_DAYS: u32 = 36_500;

/// State of an account that `directory.find` selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountState {
    /// The account is disabled.
    Disabled,
    /// The account is locked out.
    Locked,
    /// The password expired or must be changed at the next logon.
    PasswordExpired,
    /// The account expired.
    Expired,
    /// The account has not logged on for `inactive_days`.
    Inactive,
}

impl AccountState {
    /// The state named by `text`.
    ///
    /// ```
    /// use nurt_directory::query::AccountState;
    ///
    /// assert_eq!(AccountState::parse("password_expired"), Some(AccountState::PasswordExpired));
    /// assert_eq!(AccountState::parse("sleepy"), None);
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "disabled" => Some(Self::Disabled),
            "locked" => Some(Self::Locked),
            "password_expired" => Some(Self::PasswordExpired),
            "expired" => Some(Self::Expired),
            "inactive" => Some(Self::Inactive),
            _ => None,
        }
    }
}

/// The parameters of `directory.find`.
#[derive(Debug, Clone)]
pub struct FindRequest {
    /// Kind of the objects.
    pub kind: Kind,
    /// Name, identifier or distinguished name; `*` is a wildcard in a name.
    pub name: Option<String>,
    /// Further condition as an LDAP filter.
    pub filter: Option<String>,
    /// Selects accounts in a state.
    pub state: Option<AccountState>,
    /// Days without a logon for [`AccountState::Inactive`].
    pub inactive_days: u32,
    /// Base of the search; the default naming context when absent.
    pub base: Option<String>,
    /// Part of the tree to search.
    pub scope: Scope,
    /// Attributes to return; the defaults of the kind when absent, all when
    /// `["*"]`.
    pub properties: Option<Vec<String>>,
    /// Group whose members are selected.
    pub members_of: Option<String>,
    /// Include members of nested groups.
    pub recursive: bool,
    /// Most objects to return.
    pub limit: Option<u64>,
}

impl FindRequest {
    /// A search of all objects of `kind` in the default naming context.
    #[must_use]
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            name: None,
            filter: None,
            state: None,
            inactive_days: 90,
            base: None,
            scope: Scope::Subtree,
            properties: None,
            members_of: None,
            recursive: false,
            limit: None,
        }
    }
}

/// Creates the error of an object that was not found.
fn not_found(kind: Kind, text: &str) -> Error {
    let what = match kind {
        Kind::Any => "object".to_owned(),
        other => other.as_str().to_owned(),
    };
    Error::new(
        ErrorCode::NotFound,
        format!("there is no {what} `{text}` in the directory"),
    )
    .with_found(text)
}

/// Reads the base name of the search: the given one or the default naming
/// context of the server.
///
/// # Errors
///
/// The error of the server when the context cannot be read.
pub fn base_of(directory: &mut dyn Directory, base: Option<&str>) -> Result<String> {
    match base {
        Some(given) if !given.trim().is_empty() => Ok(given.trim().to_owned()),
        _ => directory.naming_context(),
    }
}

/// Names of the attributes to request: those that the caller needs and
/// `objectClass`, without duplicates.
fn with_class(attributes: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in attributes.iter().copied().chain(["objectClass"]) {
        if !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            names.push(name.to_owned());
        }
    }
    names
}

/// The one object that `text` names.
///
/// # Errors
///
/// `E_NOT_FOUND` when no object of the kind matches and `E_INVALID_VALUE`
/// when more than one does; the second error lists the distinguished names.
pub fn resolve(
    directory: &mut dyn Directory,
    kind: Kind,
    text: &str,
    base: &str,
    attributes: &[&str],
) -> Result<Entry> {
    let wanted = with_class(attributes);
    let identity = Identity::parse(text);
    if let Identity::Dn(dn) = &identity {
        let request = SearchRequest {
            base: dn.clone(),
            scope: Scope::Base,
            filter: kind.filter(),
            attributes: wanted,
            limit: Some(1),
        };
        return directory
            .search(&request)?
            .into_iter()
            .next()
            .ok_or_else(|| not_found(kind, text));
    }
    let Some(selection) = identity_filter(kind, &identity) else {
        return Err(not_found(kind, text));
    };
    let request = SearchRequest {
        base: base.to_owned(),
        scope: Scope::Subtree,
        filter: selection,
        attributes: wanted,
        limit: Some(2),
    };
    let mut found = directory.search(&request)?;
    match found.len() {
        0 => Err(not_found(kind, text)),
        1 => Ok(found.remove(0)),
        _ => {
            let names: Vec<String> = found.iter().map(|entry| entry.dn.clone()).collect();
            let mut error = Error::new(
                ErrorCode::InvalidValue,
                format!("`{text}` matches more than one object; use the distinguished name"),
            )
            .with_found(text);
            for name in names {
                error = error.with_sample(name);
            }
            Err(error)
        }
    }
}

/// The distinguished names of the members of a group, read in the ranges in
/// which Active Directory returns the attribute `member`.
///
/// # Errors
///
/// The error of the server.
pub fn read_members(directory: &mut dyn Directory, group_dn: &str) -> Result<Vec<String>> {
    let mut members: Vec<String> = Vec::new();
    let mut start = 0_u64;
    loop {
        let attribute = format!("member;range={start}-*");
        let request = SearchRequest::object(group_dn, &[attribute.as_str()]);
        let Some(entry) = directory.search(&request)?.into_iter().next() else {
            break;
        };
        let mut next = None;
        for (name, values) in &entry.attributes {
            let lower = name.to_ascii_lowercase();
            if lower != "member" && !lower.starts_with("member;range=") {
                continue;
            }
            members.extend(
                values
                    .iter()
                    .map(|value| String::from_utf8_lossy(value).into_owned()),
            );
            if let Some((_, range)) = lower.split_once(";range=")
                && let Some((_, end)) = range.split_once('-')
                && end != "*"
            {
                next = end.parse::<u64>().ok().map(|last| last + 1);
            }
        }
        match next {
            Some(following) => start = following,
            None => break,
        }
    }
    Ok(members)
}

/// Seconds since the Unix epoch of an instant.
fn unix_seconds(now: Instant) -> i64 {
    now.as_unix_nanos() / 1_000_000_000
}

/// The `FILETIME` of `days` before `now`.
fn days_before(now: Instant, days: u32) -> Result<i64> {
    let moment = unix_seconds(now) - i64::from(days) * SECONDS_PER_DAY;
    Instant::from_unix_seconds(moment)
        .and_then(instant_to_filetime)
        .ok_or_else(|| Error::new(ErrorCode::InvalidValue, "the time is out of range"))
}

/// Filter of the accounts in a state.
///
/// # Errors
///
/// `E_INVALID_VALUE` when the time of the condition leaves the range of a
/// time.
pub fn state_filter(
    directory: &mut dyn Directory,
    state: AccountState,
    inactive_days: u32,
    now: Instant,
) -> Result<String> {
    let disabled = extensible("userAccountControl", BIT_AND, "2");
    let now_ticks = instant_to_filetime(now)
        .ok_or_else(|| Error::new(ErrorCode::InvalidValue, "the time is out of range"))?;
    Ok(match state {
        AccountState::Disabled => disabled,
        AccountState::Locked => "(lockoutTime>=1)".to_owned(),
        AccountState::Expired => and(&[
            "(accountExpires>=1)".to_owned(),
            not("(accountExpires=9223372036854775807)"),
            format!("(accountExpires<={now_ticks})"),
        ]),
        AccountState::Inactive => and(&[
            not(&disabled),
            format!(
                "(lastLogonTimestamp<={})",
                days_before(now, inactive_days.min(MAX_INACTIVE_DAYS))?
            ),
        ]),
        AccountState::PasswordExpired => {
            let context = directory.naming_context()?;
            let domain = directory
                .search(&SearchRequest::object(&context, &["maxPwdAge"]))?
                .into_iter()
                .next();
            let age_ticks = domain
                .and_then(|entry| entry.integer("maxPwdAge"))
                .unwrap_or(0);
            let never = extensible("userAccountControl", BIT_AND, "65536");
            let mut conditions = vec!["(pwdLastSet=0)".to_owned()];
            if age_ticks < 0 {
                let expired_before = now_ticks.saturating_add(age_ticks);
                conditions.push(format!("(pwdLastSet<={expired_before})"));
            }
            and(&[not(&disabled), not(&never), or(&conditions)])
        }
    })
}

/// Attributes to request for the properties of a call.
fn requested(kind: Kind, properties: Option<&[String]>) -> Vec<String> {
    match properties {
        Some(list) if !list.is_empty() => {
            let mut names: Vec<String> = list.to_vec();
            if !names.iter().any(|name| name == "*") {
                for needed in ["objectClass", "userAccountControl"] {
                    if !names.iter().any(|name| name.eq_ignore_ascii_case(needed)) {
                        names.push(needed.to_owned());
                    }
                }
            }
            names
        }
        _ => {
            let mut names: Vec<String> = kind
                .default_properties()
                .iter()
                .map(|name| (*name).to_owned())
                .collect();
            names.push("objectClass".to_owned());
            names
        }
    }
}

/// The record of an entry: the class, the distinguished name as the path and
/// the properties in the order requested; the computed property `enabled` is
/// added for accounts.
#[must_use]
pub fn object(entry: &Entry, properties: Option<&[String]>) -> CimObject {
    let listed: Vec<String> = match properties {
        Some(list) if !list.is_empty() && !list.iter().any(|name| name == "*") => list.to_vec(),
        _ => {
            let mut names: Vec<String> = entry.attributes.keys().cloned().collect();
            names.sort_by_key(|name| name.to_lowercase());
            names
        }
    };
    let mut shown: IndexMap<String, Value> = IndexMap::new();
    shown.insert(
        "distinguishedName".to_owned(),
        Value::Text(entry.dn.clone()),
    );
    for name in listed {
        let Some((key, values)) = entry
            .attributes
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(&name))
        else {
            continue;
        };
        if key.eq_ignore_ascii_case("distinguishedName") {
            continue;
        }
        if let Some(value) = property(key, values) {
            shown.insert(key.clone(), value);
        }
    }
    if let Some(flags) = entry.integer("userAccountControl") {
        shown.insert("enabled".to_owned(), Value::Bool(is_enabled(flags)));
    }
    CimObject {
        class: entry.class(),
        path: entry.dn.clone(),
        properties: shown,
    }
}

/// The objects that `directory.find` selects.
///
/// # Errors
///
/// `E_INVALID_VALUE` for an invalid filter or a state that does not apply to
/// the kind, `E_NOT_FOUND` for a group or a base that does not exist, and the
/// error of the server.
pub fn find(
    directory: &mut dyn Directory,
    request: &FindRequest,
    now: Instant,
) -> Result<Vec<CimObject>> {
    let mut base = base_of(directory, request.base.as_deref())?;
    let mut scope = request.scope;
    let mut parts: Vec<String> = Vec::new();
    match request.name.as_deref() {
        None => parts.push(request.kind.filter()),
        Some(text) => match Identity::parse(text) {
            Identity::Dn(dn) => {
                base = dn;
                scope = Scope::Base;
                parts.push(request.kind.filter());
            }
            other => parts.push(
                identity_filter(request.kind, &other).unwrap_or_else(|| request.kind.filter()),
            ),
        },
    }
    if let Some(group) = request.members_of.as_deref() {
        let context = base_of(directory, request.base.as_deref())?;
        let entry = resolve(directory, Kind::Group, group, &context, &[])?;
        parts.push(member_of(&entry.dn, request.recursive));
    }
    if let Some(state) = request.state {
        if matches!(request.kind, Kind::Group | Kind::Unit) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`state` selects accounts; it does not apply to the kind `{}`",
                    request.kind.as_str()
                ),
            ));
        }
        parts.push(state_filter(directory, state, request.inactive_days, now)?);
    }
    if let Some(extra) = request.filter.as_deref() {
        filter::validate(extra)?;
        parts.push(extra.to_owned());
    }
    let attributes = requested(request.kind, request.properties.as_deref());
    let search = SearchRequest {
        base,
        scope,
        filter: and(&parts),
        attributes,
        limit: request.limit,
    };
    let entries = directory.search(&search)?;
    Ok(entries
        .iter()
        .map(|entry| object(entry, request.properties.as_deref()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryDirectory;

    const BASE: &str = "DC=corp,DC=example";

    /// Creates a user entry with the flags for the tests.
    fn user(name: &str, flags: &str) -> Entry {
        Entry::new(format!("CN={name},OU=Staff,{BASE}"))
            .with(
                "objectClass",
                &["top", "person", "organizationalPerson", "user"],
            )
            .with("sAMAccountName", &[name])
            .with("userAccountControl", &[flags])
    }

    /// Creates the directory used by the tests.
    fn directory() -> MemoryDirectory {
        let mut dir = MemoryDirectory::new(BASE);
        dir.insert(
            Entry::new(format!("OU=Staff,{BASE}"))
                .with("objectClass", &["top", "organizationalUnit"]),
        );
        dir.insert(user("alice", "512"));
        dir.insert(user("alex", "514").with("lockoutTime", &["132000000000000000"]));
        dir.insert(
            Entry::new(format!("CN=Ops,OU=Staff,{BASE}"))
                .with("objectClass", &["top", "group"])
                .with("sAMAccountName", &["ops"])
                .with("member", &[format!("CN=alice,OU=Staff,{BASE}").as_str()]),
        );
        dir
    }

    /// Returns the fixed current instant for the tests.
    fn now() -> Instant {
        "2026-12-03T12:00:00Z".parse().unwrap()
    }

    /// Returns the paths of the objects for the tests.
    fn names(objects: &[CimObject]) -> Vec<String> {
        objects.iter().map(|object| object.path.clone()).collect()
    }

    /// Covers the case: a kind and a wildcard select objects.
    #[test]
    fn a_kind_and_a_wildcard_select_objects() {
        let mut dir = directory();
        let mut request = FindRequest::new(Kind::User);
        request.name = Some("al*".to_owned());
        let found = find(&mut dir, &request, now()).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].class, "user");
        assert_eq!(found[0].properties["enabled"], Value::Bool(true));
        assert_eq!(found[1].properties["enabled"], Value::Bool(false));
    }

    /// Covers the case: a distinguished name reads one object.
    #[test]
    fn a_distinguished_name_reads_one_object() {
        let mut dir = directory();
        let mut request = FindRequest::new(Kind::Any);
        request.name = Some(format!("CN=alice,OU=Staff,{BASE}"));
        let found = find(&mut dir, &request, now()).unwrap();
        assert_eq!(names(&found), [format!("CN=alice,OU=Staff,{BASE}")]);
    }

    /// Covers the case: the members of a group are selected through the group name.
    #[test]
    fn the_members_of_a_group_are_selected_through_the_group_name() {
        let mut dir = directory();
        let mut request = FindRequest::new(Kind::User);
        request.members_of = Some("ops".to_owned());
        let found = find(&mut dir, &request, now()).unwrap();
        assert_eq!(names(&found), [format!("CN=alice,OU=Staff,{BASE}")]);
    }

    /// Covers the case: states select accounts.
    #[test]
    fn states_select_accounts() {
        let mut dir = directory();
        let mut request = FindRequest::new(Kind::User);
        request.state = Some(AccountState::Disabled);
        assert_eq!(
            names(&find(&mut dir, &request, now()).unwrap()),
            [format!("CN=alex,OU=Staff,{BASE}")]
        );
        request.state = Some(AccountState::Locked);
        assert_eq!(find(&mut dir, &request, now()).unwrap().len(), 1);
        let mut groups = FindRequest::new(Kind::Group);
        groups.state = Some(AccountState::Disabled);
        assert_eq!(
            find(&mut dir, &groups, now()).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: a malformed filter never reaches the server.
    #[test]
    fn a_malformed_filter_never_reaches_the_server() {
        let mut dir = directory();
        let mut request = FindRequest::new(Kind::User);
        request.filter = Some("(cn=a".to_owned());
        assert_eq!(
            find(&mut dir, &request, now()).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: requested properties keep their order.
    #[test]
    fn requested_properties_keep_their_order() {
        let mut dir = directory();
        let mut request = FindRequest::new(Kind::User);
        request.name = Some("alice".to_owned());
        request.properties = Some(vec![
            "userAccountControl".to_owned(),
            "sAMAccountName".to_owned(),
        ]);
        let found = find(&mut dir, &request, now()).unwrap();
        let keys: Vec<&str> = found[0].properties.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "distinguishedName",
                "userAccountControl",
                "sAMAccountName",
                "enabled"
            ]
        );
    }

    /// Covers the case: resolving reports missing and ambiguous names.
    #[test]
    fn resolving_reports_missing_and_ambiguous_names() {
        let mut dir = directory();
        let missing = resolve(&mut dir, Kind::User, "nobody", BASE, &[]).unwrap_err();
        assert_eq!(missing.code(), ErrorCode::NotFound);
        let many = resolve(&mut dir, Kind::User, "al*", BASE, &[]).unwrap_err();
        assert_eq!(many.code(), ErrorCode::InvalidValue);
        let one = resolve(&mut dir, Kind::User, "alice", BASE, &[]).unwrap();
        assert_eq!(one.dn, format!("CN=alice,OU=Staff,{BASE}"));
    }

    /// Covers the case: members are read through the range attribute.
    #[test]
    fn members_are_read_through_the_range_attribute() {
        let mut dir = directory();
        let members = read_members(&mut dir, &format!("CN=Ops,OU=Staff,{BASE}")).unwrap();
        assert_eq!(members, [format!("CN=alice,OU=Staff,{BASE}")]);
    }

    /// Covers the case: the filter of a state is valid ldap.
    #[test]
    fn the_filter_of_a_state_is_valid_ldap() {
        let mut dir = directory();
        for state in [
            AccountState::Disabled,
            AccountState::Locked,
            AccountState::PasswordExpired,
            AccountState::Expired,
            AccountState::Inactive,
        ] {
            let text = state_filter(&mut dir, state, 90, now()).unwrap();
            assert!(filter::validate(&text).is_ok(), "{text}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
