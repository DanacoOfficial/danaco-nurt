// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::packages
// Responsibility:   The cmdlets of PackageManagement and Get-HotFix on the package.* and windows.cim commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Get-Package`, `Find-Package`, `Install-Package` and `Uninstall-Package`
//! on `package.list`, `package.search`, `package.install` and
//! `package.remove`, and `Get-HotFix` on `windows.cim`
//! (`Win32_QuickFixEngineering`).
//!
//! `-ProviderName` selects the `manager` of the commands when it names one
//! of them (`apt`, `dnf`, `pacman`, `zypper`, `brew`, `winget`, `choco`,
//! `scoop`); the providers of PowerShell (`NuGet`, `PowerShellGet`,
//! `msi`, `Programs`) leave the choice to the command (`auto`).

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Field, Kind, Prog, add_all, change, emit, emit_matching, execute, f, invalid_parameters,
    list, p, record_text, records, shape, sw, text,
};

const MANAGERS: &[&str] = &[
    "apt", "dnf", "pacman", "zypper", "brew", "winget", "choco", "scoop",
];

const PACKAGE_TYPES: &[&str] = &["Microsoft.PackageManagement.Packaging.SoftwareIdentity"];

const PACKAGE_FIELDS: &[Field] = &[
    f("Name", &["name"], Kind::Text),
    f("Version", &["version", "installed"], Kind::Text),
    f("Source", &["source", "repository", "manager"], Kind::Text),
    f("ProviderName", &["manager", "provider"], Kind::Text),
    f("Status", &["status"], Kind::Text),
    f("Summary", &["description", "summary"], Kind::Text),
];

const HOTFIX_FIELDS: &[Field] = &[
    f("Source", &["CSName", "Source"], Kind::Text),
    f("Description", &["Description"], Kind::Text),
    f("HotFixID", &["HotFixID"], Kind::Text),
    f("InstalledBy", &["InstalledBy"], Kind::Text),
    f("InstalledOn", &["InstalledOn"], Kind::Date),
];

/// A package object whose `Status` is `status`.
fn package_object(record: &serde_json::Value, status: &str) -> Value {
    let mut with_status = record.clone();
    if let Some(map) = with_status.as_object_mut() {
        map.insert("status".to_owned(), serde_json::Value::from(status));
    }
    shape(&with_status, PACKAGE_FIELDS, PACKAGE_TYPES)
}

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "PackageManagement";
    let defs = vec![
        Def::new(
            "Get-Package",
            MODULE,
            "Gets a list of the software packages that were installed by using PackageManagement.",
            get_package,
        )
        .params(vec![
            p("Name", "string[]").position(0),
            p("ProviderName", "string[]"),
            p("RequiredVersion", "string"),
        ]),
        Def::new(
            "Find-Package",
            MODULE,
            "Finds software packages in available package sources.",
            find_package,
        )
        .params(vec![
            p("Name", "string[]").position(0),
            p("ProviderName", "string[]"),
            p("RequiredVersion", "string"),
        ]),
        Def::new(
            "Install-Package",
            MODULE,
            "Installs one or more software packages.",
            install_package,
        )
        .params(vec![
            p("Name", "string[]").position(0).mandatory(),
            p("ProviderName", "string[]"),
            p("RequiredVersion", "string"),
            sw("Force"),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Uninstall-Package",
            MODULE,
            "Uninstalls one or more software packages.",
            uninstall_package,
        )
        .params(vec![
            p("Name", "string[]")
                .position(0)
                .mandatory()
                .from_property(),
            p("ProviderName", "string[]"),
            sw("Force"),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Get-HotFix",
            "Microsoft.PowerShell.Management",
            "Gets the hotfixes that have been applied to the local and remote computers.",
            get_hot_fix,
        )
        .params(vec![
            p("Id", "string[]").position(0),
            p("Description", "string[]"),
        ])
        .windows(),
    ];
    add_all(registry, platform, defs);
}

/// Returns the package manager named by the provider parameter.
fn manager_of(cx: &mut dyn CmdletContext) -> Option<String> {
    list(cx, "ProviderName")
        .into_iter()
        .map(|name| name.to_ascii_lowercase())
        .find(|name| MANAGERS.contains(&name.as_str()))
}

/// Implements the Get-Package cmdlet.
fn get_package(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    let version = text(cx, "RequiredVersion");
    let mut program = Prog::new("package.list");
    if let Some(manager) = manager_of(cx) {
        program = program.word("manager", &manager);
    }
    let result = execute(cx, "package.list", &program.build(), false)?;
    let mut items = Vec::new();
    for record in records(&result) {
        let installed = record_text(record, &["version", "installed"]);
        if version.as_ref().is_some_and(|wanted| *wanted != installed) {
            continue;
        }
        items.push((
            record_text(record, &["name"]),
            package_object(record, "Installed"),
        ));
    }
    emit_matching(cx, &names, "Name", "SoftwareIdentity", items)
}

/// Implements the Find-Package cmdlet.
fn find_package(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    let version = text(cx, "RequiredVersion");
    let manager = manager_of(cx);
    if names.is_empty() {
        return Err(invalid_parameters(
            "-Name is required: package.search needs search terms.",
        ));
    }
    let mut out = Vec::new();
    for query in names {
        let mut program = Prog::new("package.search").pos(&query.replace('*', ""));
        if let Some(manager) = &manager {
            program = program.word("manager", manager);
        }
        let result = execute(cx, "package.search", &program.build(), false)?;
        for record in records(&result) {
            let found = record_text(record, &["version", "available"]);
            if version.as_ref().is_some_and(|wanted| *wanted != found) {
                continue;
            }
            out.push(package_object(record, "Available"));
        }
    }
    emit(cx, out)
}

/// Returns the literal list of the package names.
fn names_literal(names: &[String]) -> String {
    let parts: Vec<String> = names.iter().map(|name| nurt_string(name)).collect();
    format!("[{}]", parts.join(", "))
}

/// Implements the Install-Package cmdlet.
fn install_package(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    if names.is_empty() {
        return Err(invalid_parameters("-Name is required."));
    }
    let mut program = Prog::new("package.install").arg(&names_literal(&names));
    if let Some(version) = text(cx, "RequiredVersion") {
        program = program.str("version", &version);
    }
    if let Some(manager) = manager_of(cx) {
        program = program.word("manager", &manager);
    }
    let built = program.build();
    if change(
        cx,
        &names.join(", "),
        "Install-Package",
        "package.install",
        &built,
    )?
    .is_some()
    {
        let version = text(cx, "RequiredVersion");
        let objects: Vec<Value> = names
            .iter()
            .map(|name| {
                let record = serde_json::json!({
                    "name": name,
                    "version": version,
                    "manager": manager_name(&built),
                });
                package_object(&record, "Installed")
            })
            .collect();
        emit(cx, objects)?;
    }
    Ok(())
}

/// The manager named in a program of `package.install`.
fn manager_name(program: &str) -> Option<String> {
    program.split_once("manager: ").map(|(_, rest)| {
        rest.split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned()
    })
}

/// Implements the Uninstall-Package cmdlet.
fn uninstall_package(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    if names.is_empty() {
        return Err(invalid_parameters("-Name is required."));
    }
    let mut program = Prog::new("package.remove").arg(&names_literal(&names));
    if let Some(manager) = manager_of(cx) {
        program = program.word("manager", &manager);
    }
    let built = program.build();
    if change(
        cx,
        &names.join(", "),
        "Uninstall-Package",
        "package.remove",
        &built,
    )?
    .is_some()
    {
        let objects: Vec<Value> = names
            .iter()
            .map(|name| {
                let record = serde_json::json!({ "name": name });
                package_object(&record, "NotInstalled")
            })
            .collect();
        emit(cx, objects)?;
    }
    Ok(())
}

/// Implements the Get-HotFix cmdlet.
fn get_hot_fix(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let ids = list(cx, "Id");
    let descriptions = list(cx, "Description");
    let program = Prog::new("windows.cim")
        .pos("Win32_QuickFixEngineering")
        .build();
    let result = execute(cx, "windows.cim", &program, false)?;
    let mut out = Vec::new();
    for record in records(&result) {
        let source = record.get("properties").unwrap_or(record);
        if !super::support::matches_any(&ids, &record_text(source, &["HotFixID"]))
            || !super::support::matches_any(&descriptions, &record_text(source, &["Description"]))
        {
            continue;
        }
        out.push(shape(
            source,
            HOTFIX_FIELDS,
            &[
                "System.Management.ManagementObject#root\\cimv2\\Win32_QuickFixEngineering",
                "System.Management.ManagementObject",
            ],
        ));
    }
    emit(cx, out)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
