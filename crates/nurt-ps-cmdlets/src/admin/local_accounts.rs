// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::local_accounts
// Responsibility:   The cmdlets of Microsoft.PowerShell.LocalAccounts on the accounts.* and groups.* commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of `Microsoft.PowerShell.LocalAccounts` on `accounts`,
//! `accounts.create`, `accounts.modify`, `accounts.remove`,
//! `accounts.password`, `groups.create`, `groups.remove`,
//! `groups.add_member` and `groups.remove_member`.
//!
//! A password given as `SecureString` is read through its text; a value that
//! cannot be read as text is refused. `Rename-LocalUser` and
//! `Rename-LocalGroup` have no command yet.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Field, Kind, Prog, add_all, change, elements, emit, emit_matching, execute, f, flag,
    invalid_parameters, list, object, p, raw, record_text, records, shape, sw, text, value_text,
};

const USER_TYPES: &[&str] = &["Microsoft.PowerShell.Commands.LocalUser"];
const GROUP_TYPES: &[&str] = &["Microsoft.PowerShell.Commands.LocalGroup"];

const USER_FIELDS: &[Field] = &[
    f("Name", &["name"], Kind::Text),
    f("Enabled", &["enabled"], Kind::Bool),
    f("FullName", &["full_name"], Kind::Text),
    f("Description", &["comment", "description"], Kind::Text),
    f("SID", &["id"], Kind::Text),
    f("LastLogon", &["last_login"], Kind::Text),
    f("PrincipalSource", &[], Kind::Const("Local")),
    f("ObjectClass", &[], Kind::Const("User")),
];

const GROUP_FIELDS: &[Field] = &[
    f("Name", &["name"], Kind::Text),
    f("Description", &["comment", "description"], Kind::Text),
    f("SID", &["id"], Kind::Text),
    f("PrincipalSource", &[], Kind::Const("Local")),
    f("ObjectClass", &[], Kind::Const("Group")),
];

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "Microsoft.PowerShell.LocalAccounts";
    let user_selector = || {
        vec![
            p("Name", "string[]").position(0).from_property(),
            p("InputObject", "object[]").from_pipeline(),
        ]
    };
    let mut new_user = vec![
        p("Name", "string").position(0).mandatory(),
        p("Password", "object"),
        p("FullName", "string"),
        p("Description", "string"),
        sw("NoPassword"),
        sw("AccountNeverExpires"),
        sw("PasswordNeverExpires"),
    ];
    new_user.push(sw("Disabled"));
    let defs = vec![
        Def::new(
            "Get-LocalUser",
            MODULE,
            "Gets local user accounts.",
            get_local_user,
        )
        .params(vec![
            p("Name", "string[]").position(0),
            p("SID", "string[]"),
        ]),
        Def::new(
            "New-LocalUser",
            MODULE,
            "Creates a local user account.",
            new_local_user,
        )
        .params(new_user)
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Set-LocalUser",
            MODULE,
            "Modifies a local user account.",
            set_local_user,
        )
        .params(vec![
            p("Name", "string").position(0).mandatory().from_property(),
            p("Password", "object"),
            p("FullName", "string"),
            p("Description", "string"),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Remove-LocalUser",
            MODULE,
            "Deletes a local user account.",
            remove_local_user,
        )
        .params(user_selector())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Enable-LocalUser",
            MODULE,
            "Enables a local user account.",
            enable_local_user,
        )
        .params(user_selector())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Disable-LocalUser",
            MODULE,
            "Disables a local user account.",
            disable_local_user,
        )
        .params(user_selector())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Get-LocalGroup",
            MODULE,
            "Gets local security groups.",
            get_local_group,
        )
        .params(vec![
            p("Name", "string[]").position(0),
            p("SID", "string[]"),
        ]),
        Def::new(
            "New-LocalGroup",
            MODULE,
            "Creates a local group.",
            new_local_group,
        )
        .params(vec![
            p("Name", "string").position(0).mandatory(),
            p("Description", "string"),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Remove-LocalGroup",
            MODULE,
            "Deletes a security group from the local computer.",
            remove_local_group,
        )
        .params(user_selector())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Get-LocalGroupMember",
            MODULE,
            "Gets members from a local group.",
            get_local_group_member,
        )
        .params(vec![
            p("Group", "object").position(0).mandatory(),
            p("Member", "string"),
        ]),
        Def::new(
            "Add-LocalGroupMember",
            MODULE,
            "Adds members to a local group.",
            add_local_group_member,
        )
        .params(vec![
            p("Group", "object").position(0).mandatory(),
            p("Member", "object[]").position(1).mandatory(),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Remove-LocalGroupMember",
            MODULE,
            "Removes members from a local group.",
            remove_local_group_member,
        )
        .params(vec![
            p("Group", "object").position(0).mandatory(),
            p("Member", "object[]").position(1).mandatory(),
        ])
        .changes(ConfirmImpact::Medium),
    ];
    add_all(registry, platform, defs);
}

/// Returns the account records of the kind.
fn account_records(
    cx: &mut dyn CmdletContext,
    kind: &str,
) -> Result<Vec<serde_json::Value>, RuntimeError> {
    let program = Prog::new("accounts").word("kind", kind).build();
    let result = execute(cx, "accounts", &program, false)?;
    Ok(records(&result).to_vec())
}

/// Builds the object of the user from the record.
fn user_object(record: &serde_json::Value) -> Value {
    let mut shaped = record.clone();
    if let Some(map) = shaped.as_object_mut() {
        let disabled = map
            .get("disabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        map.insert("enabled".to_owned(), serde_json::Value::Bool(!disabled));
    }
    shape(&shaped, USER_FIELDS, USER_TYPES)
}

/// Implements the Get-LocalUser cmdlet.
fn get_local_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    let sids = list(cx, "SID");
    let all = account_records(cx, "user")?;
    let items: Vec<(String, Value)> = all
        .iter()
        .filter(|record| sids.is_empty() || sids.contains(&record_text(record, &["id"])))
        .map(|record| (record_text(record, &["name"]), user_object(record)))
        .collect();
    emit_matching(cx, &names, "Name", "LocalUser", items)
}

/// Implements the Get-LocalGroup cmdlet.
fn get_local_group(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    let sids = list(cx, "SID");
    let all = account_records(cx, "group")?;
    let items: Vec<(String, Value)> = all
        .iter()
        .filter(|record| sids.is_empty() || sids.contains(&record_text(record, &["id"])))
        .map(|record| {
            (
                record_text(record, &["name"]),
                shape(record, GROUP_FIELDS, GROUP_TYPES),
            )
        })
        .collect();
    emit_matching(cx, &names, "Name", "LocalGroup", items)
}

/// The text of a password value; a `SecureString` is read through its text.
fn password_text(cx: &mut dyn CmdletContext) -> Result<Option<String>, RuntimeError> {
    let Some(value) = raw(cx, "Password") else {
        return Ok(None);
    };
    let text = value_text(cx, &value);
    if text.starts_with("System.Security.SecureString") {
        return Err(invalid_parameters(
            "The password is a SecureString whose text cannot be read; pass the password as a string.",
        ));
    }
    Ok(Some(text))
}

/// Implements the New-LocalUser cmdlet.
fn new_local_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "Name").unwrap_or_default();
    let full_name = text(cx, "FullName");
    let description = text(cx, "Description");
    let password = password_text(cx)?;
    let comment = full_name.clone().or(description.clone());
    let mut program = Prog::new("accounts.create")
        .pos(&name)
        .opt("comment", comment.as_deref());
    if let Some(password) = &password {
        program = program.then(&Prog::new("accounts.password").pos(&name).pos(password));
    }
    if flag(cx, "Disabled") {
        program = program.then(&Prog::new("accounts.modify").pos(&name).bool("lock", true));
    }
    let built = program.build();
    if change(cx, &name, "New-LocalUser", "accounts.create", &built)?.is_some() {
        let record = serde_json::json!({
            "name": name,
            "enabled": !flag(cx, "Disabled"),
            "full_name": full_name,
            "comment": description,
        });
        emit(cx, vec![shape(&record, USER_FIELDS, USER_TYPES)])?;
    }
    Ok(())
}

/// Implements the Set-LocalUser cmdlet.
fn set_local_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "Name").unwrap_or_default();
    let comment = text(cx, "FullName").or_else(|| text(cx, "Description"));
    let password = password_text(cx)?;
    if comment.is_none() && password.is_none() {
        return Ok(());
    }
    let mut statements: Vec<Prog> = Vec::new();
    if comment.is_some() {
        statements.push(
            Prog::new("accounts.modify")
                .pos(&name)
                .opt("comment", comment.as_deref()),
        );
    }
    if let Some(password) = &password {
        statements.push(Prog::new("accounts.password").pos(&name).pos(password));
    }
    let mut iterator = statements.into_iter();
    let Some(mut program) = iterator.next() else {
        return Ok(());
    };
    for next in iterator {
        program = program.then(&next);
    }
    let built = program.build();
    change(cx, &name, "Set-LocalUser", "accounts.modify", &built)?;
    Ok(())
}

/// Names of the accounts or groups that the selector parameters name.
fn selected_names(cx: &mut dyn CmdletContext) -> Result<Vec<String>, RuntimeError> {
    let mut names = list(cx, "Name");
    if let Some(input) = raw(cx, "InputObject") {
        for item in elements(&input) {
            match super::support::property(&item, "Name") {
                Some(name) => names.push(value_text(cx, &name)),
                None => names.push(value_text(cx, &item)),
            }
        }
    }
    if names.is_empty() {
        return Err(invalid_parameters("-Name or -InputObject is required."));
    }
    Ok(names)
}

/// Runs the action for each name of the parameter.
fn each_name(
    cx: &mut dyn CmdletContext,
    command: &str,
    action: &str,
    lock: Option<bool>,
) -> Result<(), RuntimeError> {
    for name in selected_names(cx)? {
        let mut program = Prog::new(command).pos(&name);
        if let Some(lock) = lock {
            program = program.bool("lock", lock);
        }
        let built = program.build();
        change(cx, &name, action, command, &built)?;
    }
    Ok(())
}

/// Implements the Remove-LocalUser cmdlet.
fn remove_local_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    each_name(cx, "accounts.remove", "Remove-LocalUser", None)
}

/// Implements the Enable-LocalUser cmdlet.
fn enable_local_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    each_name(cx, "accounts.modify", "Enable-LocalUser", Some(false))
}

/// Implements the Disable-LocalUser cmdlet.
fn disable_local_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    each_name(cx, "accounts.modify", "Disable-LocalUser", Some(true))
}

/// Implements the Remove-LocalGroup cmdlet.
fn remove_local_group(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    each_name(cx, "groups.remove", "Remove-LocalGroup", None)
}

/// Implements the New-LocalGroup cmdlet.
fn new_local_group(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "Name").unwrap_or_default();
    let program = Prog::new("groups.create").pos(&name).build();
    if change(cx, &name, "New-LocalGroup", "groups.create", &program)?.is_some() {
        let record = serde_json::json!({ "name": name, "description": text(cx, "Description") });
        emit(cx, vec![shape(&record, GROUP_FIELDS, GROUP_TYPES)])?;
    }
    Ok(())
}

/// The name of a group or member given as text or as an object.
fn principal_name(cx: &mut dyn CmdletContext, value: &Value) -> String {
    match super::support::property(value, "Name") {
        Some(name) => {
            let full = value_text(cx, &name);
            full.rsplit('\\').next().unwrap_or(&full).to_owned()
        }
        None => {
            let full = value_text(cx, value);
            full.rsplit('\\').next().unwrap_or(&full).to_owned()
        }
    }
}

/// Implements the Get-LocalGroupMember cmdlet.
fn get_local_group_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let group_value = raw(cx, "Group").unwrap_or(Value::Null);
    let group = principal_name(cx, &group_value);
    let member_filter = text(cx, "Member");
    let program = Prog::new("accounts")
        .word("kind", "group")
        .str("name", &group)
        .build();
    let result = execute(cx, "accounts", &program, false)?;
    let mut out = Vec::new();
    for record in records(&result) {
        let Some(serde_json::Value::Array(members)) = record.get("groups") else {
            continue;
        };
        for member in members {
            let name = super::support::json_text(member);
            if let Some(filter) = &member_filter
                && !super::support::wildcard(filter, &name)
            {
                continue;
            }
            out.push(object(
                vec![
                    ("Name", Value::from(name.as_str())),
                    ("SID", Value::Null),
                    ("PrincipalSource", Value::from("Local")),
                    ("ObjectClass", Value::from("User")),
                ],
                &["Microsoft.PowerShell.Commands.LocalPrincipal"],
            ));
        }
    }
    emit(cx, out)
}

/// Builds the statements that change the members of the group.
fn member_statements(
    cx: &mut dyn CmdletContext,
    command: &str,
) -> Result<(String, String), RuntimeError> {
    let group_value = raw(cx, "Group").unwrap_or(Value::Null);
    let group = principal_name(cx, &group_value);
    let members = raw(cx, "Member")
        .map(|value| elements(&value))
        .unwrap_or_default();
    if members.is_empty() {
        return Err(invalid_parameters("-Member is required."));
    }
    let mut program: Option<Prog> = None;
    for member in &members {
        let name = principal_name(cx, member);
        let statement = Prog::new(command).pos(&group).pos(&name);
        program = Some(match program {
            Some(existing) => existing.then(&statement),
            None => statement,
        });
    }
    let built = program.map(Prog::build).unwrap_or_default();
    Ok((group, built))
}

/// Implements the Add-LocalGroupMember cmdlet.
fn add_local_group_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let (group, program) = member_statements(cx, "groups.add_member")?;
    change(
        cx,
        &group,
        "Add-LocalGroupMember",
        "groups.add_member",
        &program,
    )?;
    Ok(())
}

/// Implements the Remove-LocalGroupMember cmdlet.
fn remove_local_group_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let (group, program) = member_statements(cx, "groups.remove_member")?;
    change(
        cx,
        &group,
        "Remove-LocalGroupMember",
        "groups.remove_member",
        &program,
    )?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
