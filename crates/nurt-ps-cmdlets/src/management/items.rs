// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::management::items
// Responsibility:   Get-ChildItem, Get-Item, Test-Path, Copy-Item, Move-Item, Remove-Item, Rename-Item, New-Item, Clear-Item and Invoke-Item.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The item cmdlets of the providers. File system items go through the
//! commands `list`, `find`, `info`, `copy`, `move`, `remove`, `rename`,
//! `create` and `write` of the engine; the items of the environment, the
//! variables, the functions and the aliases are kept by the session; the
//! registry goes through `registry:/` paths of the same commands.

use std::sync::Arc;

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, PsMember, PsObject, RuntimeError,
    Value,
};

use crate::clock::{parse_iso, to_utc};
use crate::management::common::{Target, iis_paths, passes, provider_available, resolve_targets};
use crate::objects::{entry_object, leaf_of, native_path, parent_of};
use crate::paths::{entry_info, list_dir};
use crate::program::Prog;
use crate::providers::{ProviderKind, flat_items, flat_matching, flat_remove, flat_set};
use crate::support::{
    Args, Flow, Run, Spec, jbool, jstr, literal_path_param, not_found, nothing, p, path_param,
    run_change, run_nurt, sw, unsupported,
};
use crate::values::{custom_typed, wildcard_match};

const MODULE: &str = "Microsoft.PowerShell.Management";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_get_childitem(registry, platform);
    register_get_item(registry, platform);
    register_copy_item(registry, platform);
    register_move_item(registry, platform);
    register_rename_item(registry, platform);
    register_new_item(registry, platform);
    register_invoke_item(registry, platform);
}

/// Performs the step of `register` that covers `Get-ChildItem`.
fn register_get_childitem(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-ChildItem",
        MODULE,
        "Gets the items and child items in one or more specified locations.",
    )
    .aliases(&["gci", "ls", "dir"])
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Filter", "string").position(1),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        sw("Recurse").aliases(&["s"]),
        p("Depth", "uint"),
        sw("Force"),
        sw("Name"),
        p("Attributes", "string"),
        sw("FollowSymlink"),
        sw("Directory").aliases(&["ad", "d"]),
        sw("File").aliases(&["af"]),
        sw("Hidden").aliases(&["ah", "h"]),
        sw("ReadOnly").aliases(&["ar"]),
        sw("System").aliases(&["as"]),
    ])
    .add(registry, platform, || {
        Flow::boxed((), get_child_item_step, nothing)
    });
}

/// Performs the step of `register` that covers `Get-Item`.
fn register_get_item(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-Item",
        MODULE,
        "Gets the item at the specified location.",
    )
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        sw("Force"),
        p("Stream", "string[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), get_item_step, nothing)
    });

    Spec::new(
        "Test-Path",
        MODULE,
        "Determines whether all elements of a path exist.",
    )
    .params(vec![
        p("Path", "string[]")
            .position(0)
            .from_pipeline()
            .from_property(),
        literal_path_param(),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        p("PathType", "string").one_of(&["Any", "Container", "Leaf"]),
        sw("IsValid"),
        p("NewerThan", "datetime"),
        p("OlderThan", "datetime"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), test_path_step, nothing)
    });
}

/// Performs the step of `register` that covers `Copy-Item`.
fn register_copy_item(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Copy-Item",
        MODULE,
        "Copies an item from one location to another.",
    )
    .aliases(&["copy", "cp", "cpi"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        path_param(),
        p("Destination", "string").position(1).from_property(),
        sw("Container"),
        sw("Force"),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        sw("Recurse"),
        sw("PassThru"),
        p("ToSession", "object"),
        p("FromSession", "object"),
        literal_path_param(),
    ])
    .add(registry, platform, || {
        Flow::boxed((), copy_item_step, nothing)
    });
}

/// Performs the step of `register` that covers `Move-Item`.
fn register_move_item(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Move-Item",
        MODULE,
        "Moves an item from one location to another.",
    )
    .aliases(&["move", "mv", "mi"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        path_param(),
        p("Destination", "string").position(1).from_property(),
        sw("Force"),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        sw("PassThru"),
        literal_path_param(),
    ])
    .add(registry, platform, || {
        Flow::boxed((), move_item_step, nothing)
    });

    Spec::new("Remove-Item", MODULE, "Deletes the specified items.")
        .aliases(&["del", "erase", "rd", "ri", "rm", "rmdir"])
        .should_process(ConfirmImpact::Medium)
        .params(vec![
            path_param(),
            literal_path_param(),
            p("Filter", "string"),
            p("Include", "string[]"),
            p("Exclude", "string[]"),
            sw("Recurse"),
            sw("Force"),
            p("Stream", "string[]"),
        ])
        .add(registry, platform, || {
            Flow::boxed((), remove_item_step, nothing)
        });
}

/// Performs the step of `register` that covers `Rename-Item`.
fn register_rename_item(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Rename-Item",
        MODULE,
        "Renames an item in a PowerShell provider namespace.",
    )
    .aliases(&["ren", "rni"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        p("Path", "string")
            .position(0)
            .mandatory()
            .from_pipeline()
            .from_property()
            .sets(&["ByPath"]),
        literal_path_param().mandatory().sets(&["ByLiteralPath"]),
        p("NewName", "string")
            .position(1)
            .mandatory()
            .from_property(),
        sw("Force"),
        sw("PassThru"),
    ])
    .default_set("ByPath")
    .add(registry, platform, || {
        Flow::boxed((), rename_item_step, nothing)
    });
}

/// Performs the step of `register` that covers `New-Item`.
fn register_new_item(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("New-Item", MODULE, "Creates a new item.")
        .aliases(&["ni"])
        .should_process(ConfirmImpact::Medium)
        .params(vec![
            p("Path", "string[]")
                .position(0)
                .mandatory()
                .from_property(),
            p("Name", "string").position(1).from_property(),
            p("ItemType", "string").aliases(&["Type"]).from_property(),
            p("Value", "object").from_property(),
            sw("Force"),
        ])
        .add(registry, platform, || {
            Flow::boxed((), new_item_step, nothing)
        });

    Spec::new(
        "Clear-Item",
        MODULE,
        "Clears the contents of an item, but does not delete the item.",
    )
    .aliases(&["cli"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        sw("Force"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), clear_item_step, nothing)
    });
}

/// Performs the step of `register` that covers `Invoke-Item`.
fn register_invoke_item(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Invoke-Item",
        MODULE,
        "Performs the default action on the specified item.",
    )
    .aliases(&["ii"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), invoke_item_step, nothing)
    });
}

// ---------------------------------------------------------------- registry objects

/// The object of a registry key from an `entry` record.
pub(crate) fn registry_key_object(record: &serde_json::Value) -> Value {
    let path = jstr(record, "path").unwrap_or_default();
    let trimmed = path.trim_start_matches("registry:/");
    let name = trimmed.replace('/', "\\");
    let full_root = match name.split('\\').next().unwrap_or("") {
        "HKLM" => "HKEY_LOCAL_MACHINE",
        "HKCU" => "HKEY_CURRENT_USER",
        "HKCR" => "HKEY_CLASSES_ROOT",
        "HKU" => "HKEY_USERS",
        "HKCC" => "HKEY_CURRENT_CONFIG",
        other => other,
    };
    let rest = name.split_once('\\').map(|(_, rest)| rest.to_owned());
    let full = match &rest {
        Some(rest) => format!("{full_root}\\{rest}"),
        None => full_root.to_owned(),
    };
    let child = leaf_of(&path);
    let drive_path = format!("Microsoft.PowerShell.Core\\Registry::{full}");
    let parent = parent_of(&path).map(|parent| {
        let text = parent.trim_start_matches("registry:/").replace('/', "\\");
        format!("Microsoft.PowerShell.Core\\Registry::{text}")
    });
    custom_typed(
        &[
            "Microsoft.Win32.RegistryKey",
            "System.MarshalByRefObject",
            "System.Object",
        ],
        vec![
            ("Name", Value::from(full)),
            ("PSPath", Value::from(drive_path)),
            (
                "PSParentPath",
                match parent {
                    Some(text) => Value::from(text),
                    None => Value::Null,
                },
            ),
            ("PSChildName", Value::from(child)),
            (
                "PSProvider",
                Value::from("Microsoft.PowerShell.Core\\Registry"),
            ),
            ("PSIsContainer", Value::Bool(true)),
        ],
    )
}

/// Returns whether the record describes a container.
fn is_container(record: &serde_json::Value) -> bool {
    jstr(record, "type").as_deref() == Some("directory")
}

/// Returns whether the type of the record matches the arguments.
fn type_matches(record: &serde_json::Value, args: &Args) -> bool {
    let directory = is_container(record);
    let want_dir = args.flag("Directory");
    let want_file = args.flag("File");
    if want_dir && !want_file && !directory {
        return false;
    }
    if want_file && !want_dir && directory {
        return false;
    }
    if args.flag("Hidden") && !jbool(record, "hidden").unwrap_or(false) {
        return false;
    }
    if args.flag("ReadOnly") && !jbool(record, "readonly").unwrap_or(false) {
        return false;
    }
    true
}

/// Writes the entry of the record to the output.
fn emit_entry(
    cx: &mut dyn CmdletContext,
    record: &serde_json::Value,
    names_only: bool,
    relative: bool,
) -> Run {
    let platform = cx.platform();
    if names_only {
        let name = if relative {
            jstr(record, "relative").unwrap_or_else(|| jstr(record, "name").unwrap_or_default())
        } else {
            jstr(record, "name").unwrap_or_default()
        };
        return cx.write_object(Value::from(native_path(platform, &name)));
    }
    cx.write_object(entry_object(platform, record))
}

/// Implements the Get-ChildItem cmdlet.
fn get_child_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let iis = iis_paths(cx, args);
    if !iis.is_empty() {
        for path in iis {
            for item in crate::admin::iis::get_item(cx, &path)? {
                cx.write_object(item)?;
            }
        }
        return Ok(());
    }
    let targets = resolve_targets(cx, args, true, false)?;
    let include = args.texts(cx, "Include");
    let exclude = args.texts(cx, "Exclude");
    let filter = args.text(cx, "Filter");
    let names_only = args.flag("Name");
    let recurse = args.flag("Recurse");
    for target in targets {
        match target.provider {
            ProviderKind::FileSystem => {
                children_of_directory(
                    cx,
                    args,
                    &target,
                    &include,
                    &exclude,
                    filter.as_deref(),
                    names_only,
                    recurse,
                )?;
            }
            ProviderKind::Registry => {
                registry_children(cx, &target, &include, &exclude, names_only, recurse)?
            }
            kind => {
                let pattern = target.path.clone();
                for item in flat_matching(cx, kind, &pattern)? {
                    if !passes(&item.name, &include, &exclude) {
                        continue;
                    }
                    if names_only {
                        cx.write_object(Value::from(item.name))?;
                    } else {
                        cx.write_object(item.object)?;
                    }
                }
            }
        }
    }
    Ok(())
}

#[allow(
    clippy::too_many_arguments,
    reason = "the call passes every part of the request as its own argument"
)]
/// Writes the children of the directory to the output.
fn children_of_directory(
    cx: &mut dyn CmdletContext,
    args: &Args,
    target: &Target,
    include: &[String],
    exclude: &[String],
    filter: Option<&str>,
    names_only: bool,
    recurse: bool,
) -> Run {
    let Some(info) = entry_info(cx, &target.path)? else {
        return cx.write_error(not_found(&target.path));
    };
    if !is_container(&info) {
        if type_matches(&info, args) {
            emit_entry(cx, &info, names_only, false)?;
        }
        return Ok(());
    }
    let show_hidden = args.flag("Force") || args.flag("Hidden");
    let records: Vec<serde_json::Value> = if recurse {
        let mut program = Prog::new("find").arg(&target.path);
        let glob = match filter {
            Some(pattern) => format!("**/{pattern}"),
            None => "**".to_owned(),
        };
        program = program
            .opt("glob", &glob)
            .opt_raw("type", "any")
            .opt_bool("hidden", show_hidden);
        if let Some(depth) = args.int("Depth") {
            program = program.opt_int("depth", depth + 1);
        }
        if args.flag("FollowSymlink") {
            program = program.opt_bool("follow_links", true);
        }
        run_nurt(cx, &program.text(), false)?.records
    } else {
        list_dir(cx, &target.path, show_hidden)?
    };
    for record in records {
        let depth = record.get("depth").and_then(|v| v.as_i64()).unwrap_or(1);
        if depth == 0 {
            continue;
        }
        let name = jstr(&record, "name").unwrap_or_default();
        if let Some(pattern) = filter
            && !wildcard_match(pattern, &name)
        {
            continue;
        }
        if !passes(&name, include, exclude) || !type_matches(&record, args) {
            continue;
        }
        emit_entry(cx, &record, names_only, recurse)?;
    }
    Ok(())
}

/// Returns the registry path of the target.
fn registry_path_of(target: &Target) -> String {
    crate::providers::registry_nurt_path(&crate::providers::PsPath {
        provider: ProviderKind::Registry,
        drive: target.drive.clone(),
        path: target.path.clone(),
        original: target.original.clone(),
    })
}

/// Writes the child keys of the registry target to the output.
fn registry_children(
    cx: &mut dyn CmdletContext,
    target: &Target,
    include: &[String],
    exclude: &[String],
    names_only: bool,
    recurse: bool,
) -> Run {
    let root = registry_path_of(target);
    let mut pending = vec![root];
    while let Some(key) = pending.pop() {
        let result = run_nurt(cx, &Prog::new("list").arg(&key).text(), false)?;
        let mut keys: Vec<serde_json::Value> =
            result.records.into_iter().filter(is_container).collect();
        keys.sort_by_key(|record| jstr(record, "name").unwrap_or_default().to_lowercase());
        for record in &keys {
            let name = jstr(record, "name").unwrap_or_default();
            if passes(&name, include, exclude) {
                if names_only {
                    cx.write_object(Value::from(name))?;
                } else {
                    cx.write_object(registry_key_object(record))?;
                }
            }
        }
        if recurse {
            for record in keys.iter().rev() {
                if let Some(path) = jstr(record, "path") {
                    pending.push(path);
                }
            }
        }
    }
    Ok(())
}

/// Implements the Get-Item cmdlet.
fn get_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let iis = iis_paths(cx, args);
    if !iis.is_empty() {
        for path in iis {
            for item in crate::admin::iis::get_item(cx, &path)? {
                cx.write_object(item)?;
            }
        }
        return Ok(());
    }
    let targets = resolve_targets(cx, args, false, false)?;
    let include = args.texts(cx, "Include");
    let exclude = args.texts(cx, "Exclude");
    let filter = args.text(cx, "Filter");
    for target in targets {
        match target.provider {
            ProviderKind::FileSystem => {
                let name = leaf_of(&target.path);
                if !passes(&name, &include, &exclude) {
                    continue;
                }
                if let Some(pattern) = &filter
                    && !wildcard_match(pattern, &name)
                {
                    continue;
                }
                match entry_info(cx, &target.path)? {
                    Some(record) => {
                        let platform = cx.platform();
                        cx.write_object(entry_object(platform, &record))?;
                    }
                    None => cx.write_error(not_found(&target.path))?,
                }
            }
            ProviderKind::Registry => {
                let path = registry_path_of(&target);
                let result = run_nurt(cx, &Prog::new("info").arg(&path).text(), false)?;
                match result
                    .records
                    .into_iter()
                    .find(|r| jbool(r, "exists").unwrap_or(true))
                {
                    Some(record) => cx.write_object(registry_key_object(&record))?,
                    None => cx.write_error(not_found(&target.original))?,
                }
            }
            kind => {
                let found = flat_matching(cx, kind, &target.path)?;
                if found.is_empty() {
                    cx.write_error(not_found(&target.original))?;
                }
                for item in found {
                    if passes(&item.name, &include, &exclude) {
                        cx.write_object(item.object)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Returns whether the text is a valid path.
fn valid_path(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains('\0')
}

/// Implements the Test-Path cmdlet.
fn test_path_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let (texts, literal) = crate::management::common::path_texts(cx, args);
    if args.flag("IsValid") {
        for text in texts {
            cx.write_object(Value::Bool(valid_path(&text)))?;
        }
        return Ok(());
    }
    let path_type = args
        .text(cx, "PathType")
        .unwrap_or_else(|| "Any".to_owned())
        .to_ascii_lowercase();
    let newer = match args.value("NewerThan") {
        Some(Value::DateTime(date)) => Some(to_utc(date).to_unix()),
        _ => None,
    };
    let older = match args.value("OlderThan") {
        Some(Value::DateTime(date)) => Some(to_utc(date).to_unix()),
        _ => None,
    };
    for text in texts {
        if !valid_path(&text) {
            cx.write_object(Value::Bool(false))?;
            continue;
        }
        let parsed = crate::providers::parse_path(cx, &text);
        let found: Option<(bool, Option<(i64, u32)>)> = match parsed.provider {
            ProviderKind::FileSystem => {
                let expanded = crate::paths::expand_one(cx, &parsed.path, literal)?;
                let mut best: Option<(bool, Option<(i64, u32)>)> = None;
                for path in expanded.paths {
                    if let Some(record) = entry_info(cx, &path)? {
                        let modified = jstr(&record, "modified")
                            .as_deref()
                            .and_then(parse_iso)
                            .map(|date| date.to_unix());
                        best = Some((is_container(&record), modified));
                        break;
                    }
                }
                best
            }
            ProviderKind::Registry => {
                provider_available(cx, ProviderKind::Registry)?;
                let target = Target {
                    provider: ProviderKind::Registry,
                    drive: parsed.drive.clone(),
                    path: parsed.path.clone(),
                    original: text.clone(),
                    wildcard: false,
                };
                let path = registry_path_of(&target);
                let result = run_nurt(cx, &Prog::new("info").arg(&path).text(), false)?;
                result
                    .records
                    .into_iter()
                    .find(|r| jbool(r, "exists").unwrap_or(true))
                    .map(|record| (is_container(&record), None))
            }
            kind => {
                let found = flat_matching(cx, kind, &parsed.path)?;
                if parsed.path.is_empty() {
                    Some((true, None))
                } else {
                    found.first().map(|_| (false, None))
                }
            }
        };
        let mut result = match found {
            None => false,
            Some((container, modified)) => {
                let type_ok = match path_type.as_str() {
                    "container" => container,
                    "leaf" => !container,
                    _ => true,
                };
                let newer_ok = match (newer, modified) {
                    (Some(limit), Some(actual)) => actual > limit,
                    (Some(_), None) => false,
                    _ => true,
                };
                let older_ok = match (older, modified) {
                    (Some(limit), Some(actual)) => actual < limit,
                    (Some(_), None) => false,
                    _ => true,
                };
                type_ok && newer_ok && older_ok
            }
        };
        if args.has("Include") || args.has("Exclude") {
            let include = args.texts(cx, "Include");
            let exclude = args.texts(cx, "Exclude");
            result = result && passes(&leaf_of(&parsed.path), &include, &exclude);
        }
        cx.write_object(Value::Bool(result))?;
    }
    Ok(())
}

// ---------------------------------------------------------------- copy, move, remove, rename

/// Returns the sources that match the filters.
fn filtered_sources(cx: &mut dyn CmdletContext, args: &Args) -> Result<Vec<Target>, RuntimeError> {
    let include = args.texts(cx, "Include");
    let exclude = args.texts(cx, "Exclude");
    let filter = args.text(cx, "Filter");
    let mut kept = Vec::new();
    for target in resolve_targets(cx, args, false, false)? {
        let name = leaf_of(&target.path);
        if !passes(&name, &include, &exclude) {
            continue;
        }
        if let Some(pattern) = &filter
            && !wildcard_match(pattern, &name)
        {
            continue;
        }
        kept.push(target);
    }
    Ok(kept)
}

/// Returns the destination of the transfer.
fn destination_of(cx: &mut dyn CmdletContext, args: &Args) -> Result<Option<String>, RuntimeError> {
    let Some(text) = args.text(cx, "Destination") else {
        return Ok(None);
    };
    let parsed = crate::providers::parse_path(cx, &text);
    provider_available(cx, parsed.provider)?;
    if parsed.provider != ProviderKind::FileSystem {
        return Err(unsupported(
            "Copying or moving to a provider other than the file system",
        ));
    }
    Ok(Some(parsed.path))
}

/// Transfers the items with the command.
fn transfer(cx: &mut dyn CmdletContext, args: &Args, command: &str, action: &str) -> Run {
    let sources: Vec<Target> = filtered_sources(cx, args)?
        .into_iter()
        .filter(|target| target.provider == ProviderKind::FileSystem)
        .collect();
    if sources.is_empty() {
        return Ok(());
    }
    let Some(destination) = destination_of(cx, args)? else {
        return Err(RuntimeError::argument(
            "Cannot process the command because the Destination parameter is missing.",
        )
        .with_id("ParameterBindingException"));
    };
    let paths: Vec<String> = sources.iter().map(|target| target.path.clone()).collect();
    let mut program = Prog::new(command);
    program = match paths.as_slice() {
        [only] => program.arg(only),
        _ => program.args(&paths),
    };
    program = program.opt("to", &destination);
    let shown = paths.join(", ");
    let target = format!("Item: {shown} Destination: {destination}");
    let result = run_change(cx, &target, action, &program.text())?;
    if result.is_some() && !cx.what_if() && args.flag("PassThru") {
        let final_path = if paths.len() == 1 {
            match entry_info(cx, &destination)? {
                Some(record) if is_container(&record) && command == "copy" && paths.len() == 1 => {
                    let inside = crate::paths::join_path(
                        &destination,
                        &leaf_of(paths.first().map_or("", String::as_str)),
                    );
                    entry_info(cx, &inside)?.or(Some(record))
                }
                other => other,
            }
        } else {
            None
        };
        if let Some(record) = final_path {
            let platform = cx.platform();
            cx.write_object(entry_object(platform, &record))?;
        }
    }
    Ok(())
}

/// Implements the Copy-Item cmdlet.
fn copy_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if crate::admin::remote::copy_item_session(cx)? {
        return Ok(());
    }
    transfer(cx, args, "copy", "Copy File")
}

/// Implements the Move-Item cmdlet.
fn move_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    transfer(cx, args, "move", "Move File")
}

/// Implements the Remove-Item cmdlet.
fn remove_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let sources = filtered_sources(cx, args)?;
    let recurse = args.flag("Recurse");
    let mut files: Vec<String> = Vec::new();
    for target in sources {
        match target.provider {
            ProviderKind::FileSystem => files.push(target.path.clone()),
            ProviderKind::Registry => {
                let path = registry_path_of(&target);
                let shown = target.original.clone();
                run_change(
                    cx,
                    &shown,
                    "Remove Key",
                    &Prog::new("remove").arg(&path).text(),
                )?;
            }
            kind => {
                let found = flat_matching(cx, kind, &target.path)?;
                if found.is_empty() {
                    cx.write_error(not_found(&target.original))?;
                }
                for item in found {
                    if cx.should_process(&item.name, "Remove Item")? {
                        flat_remove(cx, kind, &item.name)?;
                    }
                }
            }
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    let program = match files.as_slice() {
        [only] => Prog::new("remove").arg(only),
        _ => Prog::new("remove").args(&files),
    };
    let action = if recurse {
        "Remove Directory"
    } else {
        "Remove File"
    };
    let shown = files.join(", ");
    let result = run_change(cx, &shown, action, &program.text())?;
    if let Some(result) = result
        && result.changed == 0
        && !cx.what_if()
        && files.iter().all(|f| !crate::values::has_wildcard(f))
    {
        for path in &files {
            cx.write_error(not_found(path))?;
        }
    }
    Ok(())
}

/// Implements the Rename-Item cmdlet.
fn rename_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some(new_name) = args.text(cx, "NewName") else {
        return Ok(());
    };
    let literal = args.has("LiteralPath");
    let texts = if literal {
        args.texts(cx, "LiteralPath")
    } else {
        args.texts(cx, "Path")
    };
    let targets = crate::management::common::resolve_texts(cx, &texts, literal, false)?;
    for target in targets {
        match target.provider {
            ProviderKind::FileSystem => {
                let program = Prog::new("rename")
                    .opt("path", &target.path)
                    .opt("to", &new_name);
                let shown = format!("Item: {} Destination: {}", target.path, new_name);
                let result = run_change(cx, &shown, "Rename File", &program.text())?;
                if result.is_some() && !cx.what_if() && args.flag("PassThru") {
                    let parent = parent_of(&target.path).unwrap_or_default();
                    let renamed = crate::paths::join_path(&parent, &new_name);
                    if let Some(record) = entry_info(cx, &renamed)? {
                        let platform = cx.platform();
                        cx.write_object(entry_object(platform, &record))?;
                    }
                }
            }
            ProviderKind::Registry => {
                let path = registry_path_of(&target);
                let program = Prog::new("rename").opt("path", &path).opt("to", &new_name);
                run_change(cx, &target.original, "Rename Key", &program.text())?;
            }
            kind => {
                if cx.should_process(&target.path, "Rename Item")? {
                    let found = flat_matching(cx, kind, &target.path)?;
                    let Some(item) = found.into_iter().next() else {
                        cx.write_error(not_found(&target.original))?;
                        continue;
                    };
                    flat_set(cx, kind, &new_name, item.value)?;
                    flat_remove(cx, kind, &item.name)?;
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- New-Item

/// Returns the text of the value joined with the separator.
fn value_text(cx: &mut dyn CmdletContext, value: &Value) -> String {
    let separator = crate::support::newline(cx.platform());
    let mut parts: Vec<String> = Vec::new();
    for item in crate::values::items_of(value) {
        parts.push(cx.to_text(&item));
    }
    if parts.len() > 1 {
        let mut text = parts.join(separator);
        text.push_str(separator);
        text
    } else {
        parts.into_iter().next().unwrap_or_default()
    }
}

/// Implements the New-Item cmdlet.
fn new_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let item_type = args
        .text(cx, "ItemType")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let force = args.flag("Force");
    let name = args.text(cx, "Name");
    let paths = args.texts(cx, "Path");
    for text in paths {
        let parsed = crate::providers::parse_path(cx, &text);
        provider_available(cx, parsed.provider)?;
        let location = match (&name, parsed.provider) {
            (Some(name), ProviderKind::FileSystem) => crate::paths::join_path(&parsed.path, name),
            _ => parsed.path.clone(),
        };
        match parsed.provider {
            ProviderKind::FileSystem => {
                let kind = if item_type.is_empty() {
                    "file".to_owned()
                } else {
                    item_type.clone()
                };
                let program = match kind.as_str() {
                    "directory" | "dir" | "container" => {
                        let mut program = Prog::new("create")
                            .arg(&location)
                            .opt_raw("type", "directory");
                        if !force {
                            program = program.opt_raw("on_exists", "error");
                        }
                        program
                    }
                    "file" => {
                        if let Some(value) = args.value("Value") {
                            let content = value_text(cx, &value);
                            Prog::new("write")
                                .arg(&location)
                                .arg(&content)
                                .opt_raw("mode", if force { "overwrite" } else { "create" })
                        } else {
                            let mut program =
                                Prog::new("create").arg(&location).opt_raw("type", "file");
                            program =
                                program.opt_raw("on_exists", if force { "skip" } else { "error" });
                            program
                        }
                    }
                    "symboliclink" | "junction" | "hardlink" | "link" => {
                        let target =
                            args.value("Value").map(|v| cx.to_text(&v)).ok_or_else(|| {
                                RuntimeError::argument(
                                    "The link needs a target: give it with -Value.",
                                )
                                .with_id("ParameterBindingException")
                            })?;
                        let target = cx.resolve_path(&target).to_string_lossy().into_owned();
                        let mut program = Prog::new("create").arg(&location);
                        program = match kind.as_str() {
                            "junction" => program.opt_raw("type", "junction"),
                            "hardlink" => program.opt_raw("type", "link").opt_bool("hard", true),
                            _ => program.opt_raw("type", "link"),
                        };
                        program.opt("target", &target)
                    }
                    other => return Err(crate::support::bad_value("ItemType", other)),
                };
                let result = run_change(cx, &location, "Create File", &program.text())?;
                if result.is_some()
                    && !cx.what_if()
                    && let Some(record) = entry_info(cx, &location)?
                {
                    let platform = cx.platform();
                    cx.write_object(entry_object(platform, &record))?;
                }
            }
            ProviderKind::Registry => {
                let target = Target {
                    provider: ProviderKind::Registry,
                    drive: parsed.drive.clone(),
                    path: match &name {
                        Some(name) => {
                            format!("{}/{}", parsed.path.trim_end_matches(['/', '\\']), name)
                        }
                        None => parsed.path.clone(),
                    },
                    original: text.clone(),
                    wildcard: false,
                };
                let path = registry_path_of(&target);
                let program = Prog::new("create").arg(&path).opt_raw("type", "directory");
                let result = run_change(cx, &path, "Create Key", &program.text())?;
                if result.is_some() && !cx.what_if() {
                    let info = run_nurt(cx, &Prog::new("info").arg(&path).text(), false)?;
                    if let Some(record) = info.records.into_iter().next() {
                        cx.write_object(registry_key_object(&record))?;
                    }
                }
            }
            kind => {
                let item_name = name.clone().unwrap_or_else(|| parsed.path.clone());
                let value = args.value("Value").unwrap_or(Value::Null);
                if cx.should_process(&item_name, "Create Item")? {
                    flat_set(cx, kind, &item_name, value)?;
                    if let Some(item) = flat_items(cx, kind)?
                        .into_iter()
                        .find(|item| item.name.eq_ignore_ascii_case(&item_name))
                    {
                        cx.write_object(item.object)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Implements the Clear-Item cmdlet.
fn clear_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    for target in filtered_sources(cx, args)? {
        match target.provider {
            ProviderKind::FileSystem | ProviderKind::Registry => {
                return Err(RuntimeError::new(
                    "System.NotSupportedException",
                    "The provider does not support Clear-Item; use Clear-Content or Remove-ItemProperty.",
                )
                .with_id("NotSupported")
                .with_category(ErrorCategory::InvalidOperation));
            }
            kind => {
                for item in flat_matching(cx, kind, &target.path)? {
                    if cx.should_process(&item.name, "Clear Item")? {
                        let cleared = if kind == ProviderKind::Environment {
                            Value::from("")
                        } else {
                            Value::Null
                        };
                        flat_set(cx, kind, &item.name, cleared)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Implements the Invoke-Item cmdlet.
fn invoke_item_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let platform = cx.platform();
    for target in filtered_sources(cx, args)? {
        if target.provider != ProviderKind::FileSystem {
            continue;
        }
        let command: Vec<String> = match platform {
            Platform::Windows => vec![
                "cmd".to_owned(),
                "/c".to_owned(),
                "start".to_owned(),
                String::new(),
                target.path.clone(),
            ],
            Platform::MacOs => vec!["open".to_owned(), target.path.clone()],
            Platform::Linux => vec!["xdg-open".to_owned(), target.path.clone()],
        };
        let program = Prog::new("run").args(&command).opt_bool("background", true);
        run_change(cx, &target.path, "Invoke Item", &program.text())?;
    }
    Ok(())
}

/// A `PathInfo`-like object: a string that carries the properties of
/// `Resolve-Path`.
pub(crate) fn path_info(path: &str, provider_path: &str, provider: &str, drive: &str) -> Value {
    let object = PsObject::wrap(
        Value::from(path),
        vec![
            "System.Management.Automation.PathInfo".to_owned(),
            "System.Object".to_owned(),
        ],
    );
    for (name, value) in [
        ("Drive", Value::from(drive)),
        ("Path", Value::from(path)),
        ("Provider", Value::from(provider)),
        ("ProviderPath", Value::from(provider_path)),
    ] {
        object.set_member(PsMember::NoteProperty {
            name: name.to_owned(),
            value,
        });
    }
    Value::Object(Arc::new(object))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
