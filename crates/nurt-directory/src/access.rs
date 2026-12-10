// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::access
// Responsibility:   Planning of `directory.member`, `directory.password` and `directory.account`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Planning of `directory.member`, `directory.password` and
//! `directory.account`: who belongs to a group, how an account signs in and
//! whether it can.

use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::change::bytes_of;
use crate::convert::{is_enabled, with_disabled};
use crate::model::{Directory, Kind, Modification};
use crate::plan::{Operation, Plan, State, TARGET_PREFIX, object_target};
use crate::query::{base_of, read_members, resolve};
use crate::secret::{check_password, unicode_pwd};

/// Separator between the group and the member in the target of a change of
/// membership: `directory:<group>/member:<member>`.
pub const MEMBER_SEPARATOR: &str = "/member:";

/// Suffix of the target of a change of the state of an account.
pub const ACCOUNT_SUFFIX: &str = "/account";

/// Suffix of the target of the reset of a password.
pub const PASSWORD_SUFFIX: &str = "/password";

/// Classes of the objects that can be members of a group.
const MEMBER_CLASSES: [&str; 5] = [
    "user",
    "group",
    "computer",
    "contact",
    "foreignSecurityPrincipal",
];

/// The change of the membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberAction {
    /// Add the members to the group.
    Add,
    /// Remove the members from the group.
    Remove,
}

impl MemberAction {
    /// The action named by `text`.
    ///
    /// ```
    /// use nurt_directory::access::MemberAction;
    ///
    /// assert_eq!(MemberAction::parse("remove"), Some(MemberAction::Remove));
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "add" => Some(Self::Add),
            "remove" => Some(Self::Remove),
            _ => None,
        }
    }
}

/// The parameters of `directory.member`.
#[derive(Debug, Clone)]
pub struct MemberRequest {
    /// Name, identifier or distinguished name of the group.
    pub group: String,
    /// Names, identifiers or distinguished names of the members.
    pub members: Vec<String>,
    /// Add or remove.
    pub action: MemberAction,
    /// Base name of the domain; the default naming context when absent.
    pub base: Option<String>,
}

/// Creates the error of an invalid value with the message.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// Reports whether the two distinguished names denote the same object.
fn same(left: &str, right: &str) -> bool {
    crate::dn::is_within(left, right) && crate::dn::is_within(right, left)
}

/// The target of the change of the membership of one member.
///
/// ```
/// use nurt_directory::access::member_target;
///
/// assert_eq!(
///     member_target("CN=g,DC=x", "CN=u,DC=x"),
///     "directory:CN=g,DC=x/member:CN=u,DC=x"
/// );
/// ```
/// The example shows the use of `member_target`.
#[must_use]
pub fn member_target(group_dn: &str, member_dn: &str) -> String {
    format!("{TARGET_PREFIX}{group_dn}{MEMBER_SEPARATOR}{member_dn}")
}

/// Plans the addition or removal of members.
///
/// Members that already are (or already are not) in the group are left out,
/// so that the result is the same when the command runs twice.
///
/// # Errors
///
/// `E_NOT_FOUND` or `E_INVALID_VALUE` when the group or a member is not found
/// or not unique, `E_INVALID_VALUE` when a member is not a user, group,
/// computer or contact, and the error of the server.
pub fn plan_member(directory: &mut dyn Directory, request: &MemberRequest) -> Result<Plan> {
    if request.members.is_empty() {
        return Err(invalid("`members` names no member"));
    }
    let base = base_of(directory, request.base.as_deref())?;
    let group = resolve(directory, Kind::Group, &request.group, &base, &[])?;
    let current = read_members(directory, &group.dn)?;
    let mut selected: Vec<String> = Vec::new();
    for text in &request.members {
        let entry = resolve(directory, Kind::Any, text, &base, &[])?;
        let classes = entry.texts("objectClass");
        let eligible = classes.iter().any(|class| {
            MEMBER_CLASSES
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(class))
        });
        if !eligible {
            return Err(invalid(format!(
                "`{}` is not a user, group, computer or contact, so it cannot be a member",
                entry.dn
            ))
            .with_found(entry.dn));
        }
        if !selected.iter().any(|held| same(held, &entry.dn)) {
            selected.push(entry.dn);
        }
    }
    let present = |dn: &str| current.iter().any(|held| same(held, dn));
    let changing: Vec<String> = selected
        .iter()
        .filter(|dn| match request.action {
            MemberAction::Add => !present(dn),
            MemberAction::Remove => present(dn),
        })
        .cloned()
        .collect();
    if changing.is_empty() {
        let verb = match request.action {
            MemberAction::Add => "already members of",
            MemberAction::Remove => "not members of",
        };
        return Ok(Plan::unchanged(format!(
            "all {} are {verb} `{}`",
            selected.len(),
            group.dn
        )));
    }
    let values = bytes_of(&changing);
    let change = match request.action {
        MemberAction::Add => Modification::Add("member".to_owned(), values),
        MemberAction::Remove => Modification::Delete("member".to_owned(), values),
    };
    let (before, after) = match request.action {
        MemberAction::Add => ("absent", "present"),
        MemberAction::Remove => ("present", "absent"),
    };
    let states = changing
        .iter()
        .map(|member| {
            State::new(
                member_target(&group.dn, member),
                Some(before.to_owned()),
                Some(after.to_owned()),
            )
        })
        .collect();
    Ok(Plan {
        operations: vec![Operation::Modify {
            dn: group.dn,
            changes: vec![change],
        }],
        states,
        irreversible: None,
        unchanged: None,
        notes: Vec::new(),
    })
}

/// The parameters of `directory.password`.
#[derive(Clone)]
pub struct PasswordRequest {
    /// Kind of the account: user, computer or any.
    pub kind: Kind,
    /// Name, identifier or distinguished name of the account.
    pub name: String,
    /// The new password.
    pub password: String,
    /// The user must change the password at the next sign-in.
    pub must_change: bool,
    /// Lift a lockout of the account at the same time.
    pub unlock: bool,
    /// The connection is encrypted; a password is sent only then.
    pub secure: bool,
    /// Base name of the domain; the default naming context when absent.
    pub base: Option<String>,
}

impl std::fmt::Debug for PasswordRequest {
    /// Writes the debug form of the request without the secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordRequest")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("password", &"hidden")
            .field("must_change", &self.must_change)
            .field("unlock", &self.unlock)
            .finish_non_exhaustive()
    }
}

/// Why the reset of a password cannot be undone.
pub const PASSWORD_REASON: &str =
    "the previous password is not stored in the directory and cannot be restored";

/// Plans the reset of the password of an account.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a connection that is not encrypted, a password that
/// cannot be sent, or an object that is not an account, `E_NOT_FOUND` when
/// the account is not found, and the error of the server, which enforces the
/// password policy of the domain.
pub fn plan_password(directory: &mut dyn Directory, request: &PasswordRequest) -> Result<Plan> {
    if !request.secure {
        return Err(invalid(
            "a password is sent only over an encrypted connection; use `tls: ldaps` or `tls: starttls`",
        ));
    }
    check_password(&request.password)?;
    let base = base_of(directory, request.base.as_deref())?;
    let entry = resolve(directory, request.kind, &request.name, &base, &[])?;
    if !entry
        .texts("objectClass")
        .iter()
        .any(|class| class.eq_ignore_ascii_case("user"))
    {
        return Err(invalid(format!(
            "`{}` is not an account; a password belongs to a user or a computer",
            entry.dn
        ))
        .with_found(entry.dn));
    }
    let mut changes = vec![Modification::Replace(
        "unicodePwd".to_owned(),
        vec![unicode_pwd(&request.password)],
    )];
    if request.must_change {
        changes.push(Modification::Replace(
            "pwdLastSet".to_owned(),
            bytes_of(&["0".to_owned()]),
        ));
    }
    if request.unlock {
        changes.push(Modification::Replace(
            "lockoutTime".to_owned(),
            bytes_of(&["0".to_owned()]),
        ));
    }
    let target = format!("{}{PASSWORD_SUFFIX}", object_target(&entry.dn));
    Ok(Plan {
        operations: vec![Operation::Modify {
            dn: entry.dn,
            changes,
        }],
        states: vec![State::new(
            target,
            Some("unknown".to_owned()),
            Some("reset".to_owned()),
        )],
        irreversible: Some(PASSWORD_REASON.to_owned()),
        unchanged: None,
        notes: Vec::new(),
    })
}

/// The change of the state of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountAction {
    /// Allow the account to sign in.
    Enable,
    /// Forbid the account to sign in.
    Disable,
    /// Lift the lockout after failed sign-ins.
    Unlock,
}

impl AccountAction {
    /// The action named by `text`.
    ///
    /// ```
    /// use nurt_directory::access::AccountAction;
    ///
    /// assert_eq!(AccountAction::parse("unlock"), Some(AccountAction::Unlock));
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "enable" => Some(Self::Enable),
            "disable" => Some(Self::Disable),
            "unlock" => Some(Self::Unlock),
            _ => None,
        }
    }
}

/// The parameters of `directory.account`.
#[derive(Debug, Clone)]
pub struct AccountRequest {
    /// Kind of the account: user, computer or any.
    pub kind: Kind,
    /// Name, identifier or distinguished name of the account.
    pub name: String,
    /// What to do.
    pub action: AccountAction,
    /// Base name of the domain; the default naming context when absent.
    pub base: Option<String>,
}

/// Why the lifting of a lockout cannot be undone.
pub const UNLOCK_REASON: &str =
    "a lockout is set by the directory after failed sign-ins and cannot be restored";

/// Plans the enabling, disabling or unlocking of an account.
///
/// # Errors
///
/// `E_NOT_FOUND` or `E_INVALID_VALUE` when the account is not found or not
/// unique, `E_INVALID_VALUE` for an object without `userAccountControl`, and
/// the error of the server.
pub fn plan_account(directory: &mut dyn Directory, request: &AccountRequest) -> Result<Plan> {
    let base = base_of(directory, request.base.as_deref())?;
    let entry = resolve(
        directory,
        request.kind,
        &request.name,
        &base,
        &["userAccountControl", "lockoutTime"],
    )?;
    let Some(flags) = entry.integer("userAccountControl") else {
        return Err(invalid(format!(
            "`{}` has no `userAccountControl`; it is not an account",
            entry.dn
        ))
        .with_found(entry.dn));
    };
    let target = format!("{}{ACCOUNT_SUFFIX}", object_target(&entry.dn));
    match request.action {
        AccountAction::Enable | AccountAction::Disable => {
            let disable = request.action == AccountAction::Disable;
            if is_enabled(flags) != disable {
                let word = if disable { "disabled" } else { "enabled" };
                return Ok(Plan::unchanged(format!("`{}` is already {word}", entry.dn)));
            }
            let changed = with_disabled(flags, disable);
            let (before, after) = if disable {
                ("enabled", "disabled")
            } else {
                ("disabled", "enabled")
            };
            Ok(Plan {
                operations: vec![Operation::Modify {
                    dn: entry.dn,
                    changes: vec![Modification::Replace(
                        "userAccountControl".to_owned(),
                        bytes_of(&[changed.to_string()]),
                    )],
                }],
                states: vec![State::new(
                    target,
                    Some(before.to_owned()),
                    Some(after.to_owned()),
                )],
                irreversible: None,
                unchanged: None,
                notes: Vec::new(),
            })
        }
        AccountAction::Unlock => {
            if entry.integer("lockoutTime").unwrap_or(0) <= 0 {
                return Ok(Plan::unchanged(format!("`{}` is not locked", entry.dn)));
            }
            Ok(Plan {
                operations: vec![Operation::Modify {
                    dn: entry.dn,
                    changes: vec![Modification::Replace(
                        "lockoutTime".to_owned(),
                        bytes_of(&["0".to_owned()]),
                    )],
                }],
                states: vec![State::new(
                    target,
                    Some("locked".to_owned()),
                    Some("unlocked".to_owned()),
                )],
                irreversible: Some(UNLOCK_REASON.to_owned()),
                unchanged: None,
                notes: Vec::new(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryDirectory;
    use crate::model::Entry;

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
        dir.insert(user("bob", "514"));
        dir.insert(user("carl", "512").with("lockoutTime", &["132000000000000000"]));
        dir.insert(
            Entry::new(format!("CN=Ops,OU=Staff,{BASE}"))
                .with("objectClass", &["top", "group"])
                .with("sAMAccountName", &["ops"])
                .with("member", &[format!("CN=alice,OU=Staff,{BASE}").as_str()]),
        );
        dir
    }

    /// Creates a member request for the tests.
    fn request(action: MemberAction, members: &[&str]) -> MemberRequest {
        MemberRequest {
            group: "ops".to_owned(),
            members: members.iter().map(|name| (*name).to_owned()).collect(),
            action,
            base: None,
        }
    }

    /// Covers the case: members are added once and the plan names each change.
    #[test]
    fn members_are_added_once_and_the_plan_names_each_change() {
        let mut dir = directory();
        let plan = plan_member(
            &mut dir,
            &request(MemberAction::Add, &["alice", "bob", "bob"]),
        )
        .unwrap();
        assert_eq!(plan.states.len(), 1);
        assert_eq!(
            plan.states[0].target,
            format!("directory:CN=Ops,OU=Staff,{BASE}/member:CN=bob,OU=Staff,{BASE}")
        );
        assert_eq!(plan.states[0].before.as_deref(), Some("absent"));
        crate::plan::apply(&mut dir, &plan).unwrap();
        let again = plan_member(&mut dir, &request(MemberAction::Add, &["bob"])).unwrap();
        assert!(again.unchanged.is_some());
    }

    /// Covers the case: members are removed when present only.
    #[test]
    fn members_are_removed_when_present_only() {
        let mut dir = directory();
        let plan =
            plan_member(&mut dir, &request(MemberAction::Remove, &["alice", "bob"])).unwrap();
        assert_eq!(plan.states.len(), 1);
        crate::plan::apply(&mut dir, &plan).unwrap();
        let ops = dir.get(&format!("CN=Ops,OU=Staff,{BASE}")).unwrap();
        assert!(ops.texts("member").is_empty());
    }

    /// Covers the case: only principals can be members.
    #[test]
    fn only_principals_can_be_members() {
        let mut dir = directory();
        let unit = format!("OU=Staff,{BASE}");
        let error =
            plan_member(&mut dir, &request(MemberAction::Add, &[unit.as_str()])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        let missing = plan_member(&mut dir, &request(MemberAction::Add, &["nobody"])).unwrap_err();
        assert_eq!(missing.code(), ErrorCode::NotFound);
        let no_one = plan_member(&mut dir, &request(MemberAction::Add, &[])).unwrap_err();
        assert_eq!(no_one.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: a password is reset only over an encrypted connection.
    #[test]
    fn a_password_is_reset_only_over_an_encrypted_connection() {
        let mut dir = directory();
        let mut request = PasswordRequest {
            kind: Kind::User,
            name: "bob".to_owned(),
            password: "Correct-Horse-9".to_owned(),
            must_change: true,
            unlock: true,
            secure: false,
            base: None,
        };
        assert_eq!(
            plan_password(&mut dir, &request).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
        request.secure = true;
        let plan = plan_password(&mut dir, &request).unwrap();
        assert!(plan.irreversible.is_some());
        assert!(!format!("{plan:?}").contains("Correct-Horse-9"));
        assert!(!format!("{request:?}").contains("Correct-Horse-9"));
        crate::plan::apply(&mut dir, &plan).unwrap();
        let bob = dir.get(&format!("CN=bob,OU=Staff,{BASE}")).unwrap();
        assert_eq!(bob.texts("pwdLastSet"), ["0"]);
        assert_eq!(bob.values("unicodePwd").unwrap()[0][0], 0x22);
    }

    /// Covers the case: accounts are enabled disabled and unlocked idempotently.
    #[test]
    fn accounts_are_enabled_disabled_and_unlocked_idempotently() {
        let mut dir = directory();
        let mut request = AccountRequest {
            kind: Kind::User,
            name: "bob".to_owned(),
            action: AccountAction::Enable,
            base: None,
        };
        let plan = plan_account(&mut dir, &request).unwrap();
        assert_eq!(plan.states[0].before.as_deref(), Some("disabled"));
        crate::plan::apply(&mut dir, &plan).unwrap();
        let bob = dir.get(&format!("CN=bob,OU=Staff,{BASE}")).unwrap();
        assert_eq!(bob.texts("userAccountControl"), ["512"]);
        assert!(
            plan_account(&mut dir, &request)
                .unwrap()
                .unchanged
                .is_some()
        );
        request.action = AccountAction::Disable;
        let off = plan_account(&mut dir, &request).unwrap();
        assert_eq!(off.states[0].after.as_deref(), Some("disabled"));

        request.name = "carl".to_owned();
        request.action = AccountAction::Unlock;
        let unlock = plan_account(&mut dir, &request).unwrap();
        assert!(unlock.irreversible.is_some());
        crate::plan::apply(&mut dir, &unlock).unwrap();
        assert!(
            plan_account(&mut dir, &request)
                .unwrap()
                .unchanged
                .is_some()
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
