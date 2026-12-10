// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::management::properties
// Responsibility:   Get-ItemProperty, Get-ItemPropertyValue, Set-ItemProperty, New-ItemProperty and Remove-ItemProperty.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The item property cmdlets. The properties of a file system item are the
//! properties of its `FileInfo`; `Set-ItemProperty` changes `IsReadOnly`,
//! `Attributes` and the times with the command `attributes`. The properties
//! of a registry key are its values, read with `list` and `read` and written
//! with `write` and `remove` on `registry:/` paths.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, RuntimeError, Value,
};

use crate::clock::{format_net, to_utc};
use crate::management::common::{Target, iis_paths, resolve_targets};
use crate::objects::entry_object;
use crate::paths::entry_info;
use crate::program::Prog;
use crate::providers::{ProviderKind, flat_matching, flat_set};
use crate::support::{
    Args, Flow, Run, Spec, jstr, literal_path_param, not_found, nothing, p, path_param, run_change,
    run_nurt, sw,
};
use crate::values::{custom_owned, expand_property, get_member};

const MODULE: &str = "Microsoft.PowerShell.Management";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_get_itemproperty(registry, platform);
    register_set_itemproperty(registry, platform);
    register_remove_itemproperty(registry, platform);
}

/// Performs the step of `register` that covers `Get-ItemProperty`.
fn register_get_itemproperty(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-ItemProperty",
        MODULE,
        "Gets the properties of a specified item.",
    )
    .aliases(&["gp"])
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Name", "string[]").position(1),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), get_property_step, nothing)
    });

    Spec::new(
        "Get-ItemPropertyValue",
        MODULE,
        "Gets the value for one or more properties of a specified item.",
    )
    .aliases(&["gpv"])
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Name", "string[]").position(1).mandatory(),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), get_property_value_step, nothing)
    });
}

/// Performs the step of `register` that covers `Set-ItemProperty`.
fn register_set_itemproperty(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Set-ItemProperty",
        MODULE,
        "Creates or changes the value of a property of an item.",
    )
    .aliases(&["sp"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Name", "string").position(1).mandatory(),
        p("Value", "object").position(2).mandatory(),
        p("Type", "string"),
        sw("Force"),
        sw("PassThru"),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), set_property_step, nothing)
    });

    Spec::new(
        "New-ItemProperty",
        MODULE,
        "Creates a new property for an item and sets its value.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Name", "string")
            .position(1)
            .mandatory()
            .aliases(&["PSProperty"]),
        p("PropertyType", "string").aliases(&["Type"]),
        p("Value", "object"),
        sw("Force"),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), new_property_step, nothing)
    });
}

/// Performs the step of `register` that covers `Remove-ItemProperty`.
fn register_remove_itemproperty(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Remove-ItemProperty",
        MODULE,
        "Deletes the property and its value from an item.",
    )
    .aliases(&["rp"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        path_param(),
        literal_path_param(),
        p("Name", "string[]")
            .position(1)
            .mandatory()
            .aliases(&["PSProperty"]),
        sw("Force"),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), remove_property_step, nothing)
    });
}

/// Returns the registry key path of the target.
fn registry_key_path(target: &Target) -> String {
    crate::providers::registry_nurt_path(&crate::providers::PsPath {
        provider: ProviderKind::Registry,
        drive: target.drive.clone(),
        path: target.path.clone(),
        original: target.original.clone(),
    })
}

/// The type name of the engine for a PowerShell registry value kind.
fn registry_type(name: &str) -> Result<&'static str, RuntimeError> {
    Ok(match name.to_ascii_lowercase().as_str() {
        "string" => "string",
        "expandstring" => "expand_string",
        "multistring" => "multi_string",
        "dword" => "dword",
        "qword" => "qword",
        "binary" => "binary",
        "none" | "unknown" => "none",
        other => return Err(crate::support::bad_value("Type", other)),
    })
}

/// Returns the text of the registry value.
fn registry_value_text(cx: &mut dyn CmdletContext, value: &Value) -> String {
    match value {
        Value::Array(array) => array
            .to_vec()
            .iter()
            .map(|item| cx.to_text(item))
            .collect::<Vec<_>>()
            .join("\n"),
        other => cx.to_text(other),
    }
}

/// The PowerShell value of a `registry_value` record.
fn registry_value_of(record: &serde_json::Value) -> Value {
    match record.get("value") {
        Some(serde_json::Value::Number(number)) => match number.as_i64() {
            Some(v) => match i32::try_from(v) {
                Ok(small) => Value::Int32(small),
                Err(_) => Value::Int64(v),
            },
            None => Value::Double(number.as_f64().unwrap_or(0.0)),
        },
        Some(serde_json::Value::String(text)) => Value::from(text.as_str()),
        Some(serde_json::Value::Array(items)) => Value::array(
            items
                .iter()
                .map(|item| match item {
                    serde_json::Value::String(text) => Value::from(text.as_str()),
                    serde_json::Value::Number(n) => {
                        Value::Byte(num_traits::AsPrimitive::<u8>::as_(n.as_u64().unwrap_or(0)))
                    }
                    _ => Value::Null,
                })
                .collect(),
        ),
        _ => Value::Null,
    }
}

/// Returns the provider properties of the path.
fn psprops(path: &str, key_path: &str, parent: &str) -> Vec<(String, Value)> {
    vec![
        (
            "PSPath".to_owned(),
            Value::from(format!("Microsoft.PowerShell.Core\\Registry::{path}")),
        ),
        (
            "PSParentPath".to_owned(),
            Value::from(format!("Microsoft.PowerShell.Core\\Registry::{parent}")),
        ),
        (
            "PSChildName".to_owned(),
            Value::from(crate::objects::leaf_of(key_path)),
        ),
        (
            "PSProvider".to_owned(),
            Value::from("Microsoft.PowerShell.Core\\Registry"),
        ),
    ]
}

/// Returns the properties of the registry key.
fn registry_properties(
    cx: &mut dyn CmdletContext,
    target: &Target,
    names: &[String],
) -> Result<Value, RuntimeError> {
    let key = registry_key_path(target);
    let mut found: Vec<(String, Value)> = Vec::new();
    if names.is_empty() {
        let result = run_nurt(cx, &Prog::new("list").arg(&key).text(), false)?;
        for record in result.records {
            if jstr(&record, "type").as_deref() == Some("directory") {
                continue;
            }
            let name = jstr(&record, "name").unwrap_or_default();
            found.push((name, registry_value_of(&record)));
        }
    } else {
        for name in names {
            let path = format!("{key}/{name}");
            let result = run_nurt(cx, &Prog::new("read").arg(&path).text(), false)?;
            let Some(record) = result.records.into_iter().next() else {
                cx.write_error(property_missing(name, &target.original))?;
                continue;
            };
            found.push((name.clone(), registry_value_of(&record)));
        }
    }
    let native = target.path.replace('/', "\\");
    let full = format!("{}\\{}", registry_root_name(&target.drive), native);
    let parent = crate::objects::parent_of(&native).unwrap_or_default();
    let mut properties = found;
    properties.extend(psprops(
        &full,
        &native,
        &format!("{}\\{}", registry_root_name(&target.drive), parent),
    ));
    Ok(custom_owned(properties))
}

/// Returns the name of the registry root of the drive.
fn registry_root_name(drive: &str) -> &'static str {
    match drive.to_ascii_uppercase().as_str() {
        "HKLM" => "HKEY_LOCAL_MACHINE",
        "HKCU" => "HKEY_CURRENT_USER",
        "HKCR" => "HKEY_CLASSES_ROOT",
        "HKU" => "HKEY_USERS",
        "HKCC" => "HKEY_CURRENT_CONFIG",
        _ => "HKEY_LOCAL_MACHINE",
    }
}

/// Builds the error for the property that is missing.
fn property_missing(name: &str, path: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.PSArgumentException",
        format!("Property {name} does not exist at path {path}."),
    )
    .with_id("GetLocationPropertyValueNotFound")
    .with_category(ErrorCategory::InvalidArgument)
}

/// Selects the properties of the object by the names.
fn select_names(
    cx: &mut dyn CmdletContext,
    object: &Value,
    names: &[String],
) -> Result<Value, RuntimeError> {
    let mut chosen: Vec<(String, Value)> = Vec::new();
    for pattern in names {
        for name in expand_property(object, pattern) {
            match get_member(cx, object, &name)? {
                Some(value) => chosen.push((name, value)),
                None => cx.write_error(property_missing(&name, "the item"))?,
            }
        }
    }
    for hidden in [
        "PSPath",
        "PSParentPath",
        "PSChildName",
        "PSProvider",
        "PSDrive",
    ] {
        if let Some(value) = get_member(cx, object, hidden)? {
            chosen.push((hidden.to_owned(), value));
        }
    }
    Ok(custom_owned(chosen))
}

/// Implements the Get-ItemProperty cmdlet.
fn get_property_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let names = args.texts(cx, "Name");
    for target in resolve_targets(cx, args, true, false)? {
        match target.provider {
            ProviderKind::FileSystem => match entry_info(cx, &target.path)? {
                Some(record) => {
                    let platform = cx.platform();
                    let object = entry_object(platform, &record);
                    if names.is_empty() {
                        cx.write_object(object)?;
                    } else {
                        let selected = select_names(cx, &object, &names)?;
                        cx.write_object(selected)?;
                    }
                }
                None => cx.write_error(not_found(&target.path))?,
            },
            ProviderKind::Registry => {
                let object = registry_properties(cx, &target, &names)?;
                cx.write_object(object)?;
            }
            kind => {
                for item in flat_matching(cx, kind, &target.path)? {
                    if names.is_empty() {
                        cx.write_object(item.object)?;
                    } else {
                        let selected = select_names(cx, &item.object, &names)?;
                        cx.write_object(selected)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Implements the Get-ItemPropertyValue cmdlet.
fn get_property_value_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let names = args.texts(cx, "Name");
    for target in resolve_targets(cx, args, true, false)? {
        match target.provider {
            ProviderKind::FileSystem => match entry_info(cx, &target.path)? {
                Some(record) => {
                    let platform = cx.platform();
                    let object = entry_object(platform, &record);
                    for name in &names {
                        match get_member(cx, &object, name)? {
                            Some(value) => cx.write_object(value)?,
                            None => cx.write_error(property_missing(name, &target.path))?,
                        }
                    }
                }
                None => cx.write_error(not_found(&target.path))?,
            },
            ProviderKind::Registry => {
                let key = registry_key_path(&target);
                for name in &names {
                    let result = run_nurt(
                        cx,
                        &Prog::new("read").arg(&format!("{key}/{name}")).text(),
                        false,
                    )?;
                    match result.records.into_iter().next() {
                        Some(record) => cx.write_object(registry_value_of(&record))?,
                        None => cx.write_error(property_missing(name, &target.original))?,
                    }
                }
            }
            kind => {
                for item in flat_matching(cx, kind, &target.path)? {
                    for name in &names {
                        match get_member(cx, &item.object, name)? {
                            Some(value) => cx.write_object(value)?,
                            None => cx.write_error(property_missing(name, &item.name))?,
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Returns whether the value is true.
fn truthy(cx: &mut dyn CmdletContext, value: &Value) -> bool {
    cx.to_bool(value)
}

/// Returns the read-only and hidden flags of the attribute text.
fn attribute_flags(text: &str) -> (Option<bool>, Option<bool>) {
    let lowered = text.to_ascii_lowercase();
    let readonly = if lowered.contains("readonly") {
        Some(true)
    } else {
        None
    };
    let hidden = if lowered.contains("hidden") {
        Some(true)
    } else {
        None
    };
    (readonly, hidden)
}

/// Builds the program that changes the property of the file.
fn file_property_program(
    cx: &mut dyn CmdletContext,
    path: &str,
    name: &str,
    value: &Value,
) -> Result<Prog, RuntimeError> {
    let base = Prog::new("attributes").arg(path);
    let lowered = name.to_ascii_lowercase();
    match lowered.as_str() {
        "isreadonly" => Ok(base.opt_bool("readonly", truthy(cx, value))),
        "attributes" => {
            let text = cx.to_text(value);
            let (readonly, hidden) = attribute_flags(&text);
            Ok(base
                .opt_bool("readonly", readonly.unwrap_or(false))
                .opt_bool("hidden", hidden.unwrap_or(false)))
        }
        "lastwritetime" | "lastwritetimeutc" | "creationtime" | "creationtimeutc"
        | "lastaccesstime" | "lastaccesstimeutc" => {
            let Value::DateTime(date) = value else {
                return Err(RuntimeError::invalid_cast(
                    &cx.to_text(value),
                    &value.type_name().unwrap_or_default(),
                    "System.DateTime",
                ));
            };
            let text = format_net(to_utc(*date), "yyyy-MM-dd'T'HH:mm:ss'Z'");
            let option = if lowered.starts_with("lastwrite") {
                "modified"
            } else if lowered.starts_with("creation") {
                "created"
            } else {
                "accessed"
            };
            Ok(base.opt(option, &text))
        }
        other => Err(RuntimeError::new(
            "System.Management.Automation.PSArgumentException",
            format!("The property '{other}' of a file system item cannot be changed."),
        )
        .with_id("SetPropertyNotSupported")
        .with_category(ErrorCategory::InvalidArgument)),
    }
}

/// Implements the Set-ItemProperty cmdlet.
fn set_property_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some(name) = args.text(cx, "Name") else {
        return Ok(());
    };
    let value = args.get("Value").cloned().unwrap_or(Value::Null);
    let type_name = args.text(cx, "Type");
    let iis = iis_paths(cx, args);
    if !iis.is_empty() {
        for path in iis {
            crate::admin::iis::set_item_property(cx, &path, &name, &value)?;
        }
        return Ok(());
    }
    for target in resolve_targets(cx, args, false, false)? {
        match target.provider {
            ProviderKind::FileSystem => {
                let program = file_property_program(cx, &target.path, &name, &value)?;
                let shown = format!("Item: {} Property: {}", target.path, name);
                run_change(cx, &shown, "Set Property", &program.text())?;
                if args.flag("PassThru")
                    && !cx.what_if()
                    && let Some(record) = entry_info(cx, &target.path)?
                {
                    let platform = cx.platform();
                    let object = entry_object(platform, &record);
                    let selected = select_names(cx, &object, std::slice::from_ref(&name))?;
                    cx.write_object(selected)?;
                }
            }
            ProviderKind::Registry => {
                let key = registry_key_path(&target);
                let kind = match &type_name {
                    Some(text) => registry_type(text)?,
                    None => infer_registry_type(&value),
                };
                let text = registry_value_text(cx, &value);
                let program = Prog::new("write")
                    .arg(&format!("{key}/{name}"))
                    .arg(&text)
                    .opt_raw("value_type", kind)
                    .opt_raw("mode", "overwrite");
                let shown = format!("Item: {} Property: {}", target.original, name);
                run_change(cx, &shown, "Set Property", &program.text())?;
            }
            kind => {
                if cx.should_process(&target.path, "Set Property")? {
                    flat_set(cx, kind, &target.path, value.clone())?;
                }
            }
        }
    }
    Ok(())
}

/// Returns the registry type that fits the value.
fn infer_registry_type(value: &Value) -> &'static str {
    match value {
        Value::Int32(_)
        | Value::UInt32(_)
        | Value::Int16(_)
        | Value::UInt16(_)
        | Value::Byte(_) => "dword",
        Value::Int64(_) | Value::UInt64(_) => "qword",
        Value::Array(array) => {
            let items = array.to_vec();
            if !items.is_empty() && items.iter().all(|item| matches!(item, Value::Byte(_))) {
                "binary"
            } else {
                "multi_string"
            }
        }
        _ => "string",
    }
}

/// Implements the New-ItemProperty cmdlet.
fn new_property_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some(name) = args.text(cx, "Name") else {
        return Ok(());
    };
    let value = args.get("Value").cloned().unwrap_or(Value::Null);
    let type_name = args.text(cx, "PropertyType");
    for target in resolve_targets(cx, args, false, false)? {
        if target.provider != ProviderKind::Registry {
            return Err(RuntimeError::new(
                "System.NotSupportedException",
                "New-ItemProperty is supported by the Registry provider only.",
            )
            .with_id("NotSupported")
            .with_category(ErrorCategory::InvalidOperation));
        }
        let key = registry_key_path(&target);
        let kind = match &type_name {
            Some(text) => registry_type(text)?,
            None => infer_registry_type(&value),
        };
        let text = if value.is_null() {
            String::new()
        } else {
            registry_value_text(cx, &value)
        };
        let mode = if args.flag("Force") {
            "overwrite"
        } else {
            "create"
        };
        let program = Prog::new("write")
            .arg(&format!("{key}/{name}"))
            .arg(&text)
            .opt_raw("value_type", kind)
            .opt_raw("mode", mode);
        let shown = format!("Item: {} Property: {}", target.original, name);
        let result = run_change(cx, &shown, "Create Property", &program.text())?;
        if result.is_some() && !cx.what_if() {
            let object = registry_properties(cx, &target, std::slice::from_ref(&name))?;
            cx.write_object(object)?;
        }
    }
    Ok(())
}

/// Implements the Remove-ItemProperty cmdlet.
fn remove_property_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let names = args.texts(cx, "Name");
    for target in resolve_targets(cx, args, false, false)? {
        match target.provider {
            ProviderKind::Registry => {
                let key = registry_key_path(&target);
                for name in &names {
                    let program = Prog::new("remove").arg(&format!("{key}/{name}"));
                    let shown = format!("Item: {} Property: {}", target.original, name);
                    run_change(cx, &shown, "Remove Property", &program.text())?;
                }
            }
            _ => {
                return Err(RuntimeError::new(
                    "System.NotSupportedException",
                    "Remove-ItemProperty is supported by the Registry provider only.",
                )
                .with_id("NotSupported")
                .with_category(ErrorCategory::InvalidOperation));
            }
        }
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
