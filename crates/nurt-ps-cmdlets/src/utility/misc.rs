// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::misc
// Responsibility:   Get-Random, New-Guid, New-Object, Read-Host, Get-Host, Get-Culture, Get-UICulture, Get-Uptime, Get-Error, Get-TypeData, Update-TypeData and Get-FormatData.
// Dependencies:     nurt_ps_runtime, uuid
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Small utility cmdlets: `Get-Random`, `New-Guid`, `New-Object`,
//! `Read-Host`, `Get-Host`, `Get-Culture`, `Get-UICulture`, `Get-Uptime`,
//! `Get-Error`, `Get-TypeData`, `Update-TypeData` and `Get-FormatData`.

use std::cell::Cell;

use nurt_ps_runtime::error::E_COM_UNSUPPORTED;
use nurt_ps_runtime::value::DateTimeKind;
use nurt_ps_runtime::{
    CallContext, CmdletContext, CommandRegistry, ErrorCategory, Platform, PsDateTime, PsHashtable,
    PsMember, RuntimeError, TypeRef, Value,
};

use crate::clock::{parse_iso, to_local};
use crate::objects::seconds_span;
use crate::program::Prog;
use crate::support::{
    Args, Flow, Run, Spec, current_input, input_object, nothing, p, plain_variable, run_nurt, sw,
};
use crate::utility::secure::secure_string;
use crate::values::{custom, custom_typed, items_of, num_f64, num_i64};

const MODULE: &str = "Microsoft.PowerShell.Utility";
const HOST_MODULE: &str = "Microsoft.PowerShell.Host";
const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

thread_local! {
    /// State of the generator of the thread: `Get-Random -SetSeed` seeds the
    /// generator of the thread that runs the pipeline.
    static STATE: Cell<u64> = const { Cell::new(0) };
}

/// Mixes the bits of the value.
fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

/// Returns a seed that is derived from the time.
fn time_seed() -> u64 {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| num_traits::AsPrimitive::<u64>::as_(d.as_nanos()))
        .unwrap_or(1);
    let marker = 0u8;
    let address = &marker as *const u8 as usize as u64;
    mix(elapsed ^ address.rotate_left(32)) | 1
}

/// The next 64 random bits of the generator shared by the cmdlets.
pub(crate) fn next_u64() -> u64 {
    STATE.with(|cell| {
        let current = if cell.get() == 0 {
            time_seed()
        } else {
            cell.get()
        };
        let next = current.wrapping_add(GOLDEN);
        cell.set(next);
        mix(next)
    })
}

/// Sets the seed of the shared generator (`Get-Random -SetSeed`).
pub(crate) fn seed(value: i64) {
    STATE.with(|cell| cell.set(mix(num_traits::AsPrimitive::<u64>::as_(value)) | 1));
}

/// Returns a random number below the range.
fn below(range: u64) -> u64 {
    if range == 0 {
        return 0;
    }
    ((u128::from(next_u64()) * u128::from(range)) >> 64) as u64
}

/// Returns a random number between zero and one.
fn unit_double() -> f64 {
    (next_u64() >> 11) as f64 / (1u64 << 53) as f64
}

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_get_random(registry, platform);
    register_read_host(registry, platform);
    register_get_uiculture(registry, platform);
    register_get_typedata(registry, platform);
    register_get_formatdata(registry, platform);
}

/// Performs the step of `register` that covers `Get-Random`.
fn register_get_random(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-Random",
        MODULE,
        "Gets a random number, or selects objects randomly from a collection.",
    )
    .params(vec![
        p("SetSeed", "int"),
        p("Maximum", "object").position(0),
        p("Minimum", "object").position(1),
        p("InputObject", "object[]").position(0).from_pipeline(),
        p("Count", "int"),
        sw("Shuffle"),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), random_collect, random_done)
    });

    Spec::new("New-Guid", MODULE, "Creates a GUID.")
        .output(&["System.Guid"])
        .add(registry, platform, || {
            Flow::boxed((), new_guid_step, nothing)
        });

    Spec::new(
        "New-Object",
        MODULE,
        "Creates an instance of a .NET or COM object.",
    )
    .params(vec![
        p("TypeName", "string")
            .position(0)
            .mandatory()
            .sets(&["Net"]),
        p("ArgumentList", "object[]").position(1),
        p("ComObject", "string").mandatory().sets(&["Com"]),
        sw("Strict"),
        p("Property", "hashtable"),
    ])
    .default_set("Net")
    .add(registry, platform, || {
        Flow::boxed((), new_object_step, nothing)
    });
}

/// Performs the step of `register` that covers `Read-Host`.
fn register_read_host(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Read-Host",
        HOST_MODULE,
        "Reads a line of input from the console.",
    )
    .params(vec![
        p("Prompt", "object").position(0),
        sw("AsSecureString"),
        sw("MaskInput"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), read_host_step, nothing)
    });

    Spec::new(
        "Get-Host",
        HOST_MODULE,
        "Gets an object that represents the current host program.",
    )
    .add(registry, platform, || {
        Flow::boxed((), get_host_step, nothing)
    });

    Spec::new(
        "Get-Culture",
        MODULE,
        "Gets the current culture set in the operating system.",
    )
    .params(vec![p("Name", "string").position(0), sw("ListAvailable")])
    .add(registry, platform, || {
        Flow::boxed((), get_culture_step, nothing)
    });
}

/// Performs the step of `register` that covers `Get-UICulture`.
fn register_get_uiculture(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-UICulture",
        MODULE,
        "Gets the current UI culture settings in the operating system.",
    )
    .add(registry, platform, || {
        Flow::boxed((), get_culture_step, nothing)
    });

    Spec::new(
        "Get-Uptime",
        MODULE,
        "Returns the time elapsed since the last boot of the operating system.",
    )
    .params(vec![sw("Since")])
    .add(registry, platform, || {
        Flow::boxed((), get_uptime_step, nothing)
    });

    Spec::new(
        "Get-Error",
        MODULE,
        "Gets and displays the most recent error messages from the current session.",
    )
    .params(vec![input_object(), p("Newest", "int").position(0)])
    .add(registry, platform, || {
        Flow::boxed((), get_error_step, nothing)
    });
}

/// Performs the step of `register` that covers `Get-TypeData`.
fn register_get_typedata(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-TypeData",
        MODULE,
        "Gets the extended type data in the current session.",
    )
    .params(vec![p("TypeName", "string[]").position(0)])
    .add(registry, platform, || {
        Flow::boxed((), get_type_data_step, nothing)
    });

    Spec::new(
        "Update-TypeData",
        MODULE,
        "Updates the extended type data in the session.",
    )
    .params(vec![
        p("TypeName", "string").mandatory(),
        p("MemberType", "string"),
        p("MemberName", "string"),
        p("Value", "object"),
        p("SecondValue", "object"),
        p("DefaultDisplayPropertySet", "string[]"),
        p("DefaultKeyPropertySet", "string[]"),
        p("DefaultDisplayProperty", "string"),
        sw("Force"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), update_type_data_step, nothing)
    });
}

/// Performs the step of `register` that covers `Get-FormatData`.
fn register_get_formatdata(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-FormatData",
        MODULE,
        "Gets the formatting data in the current session.",
    )
    .params(vec![
        p("TypeName", "string[]").position(0),
        sw("PowerShellVersion"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), get_format_data_step, nothing)
    });
}

/// Collects the input objects of the Get-Random cmdlet.
fn random_collect(state: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if args.has("InputObject") {
        for item in args.items("InputObject") {
            state.push(item);
        }
        return Ok(());
    }
    if let Some(item) = cx.input() {
        state.push(item.clone());
    }
    Ok(())
}

/// Returns whether the value is a floating point number.
fn is_floating(value: &Value) -> bool {
    matches!(
        value,
        Value::Double(_) | Value::Single(_) | Value::Decimal(_)
    ) || matches!(value, Value::String(text) if text.contains('.'))
}

/// Returns the integer value in the smallest fitting type.
fn number_value(value: i64) -> Value {
    match i32::try_from(value) {
        Ok(small) => Value::Int32(small),
        Err(_) => Value::Int64(value),
    }
}

/// Shuffles the items in place.
fn shuffle(items: &mut [Value]) {
    for index in (1..items.len()).rev() {
        let other = num_traits::AsPrimitive::<usize>::as_(below(index as u64 + 1));
        items.swap(index, other);
    }
}

/// Finishes the Get-Random cmdlet.
fn random_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if let Some(value) = args.int("SetSeed") {
        seed(value);
    }
    let selecting = args.has("InputObject") || (cx.expecting_input() && !args.has("Maximum"));
    if selecting {
        let mut pool = items.clone();
        if args.flag("Shuffle") {
            shuffle(&mut pool);
            return cx.write_enumerated(pool);
        }
        let count = num_traits::AsPrimitive::<usize>::as_(args.int("Count").unwrap_or(1).max(0));
        shuffle(&mut pool);
        pool.truncate(count);
        return cx.write_enumerated(pool);
    }
    let count = args.int("Count").unwrap_or(1).max(0);
    let maximum = args.value("Maximum");
    let minimum = args.value("Minimum");
    let floating =
        maximum.as_ref().is_some_and(is_floating) || minimum.as_ref().is_some_and(is_floating);
    for _ in 0..count {
        if floating {
            let low = minimum.as_ref().and_then(num_f64).unwrap_or(0.0);
            let high = maximum
                .as_ref()
                .and_then(num_f64)
                .unwrap_or(f64::from(i32::MAX));
            if high <= low {
                return Err(range_error(low, high));
            }
            cx.write_object(Value::Double(low + unit_double() * (high - low)))?;
        } else {
            let low = minimum.as_ref().and_then(num_i64).unwrap_or(0);
            let high = maximum
                .as_ref()
                .and_then(num_i64)
                .unwrap_or(i64::from(i32::MAX));
            if maximum.is_some() && high == 0 && minimum.is_none() {
                cx.write_object(Value::Int32(0))?;
                continue;
            }
            if high <= low {
                return Err(range_error(low as f64, high as f64));
            }
            let span = num_traits::AsPrimitive::<u64>::as_(i128::from(high) - i128::from(low));
            let picked = low.wrapping_add(num_traits::AsPrimitive::<i64>::as_(below(span)));
            cx.write_object(number_value(picked))?;
        }
    }
    Ok(())
}

/// Builds the error for the invalid range of the numbers.
fn range_error(low: f64, high: f64) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.ParameterBindingValidationException",
        format!(
            "Cannot validate argument on parameter 'Maximum'. The minimum value {low} is greater than or equal to the maximum value {high}."
        ),
    )
    .with_id("ParameterArgumentValidationError")
    .with_category(ErrorCategory::InvalidArgument)
}

/// A type found by name, with generic arguments written as
/// `List[string]`.
pub(crate) fn resolve_type(cx: &mut dyn CallContext, text: &str) -> Option<TypeRef> {
    let trimmed = text.trim().trim_start_matches('[').trim_end_matches(']');
    let namespaces = vec!["System".to_owned()];
    if let Some(open) = trimmed.find('[')
        && trimmed.ends_with(']')
        && open > 0
    {
        let definition = &trimmed[..open];
        let inner = &trimmed[open + 1..trimmed.len() - 1];
        let mut arguments = Vec::new();
        for part in split_top_level(inner) {
            arguments.push(resolve_type(cx, &part)?);
        }
        return cx.types().resolve(definition, &arguments, &namespaces);
    }
    cx.types().resolve(trimmed, &[], &namespaces)
}

/// Splits the text at the top level separators.
fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut current = String::new();
    for character in text.chars() {
        match character {
            '[' => {
                depth += 1;
                current.push(character);
            }
            ']' => {
                depth -= 1;
                current.push(character);
            }
            ',' if depth == 0 => parts.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

/// An instance of an emulated type built from `arguments`, or `fallback`
/// when the session has no such type.
pub(crate) fn make_instance(
    cx: &mut dyn CallContext,
    type_name: &str,
    arguments: &[Value],
    fallback: Value,
) -> Value {
    match resolve_type(cx, type_name) {
        Some(ty) => ty.construct(arguments, cx).unwrap_or(fallback),
        None => fallback,
    }
}

/// Implements the New-Guid cmdlet.
fn new_guid_step(_state: &mut (), cx: &mut dyn CmdletContext, _args: &Args) -> Run {
    let text = uuid::Uuid::new_v4().to_string();
    let value = make_instance(
        cx,
        "System.Guid",
        &[Value::from(text.as_str())],
        Value::from(text),
    );
    cx.write_object(value)
}

/// Builds the error for the type that was not found.
fn type_not_found(name: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.PSArgumentException",
        format!(
            "Cannot find type [{name}]: verify that the assembly containing this type is loaded."
        ),
    )
    .with_id("TypeNotFound")
    .with_category(ErrorCategory::InvalidType)
}

/// Applies the properties to the target object.
fn apply_properties(
    cx: &mut dyn CmdletContext,
    target: &Value,
    properties: &PsHashtable,
) -> Result<(), RuntimeError> {
    for (key, stored) in properties.entries() {
        let name = cx.to_text(&key);
        match target {
            Value::Instance(instance) => {
                if !instance.set_property(&name, stored, cx)? {
                    return Err(RuntimeError::new(
                        "System.Management.Automation.RuntimeException",
                        format!(
                            "The member \"{name}\" was not found on the object of type \"{}\".",
                            target.type_name().unwrap_or_default()
                        ),
                    )
                    .with_id("InvalidOperation")
                    .with_category(ErrorCategory::InvalidOperation));
                }
            }
            Value::Object(object) => {
                object.set_member(PsMember::NoteProperty {
                    name,
                    value: stored,
                });
            }
            Value::Hashtable(table) => table.insert(Value::from(name), stored),
            _ => {}
        }
    }
    Ok(())
}

/// Implements the New-Object cmdlet.
fn new_object_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let properties = match args.value("Property") {
        Some(Value::Hashtable(table)) => Some(table),
        _ => None,
    };
    let arguments = args.items("ArgumentList");
    let created = if let Some(prog_id) = args.text(cx, "ComObject") {
        let ty = cx.types().resolve_prog_id(&prog_id);
        match ty {
            Some(ty) => ty.construct(&[], cx)?,
            None => {
                return Err(RuntimeError::new(
                    "System.Runtime.InteropServices.COMException",
                    format!("Retrieving the COM class factory for component with ProgID '{prog_id}' failed: the class is not available in Danaco Nurt."),
                )
                .with_id("NoCOMClassIdentified")
                .with_category(ErrorCategory::ObjectNotFound)
                .with_nurt_code(E_COM_UNSUPPORTED));
            }
        }
    } else {
        let name = args.text(cx, "TypeName").unwrap_or_default();
        let Some(ty) = resolve_type(cx, &name) else {
            return Err(type_not_found(&name));
        };
        ty.construct(&arguments, cx)?
    };
    if let Some(table) = properties {
        apply_properties(cx, &created, &table)?;
    }
    cx.write_object(created)
}

/// Implements the Read-Host cmdlet.
fn read_host_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let prompt = args.text(cx, "Prompt");
    let secure = args.flag("AsSecureString") || args.flag("MaskInput");
    let line = if secure {
        cx.host().read_line_secure(prompt.as_deref())
    } else {
        cx.host().read_line(prompt.as_deref())
    };
    match line {
        Some(text) => {
            if args.flag("AsSecureString") {
                cx.write_object(secure_string(&text))
            } else {
                cx.write_object(Value::from(text))
            }
        }
        None => Ok(()),
    }
}

/// Returns the name of the current culture.
fn culture_name(cx: &mut dyn CallContext) -> String {
    match cx.get_variable("PSCulture") {
        Some(value) if !value.is_null() => cx.to_text(&value),
        _ => "en-US".to_owned(),
    }
}

/// Builds the culture object of the name.
fn culture_object(cx: &mut dyn CallContext, name: &str) -> Value {
    let language = name.split('-').next().unwrap_or(name).to_owned();
    let fallback = custom_typed(
        &["System.Globalization.CultureInfo", "System.Object"],
        vec![
            ("Parent", Value::from(language.clone())),
            (
                "LCID",
                Value::Int32(if name == "en-US" { 1033 } else { 127 }),
            ),
            (
                "KeyboardLayoutId",
                Value::Int32(if name == "en-US" { 1033 } else { 127 }),
            ),
            ("Name", Value::from(name)),
            ("IetfLanguageTag", Value::from(name)),
            (
                "DisplayName",
                Value::from(if name == "en-US" {
                    "English (United States)"
                } else {
                    name
                }),
            ),
            (
                "NativeName",
                Value::from(if name == "en-US" {
                    "English (United States)"
                } else {
                    name
                }),
            ),
            (
                "EnglishName",
                Value::from(if name == "en-US" {
                    "English (United States)"
                } else {
                    name
                }),
            ),
            ("TwoLetterISOLanguageName", Value::from(language)),
            ("IsNeutralCulture", Value::Bool(false)),
        ],
    );
    make_instance(
        cx,
        "System.Globalization.CultureInfo",
        &[Value::from(name)],
        fallback,
    )
}

/// Implements the Get-Culture cmdlet.
fn get_culture_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let name = args.text(cx, "Name").unwrap_or_else(|| culture_name(cx));
    let value = culture_object(cx, &name);
    cx.write_object(value)
}

/// Returns the record of the host when it is available.
fn host_record(cx: &mut dyn CmdletContext) -> Result<Option<serde_json::Value>, RuntimeError> {
    if cx.system().is_none() {
        return Ok(None);
    }
    let result = run_nurt(cx, &Prog::new("host").text(), false)?;
    Ok(result.records.into_iter().next())
}

/// Implements the Get-Uptime cmdlet.
fn get_uptime_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let record = host_record(cx)?;
    let Some(record) = record else {
        return Err(RuntimeError::invalid_operation(
            "The Nurt engine is not available, so the uptime cannot be read.",
        ));
    };
    if args.flag("Since") {
        let boot = record
            .get("boot_time")
            .and_then(|v| v.as_str())
            .and_then(parse_iso)
            .map(|date| Value::DateTime(to_local(PsDateTime::new(date.ticks, DateTimeKind::Utc))));
        return cx.write_object(boot.unwrap_or(Value::Null));
    }
    let milliseconds = record.get("uptime").and_then(|v| v.as_f64()).unwrap_or(0.0);
    cx.write_object(seconds_span(milliseconds / 1000.0))
}

/// Implements the Get-Host cmdlet.
fn get_host_step(_state: &mut (), cx: &mut dyn CmdletContext, _args: &Args) -> Run {
    let name = cx.host().name().to_owned();
    let width = cx.host().width();
    let culture_text = culture_name(cx);
    let culture = culture_object(cx, &culture_text);
    let version = make_instance(
        cx,
        "System.Version",
        &[Value::from("7.5.0")],
        Value::from("7.5.0"),
    );
    let window = custom(vec![
        ("ForegroundColor", Value::from("-1")),
        ("BackgroundColor", Value::from("-1")),
        ("WindowTitle", Value::from("pwsh")),
        (
            "WindowSize",
            custom(vec![
                (
                    "Width",
                    Value::Int32(num_traits::AsPrimitive::<i32>::as_(width)),
                ),
                ("Height", Value::Int32(30)),
            ]),
        ),
        (
            "BufferSize",
            custom(vec![
                (
                    "Width",
                    Value::Int32(num_traits::AsPrimitive::<i32>::as_(width)),
                ),
                ("Height", Value::Int32(3000)),
            ]),
        ),
    ]);
    let ui = custom(vec![("RawUI", window)]);
    let id_text = uuid::Uuid::new_v4().to_string();
    let instance_id = make_instance(
        cx,
        "System.Guid",
        &[Value::from(id_text.as_str())],
        Value::from(id_text.as_str()),
    );
    let object = custom_typed(
        &[
            "System.Management.Automation.Internal.Host.InternalHost",
            "System.Management.Automation.PSHost",
            "System.Object",
        ],
        vec![
            ("Name", Value::from(name)),
            ("Version", version),
            ("InstanceId", instance_id),
            ("UI", ui),
            ("CurrentCulture", culture.clone()),
            ("CurrentUICulture", culture),
            ("PrivateData", Value::Null),
            ("DebuggerEnabled", Value::Bool(true)),
            ("IsRunspacePushed", Value::Bool(false)),
            ("Runspace", Value::Null),
        ],
    );
    cx.write_object(object)
}

/// Implements the Get-Error cmdlet.
fn get_error_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if let Some(input) = current_input(cx, args) {
        return cx.write_object(input);
    }
    let errors = match cx.get_variable("Error") {
        Some(value) => items_of(&value),
        None => Vec::new(),
    };
    let count = num_traits::AsPrimitive::<usize>::as_(args.int("Newest").unwrap_or(1).max(0));
    cx.write_enumerated(errors.into_iter().take(count).collect())
}

const TYPE_DATA_VARIABLE: &str = "__NurtTypeData";

/// Returns the table of the type data of the session.
fn type_data_table(cx: &mut dyn CmdletContext) -> PsHashtable {
    match cx.session().get_variable(TYPE_DATA_VARIABLE) {
        Some(Value::Hashtable(table)) => table,
        _ => PsHashtable::new(false),
    }
}

/// Implements the Get-TypeData cmdlet.
fn get_type_data_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let table = type_data_table(cx);
    let wanted = args.texts(cx, "TypeName");
    for (key, stored) in table.entries() {
        let name = cx.to_text(&key);
        if !wanted.is_empty()
            && !wanted
                .iter()
                .any(|pattern| crate::values::wildcard_match(pattern, &name))
        {
            continue;
        }
        let members = match &stored {
            Value::Hashtable(inner) => Value::Hashtable(inner.clone()),
            other => other.clone(),
        };
        cx.write_object(custom_typed(
            &[
                "System.Management.Automation.Runspaces.TypeData",
                "System.Object",
            ],
            vec![("TypeName", Value::from(name)), ("Members", members)],
        ))?;
    }
    Ok(())
}

/// Implements the Update-TypeData cmdlet.
fn update_type_data_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let name = args.text(cx, "TypeName").unwrap_or_default();
    let table = type_data_table(cx);
    let entry = match table.get_str(&name) {
        Some(Value::Hashtable(existing)) => existing,
        _ => PsHashtable::new(false),
    };
    if let Some(member) = args.text(cx, "MemberName") {
        let kind = args
            .text(cx, "MemberType")
            .unwrap_or_else(|| "NoteProperty".to_owned());
        let detail = custom(vec![
            ("MemberType", Value::from(kind)),
            ("Value", args.value("Value").unwrap_or(Value::Null)),
            (
                "SecondValue",
                args.value("SecondValue").unwrap_or(Value::Null),
            ),
        ]);
        entry.insert(Value::from(member), detail);
    }
    for key in [
        "DefaultDisplayPropertySet",
        "DefaultKeyPropertySet",
        "DefaultDisplayProperty",
    ] {
        if let Some(value) = args.value(key) {
            entry.insert(Value::from(key), value);
        }
    }
    table.insert(Value::from(name), Value::Hashtable(entry));
    cx.session().set_variable(
        TYPE_DATA_VARIABLE,
        Value::Hashtable(table),
        &plain_variable(),
    )
}

const KNOWN_FORMATS: &[&str] = &[
    "System.IO.FileInfo",
    "System.IO.DirectoryInfo",
    "System.Diagnostics.Process",
    "System.ServiceProcess.ServiceController",
    "System.Management.Automation.PSCustomObject",
    "Microsoft.PowerShell.Commands.MatchInfo",
    "Microsoft.PowerShell.Commands.GenericMeasureInfo",
    "Microsoft.PowerShell.Commands.GroupInfo",
    "Microsoft.PowerShell.Commands.FileHashInfo",
    "System.DateTime",
    "System.TimeSpan",
];

/// Implements the Get-FormatData cmdlet.
fn get_format_data_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let wanted = args.texts(cx, "TypeName");
    for name in KNOWN_FORMATS {
        if !wanted.is_empty()
            && !wanted
                .iter()
                .any(|pattern| crate::values::wildcard_match(pattern, name))
        {
            continue;
        }
        cx.write_object(custom_typed(
            &[
                "System.Management.Automation.ExtendedTypeDefinition",
                "System.Object",
            ],
            vec![
                ("TypeNames", Value::array(vec![Value::from(*name)])),
                ("FormatViewDefinition", Value::array(Vec::new())),
            ],
        ))?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
