// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::change
// Responsibility:   Planning of `directory.create`, `directory.modify` and `directory.remove`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Planning of `directory.create`, `directory.modify` and `directory.remove`.
//!
//! Every function reads the directory, checks what can be checked before the
//! change (the container exists, the name is free, the object is not a
//! critical system object) and returns a [`Plan`]; nothing is written until
//! [`crate::plan::apply`] runs.

use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::convert::{UAC_DISABLED, UAC_NORMAL_ACCOUNT, UAC_WORKSTATION};
use crate::dn::{domain_of, escape_rdn_value, is_distinguished_name, is_within, join, parent, rdn};
use crate::filter::equals;
use crate::model::{Directory, Kind, Modification, SearchRequest};
use crate::plan::{Operation, Plan, State, attributes_state, object_target};
use crate::query::{base_of, resolve};
use crate::secret::{check_password, unicode_pwd};

/// Longest relative name of an object, in characters (the limit of `cn`).
pub const MAX_NAME_LENGTH: usize = 64;

/// Longest `sAMAccountName`, in characters.
pub const MAX_ACCOUNT_NAME_LENGTH: usize = 20;

/// Longest name of a computer before the trailing `$`, in characters (the
/// limit of a NetBIOS name).
pub const MAX_COMPUTER_NAME_LENGTH: usize = 15;

/// Characters that a `sAMAccountName` cannot contain.
const ACCOUNT_NAME_FORBIDDEN: &str = "\"/\\[]:;|=,+*?<>@";

/// Attributes that a program changes only through its own command or never.
const PROTECTED_ATTRIBUTES: [&str; 8] = [
    "objectClass",
    "objectGUID",
    "objectSid",
    "unicodePwd",
    "userPassword",
    "distinguishedName",
    "memberOf",
    "member",
];

/// Scope of a new group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupScope {
    /// Members from the own domain, usable in the whole forest.
    Global,
    /// Members from any domain, usable in the own domain.
    DomainLocal,
    /// Members from any domain, usable in the whole forest.
    Universal,
}

impl GroupScope {
    /// The scope named by `text`.
    ///
    /// ```
    /// use nurt_directory::change::GroupScope;
    ///
    /// assert_eq!(GroupScope::parse("domain_local"), Some(GroupScope::DomainLocal));
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "global" => Some(Self::Global),
            "domain_local" => Some(Self::DomainLocal),
            "universal" => Some(Self::Universal),
            _ => None,
        }
    }

    /// Value of `groupType` for a group of this scope.
    ///
    /// ```
    /// use nurt_directory::change::GroupScope;
    ///
    /// assert_eq!(GroupScope::Global.group_type(true), -2_147_483_646);
    /// assert_eq!(GroupScope::Universal.group_type(false), 8);
    /// ```
    /// The example shows the use of `group_type`.
    #[must_use]
    pub const fn group_type(self, security: bool) -> i64 {
        let scope: i64 = match self {
            Self::Global => 2,
            Self::DomainLocal => 4,
            Self::Universal => 8,
        };
        if security {
            scope + i32::MIN as i64
        } else {
            scope
        }
    }
}

/// The parameters of `directory.create`.
#[derive(Debug, Clone)]
pub struct CreateRequest {
    /// Kind of the new object: user, group, computer or unit.
    pub kind: Kind,
    /// Name of the object.
    pub name: String,
    /// Container of the new object; the default container of the kind when
    /// absent.
    pub container: Option<String>,
    /// Further attributes, which also replace the defaults of the command.
    pub attributes: Vec<(String, Vec<String>)>,
    /// Initial password of a user or a computer.
    pub password: Option<String>,
    /// Whether a user account is enabled; enabled when a password is given.
    pub enabled: Option<bool>,
    /// Scope of a new group.
    pub group_scope: GroupScope,
    /// A new group is a security group (not a distribution group).
    pub security: bool,
    /// The connection is encrypted; a password is sent only then.
    pub secure: bool,
    /// Base name of the domain; the default naming context when absent.
    pub base: Option<String>,
}

impl CreateRequest {
    /// A request for an object of `kind` named `name`.
    #[must_use]
    pub fn new(kind: Kind, name: &str) -> Self {
        Self {
            kind,
            name: name.to_owned(),
            container: None,
            attributes: Vec::new(),
            password: None,
            enabled: None,
            group_scope: GroupScope::Global,
            security: true,
            secure: true,
            base: None,
        }
    }
}

/// Creates the error of an invalid value with the message.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// Text of a value that goes into a name or an attribute: not empty and
/// without control characters.
fn check_text(label: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(invalid(format!("{label} is empty")));
    }
    if text.chars().any(char::is_control) {
        return Err(invalid(format!("{label} has a control character")).with_found(text));
    }
    Ok(())
}

/// Checks the name of a new object.
fn check_name(kind: Kind, name: &str) -> Result<()> {
    check_text("the name", name)?;
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(invalid(format!(
            "the name is longer than {MAX_NAME_LENGTH} characters"
        ))
        .with_found(name));
    }
    if kind == Kind::Computer
        && name.trim_end_matches('$').chars().count() > MAX_COMPUTER_NAME_LENGTH
    {
        return Err(invalid(format!(
            "the name of a computer is longer than {MAX_COMPUTER_NAME_LENGTH} characters"
        ))
        .with_found(name));
    }
    Ok(())
}

/// Checks a `sAMAccountName`.
fn check_account_name(name: &str) -> Result<()> {
    check_text("the account name", name)?;
    if name.chars().count() > MAX_ACCOUNT_NAME_LENGTH {
        return Err(invalid(format!(
            "the account name `{name}` is longer than {MAX_ACCOUNT_NAME_LENGTH} characters; give `sAMAccountName` in `attributes`"
        ))
        .with_found(name));
    }
    if let Some(bad) = name.chars().find(|c| ACCOUNT_NAME_FORBIDDEN.contains(*c)) {
        return Err(invalid(format!(
            "the account name `{name}` has the character `{bad}`, which is not allowed"
        ))
        .with_found(name));
    }
    if name.ends_with('.') {
        return Err(
            invalid(format!("the account name `{name}` ends with a period")).with_found(name),
        );
    }
    Ok(())
}

/// Checks the name of an attribute that a program writes.
fn check_attribute_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let well_formed = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !well_formed {
        return Err(invalid(format!("`{name}` is not an attribute name")).with_found(name));
    }
    Ok(())
}

/// Checks that the attribute name is valid and may be written.
fn check_writable(name: &str) -> Result<()> {
    check_attribute_name(name)?;
    if PROTECTED_ATTRIBUTES
        .iter()
        .any(|protected| protected.eq_ignore_ascii_case(name))
    {
        let fix = match name.to_ascii_lowercase().as_str() {
            "member" | "memberof" => "directory.member",
            "unicodepwd" | "userpassword" => "directory.password",
            _ => "directory.create",
        };
        return Err(invalid(format!(
            "the attribute `{name}` is not written with `directory.modify`; see `{fix}`"
        ))
        .with_found(name));
    }
    Ok(())
}

/// Converts the text values into byte values.
pub(crate) fn bytes_of(values: &[String]) -> Vec<Vec<u8>> {
    values
        .iter()
        .map(|value| value.as_bytes().to_vec())
        .collect()
}

/// Whether the object exists.
fn object_exists(directory: &mut dyn Directory, dn: &str) -> Result<bool> {
    match directory.search(&SearchRequest::object(dn, &["objectClass"])) {
        Ok(found) => Ok(!found.is_empty()),
        Err(error) if error.code() == ErrorCode::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Fails with `E_NOT_FOUND` when the container does not exist.
fn require_container(directory: &mut dyn Directory, dn: &str) -> Result<()> {
    if object_exists(directory, dn)? {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::NotFound,
            format!("the container `{dn}` does not exist"),
        )
        .with_found(dn))
    }
}

/// Sets the values of the attribute, replacing any existing ones.
fn set_attribute(attributes: &mut Vec<(String, Vec<Vec<u8>>)>, name: &str, values: Vec<Vec<u8>>) {
    if let Some(slot) = attributes
        .iter_mut()
        .find(|(held, _)| held.eq_ignore_ascii_case(name))
    {
        slot.1 = values;
    } else {
        attributes.push((name.to_owned(), values));
    }
}

/// Returns the first value of the attribute as text.
fn attribute_text(attributes: &[(String, Vec<Vec<u8>>)], name: &str) -> Option<String> {
    attributes
        .iter()
        .find(|(held, _)| held.eq_ignore_ascii_case(name))
        .and_then(|(_, values)| values.first())
        .and_then(|value| String::from_utf8(value.clone()).ok())
}

/// Plans the creation of an object.
///
/// A user is created disabled and enabled in a second operation once the
/// password is set, because a directory server refuses an enabled account
/// without a password.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a name, an attribute or a combination of parameters
/// that is not valid, `E_NOT_FOUND` when the container does not exist,
/// `E_EXISTS` when the distinguished name or the account name is taken, and
/// the error of the server for what it refuses.
pub fn plan_create(directory: &mut dyn Directory, request: &CreateRequest) -> Result<Plan> {
    let kind = request.kind;
    if kind == Kind::Any {
        return Err(invalid(
            "`kind` of a new object is user, group, computer or unit",
        ));
    }
    check_name(kind, &request.name)?;
    let base = base_of(directory, request.base.as_deref())?;
    let container = match request.container.as_deref() {
        Some(given) if is_distinguished_name(given) => given.to_owned(),
        Some(given) => {
            return Err(invalid(format!("`{given}` is not a distinguished name")).with_found(given));
        }
        None if kind.default_container().is_empty() => base.clone(),
        None => join(kind.default_container(), &base),
    };
    require_container(directory, &container)?;
    let name = if kind == Kind::Computer {
        request.name.trim_end_matches('$')
    } else {
        request.name.as_str()
    };
    let relative = format!("{}={}", kind.rdn_attribute(), escape_rdn_value(name));
    let dn = join(&relative, &container);
    if object_exists(directory, &dn)? {
        return Err(Error::new(ErrorCode::Exists, format!("`{dn}` already exists")).with_found(dn));
    }

    let classes: Vec<String> = kind
        .object_classes()
        .iter()
        .map(|c| (*c).to_owned())
        .collect();
    let mut attributes: Vec<(String, Vec<Vec<u8>>)> =
        vec![("objectClass".to_owned(), bytes_of(&classes))];
    match kind {
        Kind::User => {
            set_attribute(
                &mut attributes,
                "sAMAccountName",
                bytes_of(&[name.to_owned()]),
            );
            if let Some(domain) = domain_of(&base) {
                set_attribute(
                    &mut attributes,
                    "userPrincipalName",
                    bytes_of(&[format!("{name}@{domain}")]),
                );
            }
            let flags = UAC_NORMAL_ACCOUNT | UAC_DISABLED;
            set_attribute(
                &mut attributes,
                "userAccountControl",
                bytes_of(&[flags.to_string()]),
            );
        }
        Kind::Group => {
            set_attribute(
                &mut attributes,
                "sAMAccountName",
                bytes_of(&[name.to_owned()]),
            );
            let group_type = request.group_scope.group_type(request.security);
            set_attribute(
                &mut attributes,
                "groupType",
                bytes_of(&[group_type.to_string()]),
            );
        }
        Kind::Computer => {
            set_attribute(
                &mut attributes,
                "sAMAccountName",
                bytes_of(&[format!("{name}$")]),
            );
            let flags = UAC_WORKSTATION | 0x20;
            set_attribute(
                &mut attributes,
                "userAccountControl",
                bytes_of(&[flags.to_string()]),
            );
        }
        Kind::Unit | Kind::Any => {}
    }
    for (attribute, values) in &request.attributes {
        check_attribute_name(attribute)?;
        if PROTECTED_ATTRIBUTES
            .iter()
            .any(|protected| protected.eq_ignore_ascii_case(attribute))
        {
            return Err(invalid(format!(
                "the attribute `{attribute}` is set by the command itself"
            ))
            .with_found(attribute.clone()));
        }
        if values.is_empty() {
            continue;
        }
        for value in values {
            check_text(&format!("a value of `{attribute}`"), value)?;
        }
        set_attribute(&mut attributes, attribute, bytes_of(values));
    }
    if let Some(account) = attribute_text(&attributes, "sAMAccountName") {
        check_account_name(account.trim_end_matches('$'))?;
        let request = SearchRequest {
            base: base.clone(),
            scope: crate::model::Scope::Subtree,
            filter: equals("sAMAccountName", &account),
            attributes: vec!["objectClass".to_owned()],
            limit: Some(1),
        };
        if !directory.search(&request)?.is_empty() {
            return Err(Error::new(
                ErrorCode::Exists,
                format!("the account name `{account}` is already in use"),
            )
            .with_found(account));
        }
    }

    let mut operations = vec![Operation::Add {
        dn: dn.clone(),
        attributes,
    }];
    let mut notes = Vec::new();
    match (kind, request.password.as_deref()) {
        (Kind::User | Kind::Computer, Some(password)) => {
            if !request.secure {
                return Err(invalid(
                    "a password is sent only over an encrypted connection; use `tls: ldaps` or `tls: starttls`",
                ));
            }
            check_password(password)?;
            let mut changes = vec![Modification::Replace(
                "unicodePwd".to_owned(),
                vec![unicode_pwd(password)],
            )];
            if kind == Kind::User {
                let flags = if request.enabled.unwrap_or(true) {
                    UAC_NORMAL_ACCOUNT
                } else {
                    UAC_NORMAL_ACCOUNT | UAC_DISABLED
                };
                changes.push(Modification::Replace(
                    "userAccountControl".to_owned(),
                    bytes_of(&[flags.to_string()]),
                ));
            }
            operations.push(Operation::Modify {
                dn: dn.clone(),
                changes,
            });
        }
        (Kind::Group | Kind::Unit, Some(_)) => {
            return Err(invalid("a password applies to a user or a computer"));
        }
        (Kind::User, None) => {
            if request.enabled == Some(true) {
                return Err(invalid(
                    "an account is enabled only with a password; give `password` or create it disabled",
                ));
            }
            notes.push(
                "the account is created disabled; set a password with `directory.password` and enable it with `directory.account`"
                    .to_owned(),
            );
        }
        _ => {}
    }
    let after = attributes_state(&dn, &[("objectClass".to_owned(), Some(classes))]);
    Ok(Plan {
        operations,
        states: vec![State::new(object_target(&dn), None, Some(after))],
        irreversible: None,
        unchanged: None,
        notes,
    })
}

/// The parameters of `directory.modify`.
#[derive(Debug, Clone)]
pub struct ModifyRequest {
    /// Kind of the object.
    pub kind: Kind,
    /// Name, identifier or distinguished name of the object.
    pub name: String,
    /// Attributes whose values are replaced; no value clears the attribute.
    pub set: Vec<(String, Vec<String>)>,
    /// Values added to attributes.
    pub add: Vec<(String, Vec<String>)>,
    /// Values removed from attributes.
    pub remove: Vec<(String, Vec<String>)>,
    /// New name of the object.
    pub rename: Option<String>,
    /// Container to move the object to.
    pub move_to: Option<String>,
    /// Base name of the domain; the default naming context when absent.
    pub base: Option<String>,
}

impl ModifyRequest {
    /// A request that changes nothing yet.
    #[must_use]
    pub fn new(kind: Kind, name: &str) -> Self {
        Self {
            kind,
            name: name.to_owned(),
            set: Vec::new(),
            add: Vec::new(),
            remove: Vec::new(),
            rename: None,
            move_to: None,
            base: None,
        }
    }
}

struct Touched {
    name: String,
    before: Vec<String>,
    after: Vec<String>,
}

/// Returns the touched attribute by name for mutation.
fn touched_mut<'a>(touched: &'a mut [Touched], name: &str) -> Option<&'a mut Touched> {
    touched
        .iter_mut()
        .find(|item| item.name.eq_ignore_ascii_case(name))
}

/// Returns the state of the touched attributes before or after the change.
fn state_attributes(touched: &[Touched], after: bool) -> Vec<(String, Option<Vec<String>>)> {
    touched
        .iter()
        .map(|item| {
            let values = if after { &item.after } else { &item.before };
            (
                item.name.clone(),
                if values.is_empty() {
                    None
                } else {
                    Some(values.clone())
                },
            )
        })
        .collect()
}

/// Plans the change of an object.
///
/// The plan records the values of every attribute before and after, so that
/// `undo` restores them exactly.
///
/// # Errors
///
/// `E_INVALID_VALUE` for an attribute that the command does not write or a
/// name that is not valid, `E_NOT_FOUND` for an object or a container that
/// does not exist, `E_EXISTS` when the new name is taken, and the error of the
/// server.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Plans the modification of the object from the request.
pub fn plan_modify(directory: &mut dyn Directory, request: &ModifyRequest) -> Result<Plan> {
    let mut touched: Vec<Touched> = Vec::new();
    for (name, values) in request
        .set
        .iter()
        .chain(&request.add)
        .chain(&request.remove)
    {
        check_writable(name)?;
        for value in values {
            check_text(&format!("a value of `{name}`"), value)?;
        }
        if touched_mut(&mut touched, name).is_none() {
            touched.push(Touched {
                name: name.clone(),
                before: Vec::new(),
                after: Vec::new(),
            });
        }
    }
    let base = base_of(directory, request.base.as_deref())?;
    let names: Vec<&str> = touched.iter().map(|item| item.name.as_str()).collect();
    let entry = resolve(directory, request.kind, &request.name, &base, &names)?;
    for item in &mut touched {
        item.before = entry.texts(&item.name);
        item.after = item.before.clone();
    }
    for (name, values) in &request.set {
        if let Some(item) = touched_mut(&mut touched, name) {
            item.after.clone_from(values);
        }
    }
    for (name, values) in &request.add {
        if let Some(item) = touched_mut(&mut touched, name) {
            for value in values {
                if !item
                    .after
                    .iter()
                    .any(|held| held.eq_ignore_ascii_case(value))
                {
                    item.after.push(value.clone());
                }
            }
        }
    }
    for (name, values) in &request.remove {
        if let Some(item) = touched_mut(&mut touched, name) {
            item.after
                .retain(|held| !values.iter().any(|gone| gone.eq_ignore_ascii_case(held)));
        }
    }
    let mut changes = Vec::new();
    for item in &touched {
        if item.before == item.after {
            continue;
        }
        let stored = entry
            .attributes
            .keys()
            .find(|held| held.eq_ignore_ascii_case(&item.name))
            .cloned()
            .unwrap_or_else(|| item.name.clone());
        changes.push(if item.after.is_empty() {
            Modification::Delete(stored, Vec::new())
        } else if item.before.is_empty() {
            Modification::Add(stored, bytes_of(&item.after))
        } else {
            Modification::Replace(stored, bytes_of(&item.after))
        });
    }

    let mut operations = Vec::new();
    if !changes.is_empty() {
        operations.push(Operation::Modify {
            dn: entry.dn.clone(),
            changes,
        });
    }
    let mut new_dn = entry.dn.clone();
    if request.rename.is_some() || request.move_to.is_some() {
        let (attribute, old_value) = rdn(&entry.dn)?;
        let new_rdn = match request.rename.as_deref() {
            Some(name) => {
                check_name(request.kind, name)?;
                format!("{attribute}={}", escape_rdn_value(name))
            }
            None => format!("{attribute}={old_value}"),
        };
        let new_parent = match request.move_to.as_deref() {
            Some(target) if is_distinguished_name(target) => {
                require_container(directory, target)?;
                target.to_owned()
            }
            Some(target) => {
                return Err(
                    invalid(format!("`{target}` is not a distinguished name")).with_found(target)
                );
            }
            None => parent(&entry.dn)?,
        };
        let candidate = join(&new_rdn, &new_parent);
        let unchanged = is_within(&candidate, &entry.dn) && is_within(&entry.dn, &candidate);
        if !unchanged {
            if object_exists(directory, &candidate)? {
                return Err(
                    Error::new(ErrorCode::Exists, format!("`{candidate}` already exists"))
                        .with_found(candidate),
                );
            }
            operations.push(Operation::Rename {
                dn: entry.dn.clone(),
                rdn: new_rdn,
                parent: request.move_to.clone(),
            });
            new_dn = candidate;
        }
    }
    if operations.is_empty() {
        return Ok(Plan::unchanged(format!(
            "`{}` already has the requested values",
            entry.dn
        )));
    }
    let before = attributes_state(&entry.dn, &state_attributes(&touched, false));
    let after = attributes_state(&new_dn, &state_attributes(&touched, true));
    Ok(Plan {
        operations,
        states: vec![State::new(
            object_target(&entry.dn),
            Some(before),
            Some(after),
        )],
        irreversible: None,
        unchanged: None,
        notes: Vec::new(),
    })
}

/// The parameters of `directory.remove`.
#[derive(Debug, Clone)]
pub struct RemoveRequest {
    /// Kind of the object.
    pub kind: Kind,
    /// Name, identifier or distinguished name of the object.
    pub name: String,
    /// Delete the objects below it too.
    pub recursive: bool,
    /// Base name of the domain; the default naming context when absent.
    pub base: Option<String>,
}

/// Most objects below the object that the plan counts.
const COUNT_LIMIT: u64 = 10_001;

/// Why the removal of an object cannot be undone.
pub const REMOVE_REASON: &str = "a deleted directory object returns with a new identifier (SID and GUID), without its password and without its memberships; only the Recycle Bin of the domain can restore it";

/// Plans the removal of an object.
///
/// # Errors
///
/// `E_NOT_FOUND` or `E_INVALID_VALUE` when the object is not found or not
/// unique, `E_INVALID_VALUE` for a critical system object, `E_IN_USE` for an
/// object that has others below it while `recursive` is not set, and the
/// error of the server.
pub fn plan_remove(directory: &mut dyn Directory, request: &RemoveRequest) -> Result<Plan> {
    let base = base_of(directory, request.base.as_deref())?;
    let entry = resolve(
        directory,
        request.kind,
        &request.name,
        &base,
        &["isCriticalSystemObject"],
    )?;
    let critical = entry
        .text("isCriticalSystemObject")
        .is_some_and(|flag| flag.eq_ignore_ascii_case("TRUE"));
    if critical || entry.dn.eq_ignore_ascii_case(&base) {
        return Err(invalid(format!(
            "`{}` is a critical object of the directory and is not removed",
            entry.dn
        ))
        .with_found(entry.dn));
    }
    let below = directory.search(&SearchRequest {
        base: entry.dn.clone(),
        scope: crate::model::Scope::Subtree,
        filter: "(objectClass=*)".to_owned(),
        attributes: vec!["objectClass".to_owned()],
        limit: Some(COUNT_LIMIT),
    })?;
    let children = below.len().saturating_sub(1);
    if children > 0 && !request.recursive {
        return Err(Error::new(
            ErrorCode::InUse,
            format!(
                "`{}` has {children} objects below it; give `recursive: true` to delete them too",
                entry.dn
            ),
        )
        .with_found(entry.dn));
    }
    let mut notes = Vec::new();
    if children > 0 {
        let shown = if children >= usize::try_from(COUNT_LIMIT).unwrap_or(usize::MAX) - 1 {
            format!("at least {children}")
        } else {
            children.to_string()
        };
        notes.push(format!("{shown} objects below it are deleted too"));
    }
    let classes = entry.texts("objectClass");
    let before = attributes_state(&entry.dn, &[("objectClass".to_owned(), Some(classes))]);
    Ok(Plan {
        operations: vec![Operation::Delete {
            dn: entry.dn.clone(),
            subtree: children > 0,
        }],
        states: vec![State::new(object_target(&entry.dn), Some(before), None)],
        irreversible: Some(REMOVE_REASON.to_owned()),
        unchanged: None,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryDirectory;
    use crate::model::Entry;

    const BASE: &str = "DC=corp,DC=example";

    /// Creates the directory used by the tests.
    fn directory() -> MemoryDirectory {
        let mut dir = MemoryDirectory::new(BASE);
        dir.insert(
            Entry::new(format!("CN=Users,{BASE}")).with("objectClass", &["top", "container"]),
        );
        dir.insert(
            Entry::new(format!("CN=Computers,{BASE}")).with("objectClass", &["top", "container"]),
        );
        dir.insert(
            Entry::new(format!("OU=Staff,{BASE}"))
                .with("objectClass", &["top", "organizationalUnit"]),
        );
        dir.insert(
            Entry::new(format!("CN=Alice,OU=Staff,{BASE}"))
                .with(
                    "objectClass",
                    &["top", "person", "organizationalPerson", "user"],
                )
                .with("sAMAccountName", &["alice"])
                .with("title", &["Engineer"])
                .with("userAccountControl", &["512"]),
        );
        dir
    }

    /// Returns the text values of the attribute of the entry for the tests.
    fn texts(entry: &Entry, attribute: &str) -> Vec<String> {
        entry.texts(attribute)
    }

    /// Covers the case: a user is created disabled and a password enables it.
    #[test]
    fn a_user_is_created_disabled_and_a_password_enables_it() {
        let mut dir = directory();
        let mut request = CreateRequest::new(Kind::User, "bob");
        request.password = Some("Correct-Horse-9".to_owned());
        let plan = plan_create(&mut dir, &request).unwrap();
        assert_eq!(plan.operations.len(), 2);
        crate::plan::apply(&mut dir, &plan).unwrap();
        let bob = dir.get(&format!("CN=bob,CN=Users,{BASE}")).unwrap();
        assert_eq!(texts(bob, "sAMAccountName"), ["bob"]);
        assert_eq!(texts(bob, "userPrincipalName"), ["bob@corp.example"]);
        assert_eq!(texts(bob, "userAccountControl"), ["512"]);
        assert!(bob.values("unicodePwd").is_some());
        assert_eq!(plan.states[0].before, None);
    }

    /// Covers the case: a user without a password stays disabled and says so.
    #[test]
    fn a_user_without_a_password_stays_disabled_and_says_so() {
        let mut dir = directory();
        let plan = plan_create(&mut dir, &CreateRequest::new(Kind::User, "carol")).unwrap();
        crate::plan::apply(&mut dir, &plan).unwrap();
        let carol = dir.get(&format!("CN=carol,CN=Users,{BASE}")).unwrap();
        assert_eq!(texts(carol, "userAccountControl"), ["514"]);
        assert_eq!(plan.notes.len(), 1);
        let mut enabled = CreateRequest::new(Kind::User, "dave");
        enabled.enabled = Some(true);
        assert_eq!(
            plan_create(&mut dir, &enabled).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: a password is refused on a plain connection.
    #[test]
    fn a_password_is_refused_on_a_plain_connection() {
        let mut dir = directory();
        let mut request = CreateRequest::new(Kind::User, "erin");
        request.password = Some("Correct-Horse-9".to_owned());
        request.secure = false;
        assert_eq!(
            plan_create(&mut dir, &request).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
        assert!(dir.log.is_empty());
    }

    /// Covers the case: groups computers and units get their defaults.
    #[test]
    fn groups_computers_and_units_get_their_defaults() {
        let mut dir = directory();
        let mut group = CreateRequest::new(Kind::Group, "ops");
        group.group_scope = GroupScope::DomainLocal;
        group.security = false;
        let plan = plan_create(&mut dir, &group).unwrap();
        crate::plan::apply(&mut dir, &plan).unwrap();
        let created = dir.get(&format!("CN=ops,CN=Users,{BASE}")).unwrap();
        assert_eq!(texts(created, "groupType"), ["4"]);
        let computer = plan_create(&mut dir, &CreateRequest::new(Kind::Computer, "SRV01")).unwrap();
        crate::plan::apply(&mut dir, &computer).unwrap();
        let machine = dir.get(&format!("CN=SRV01,CN=Computers,{BASE}")).unwrap();
        assert_eq!(texts(machine, "sAMAccountName"), ["SRV01$"]);
        assert_eq!(texts(machine, "userAccountControl"), ["4128"]);
        let mut unit = CreateRequest::new(Kind::Unit, "Sales");
        unit.container = Some(format!("OU=Staff,{BASE}"));
        let plan = plan_create(&mut dir, &unit).unwrap();
        crate::plan::apply(&mut dir, &plan).unwrap();
        assert!(dir.get(&format!("OU=Sales,OU=Staff,{BASE}")).is_some());
    }

    /// Covers the case: existing names and missing containers are refused.
    #[test]
    fn existing_names_and_missing_containers_are_refused() {
        let mut dir = directory();
        let mut taken = CreateRequest::new(Kind::User, "alice");
        taken.container = Some(format!("OU=Staff,{BASE}"));
        assert_eq!(
            plan_create(&mut dir, &taken).unwrap_err().code(),
            ErrorCode::Exists
        );
        let same_account = CreateRequest::new(Kind::User, "alice");
        assert_eq!(
            plan_create(&mut dir, &same_account).unwrap_err().code(),
            ErrorCode::Exists
        );
        let mut missing = CreateRequest::new(Kind::User, "zed");
        missing.container = Some(format!("OU=Nowhere,{BASE}"));
        assert_eq!(
            plan_create(&mut dir, &missing).unwrap_err().code(),
            ErrorCode::NotFound
        );
    }

    /// Covers the case: names with special characters are escaped in the distinguished name.
    #[test]
    fn names_with_special_characters_are_escaped_in_the_distinguished_name() {
        let mut dir = directory();
        let mut request = CreateRequest::new(Kind::Group, "R&D, East");
        request
            .attributes
            .push(("sAMAccountName".to_owned(), vec!["rnd-east".to_owned()]));
        let plan = plan_create(&mut dir, &request).unwrap();
        assert!(matches!(
            &plan.operations[0],
            Operation::Add { dn, .. } if dn == &format!("CN=R&D\\, East,CN=Users,{BASE}")
        ));
        let long = CreateRequest::new(Kind::Group, &"x".repeat(21));
        assert_eq!(
            plan_create(&mut dir, &long).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: modify records the values before and after.
    #[test]
    fn modify_records_the_values_before_and_after() {
        let mut dir = directory();
        let mut request = ModifyRequest::new(Kind::User, "alice");
        request
            .set
            .push(("title".to_owned(), vec!["Lead".to_owned()]));
        request
            .set
            .push(("mail".to_owned(), vec!["alice@corp.example".to_owned()]));
        let plan = plan_modify(&mut dir, &request).unwrap();
        let state = &plan.states[0];
        assert_eq!(
            state.before.as_deref(),
            Some(
                r#"{"dn":"CN=Alice,OU=Staff,DC=corp,DC=example","attributes":{"title":["Engineer"],"mail":null}}"#
            )
        );
        assert_eq!(
            state.after.as_deref(),
            Some(
                r#"{"dn":"CN=Alice,OU=Staff,DC=corp,DC=example","attributes":{"title":["Lead"],"mail":["alice@corp.example"]}}"#
            )
        );
        crate::plan::apply(&mut dir, &plan).unwrap();
        let alice = dir.get(&format!("CN=Alice,OU=Staff,{BASE}")).unwrap();
        assert_eq!(texts(alice, "title"), ["Lead"]);
    }

    /// Covers the case: modify that changes nothing is unchanged.
    #[test]
    fn modify_that_changes_nothing_is_unchanged() {
        let mut dir = directory();
        let mut request = ModifyRequest::new(Kind::User, "alice");
        request
            .set
            .push(("title".to_owned(), vec!["Engineer".to_owned()]));
        request
            .remove
            .push(("mail".to_owned(), vec!["x@y".to_owned()]));
        let plan = plan_modify(&mut dir, &request).unwrap();
        assert!(plan.unchanged.is_some());
        assert!(plan.operations.is_empty());
    }

    /// Covers the case: modify renames and moves.
    #[test]
    fn modify_renames_and_moves() {
        let mut dir = directory();
        let mut request = ModifyRequest::new(Kind::User, "alice");
        request.rename = Some("Alice Smith".to_owned());
        request.move_to = Some(format!("CN=Users,{BASE}"));
        let plan = plan_modify(&mut dir, &request).unwrap();
        crate::plan::apply(&mut dir, &plan).unwrap();
        assert!(
            dir.get(&format!("CN=Alice Smith,CN=Users,{BASE}"))
                .is_some()
        );
        assert!(
            plan.states[0]
                .after
                .as_deref()
                .unwrap()
                .contains("CN=Alice Smith,CN=Users")
        );
    }

    /// Covers the case: protected attributes are refused with a pointer to the command.
    #[test]
    fn protected_attributes_are_refused_with_a_pointer_to_the_command() {
        let mut dir = directory();
        for name in ["member", "unicodePwd", "objectClass", "bad name"] {
            let mut request = ModifyRequest::new(Kind::User, "alice");
            request.set.push((name.to_owned(), vec!["x".to_owned()]));
            assert_eq!(
                plan_modify(&mut dir, &request).unwrap_err().code(),
                ErrorCode::InvalidValue,
                "{name}"
            );
        }
    }

    /// Covers the case: remove needs recursion for a container and names the loss.
    #[test]
    fn remove_needs_recursion_for_a_container_and_names_the_loss() {
        let mut dir = directory();
        let mut request = RemoveRequest {
            kind: Kind::Unit,
            name: "Staff".to_owned(),
            recursive: false,
            base: None,
        };
        assert_eq!(
            plan_remove(&mut dir, &request).unwrap_err().code(),
            ErrorCode::InUse
        );
        request.recursive = true;
        let plan = plan_remove(&mut dir, &request).unwrap();
        assert!(plan.irreversible.is_some());
        assert_eq!(plan.notes, ["1 objects below it are deleted too"]);
        crate::plan::apply(&mut dir, &plan).unwrap();
        assert!(dir.get(&format!("OU=Staff,{BASE}")).is_none());
    }

    /// Covers the case: the root of the domain and critical objects are not removed.
    #[test]
    fn the_root_of_the_domain_and_critical_objects_are_not_removed() {
        let mut dir = directory();
        dir.insert(
            Entry::new(format!("CN=Administrator,CN=Users,{BASE}"))
                .with(
                    "objectClass",
                    &["top", "person", "organizationalPerson", "user"],
                )
                .with("sAMAccountName", &["Administrator"])
                .with("isCriticalSystemObject", &["TRUE"]),
        );
        let request = RemoveRequest {
            kind: Kind::User,
            name: "Administrator".to_owned(),
            recursive: false,
            base: None,
        };
        assert_eq!(
            plan_remove(&mut dir, &request).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: group types follow active directory.
    #[test]
    fn group_types_follow_active_directory() {
        assert_eq!(GroupScope::DomainLocal.group_type(true), -2_147_483_644);
        assert_eq!(GroupScope::Universal.group_type(true), -2_147_483_640);
        assert_eq!(GroupScope::Global.group_type(false), 2);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
