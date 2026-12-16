// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::corelib::location_and_help_cmdlets
// Responsibility:   Cmdlets of the core library for commands, help, locations and drives, and the registration of the core cmdlets.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Implements the Get-Command cmdlet.
pub(super) fn get_command(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let module = bound_text(cx, "Module");
    let mut kinds = Vec::new();
    for text in bound_texts(cx, "CommandType") {
        for part in text.split(',') {
            match part.trim().to_ascii_lowercase().as_str() {
                "alias" => kinds.push(CommandKind::Alias),
                "cmdlet" => kinds.push(CommandKind::Cmdlet),
                "function" => {
                    kinds.push(CommandKind::Function);
                    kinds.push(CommandKind::Filter);
                }
                "filter" => kinds.push(CommandKind::Filter),
                "externalscript" => kinds.push(CommandKind::ExternalScript),
                "application" => kinds.push(CommandKind::Application),
                "all" => {}
                _ => {}
            }
        }
    }
    let patterns = if names.is_empty() {
        vec!["*".to_owned()]
    } else {
        names.clone()
    };
    let mut found_any = false;
    for pattern in &patterns {
        let mut results = cx.session().find_commands(pattern, &kinds);
        if let Some(module) = &module {
            results.retain(|r| crate::operators::wildcard_match(module, &r.module, true));
        }
        if results.is_empty()
            && !pattern.contains('*')
            && !pattern.contains('?')
            && module.is_none()
        {
            let mut error = RuntimeError::new(
                "System.Management.Automation.CommandNotFoundException",
                format!("The term '{pattern}' is not recognized as a name of a cmdlet, function, script file, or executable program.\nCheck the spelling of the name, or if a path was included, verify that the path is correct and try again."),
            )
            .with_id("CommandNotFoundException")
            .with_category(ErrorCategory::ObjectNotFound);
            error.target = Some(Value::from(pattern.as_str()));
            cx.write_error(error)?;
            continue;
        }
        results.sort_by(|a, b| {
            crate::value::fold_case(&a.name).cmp(&crate::value::fold_case(&b.name))
        });
        for summary in results {
            found_any = true;
            cx.write_object(command_object(&summary))?;
        }
    }
    let _ = found_any;
    Ok(())
}

/// Implements the Get-Help cmdlet.
pub(super) fn get_help(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name").unwrap_or_default();
    let found = cx.session().find_commands(&name, &[]);
    let Some(summary) = found.into_iter().next() else {
        let error = RuntimeError::new(
            "System.Management.Automation.Help.HelpNotFoundException",
            format!("Get-Help could not find {name} in a help file in this session."),
        )
        .with_id("HelpNotFound")
        .with_category(ErrorCategory::ObjectNotFound);
        return cx.write_error(error);
    };
    let object = PsObject::custom();
    object.insert_type_name("HelpInfo");
    object.set_note("Name", Value::from(summary.name.as_str()));
    object.set_note("Category", Value::from(format!("{:?}", summary.kind)));
    object.set_note("Synopsis", Value::from(summary.definition.as_str()));
    object.set_note("ModuleName", Value::from(summary.module.as_str()));
    cx.write_object(Value::Object(Arc::new(object)))
}

// ---------------------------------------------------------------- locations and drives

/// Builds the object of the location.
pub(super) fn location_object(location: &PsLocation) -> Value {
    let object = PsObject::wrap(
        Value::from(location_text(location)),
        vec![
            "System.Management.Automation.PathInfo".to_owned(),
            "System.Object".to_owned(),
        ],
    );
    object.set_note("Path", Value::from(location_text(location)));
    object.set_note("Drive", Value::from(location.drive.as_str()));
    object.set_note(
        "Provider",
        Value::from(format!("Microsoft.PowerShell.Core\\{}", location.provider)),
    );
    object.set_note("ProviderPath", Value::from(location.path.as_str()));
    Value::Object(Arc::new(object))
}

/// Returns the text of the location.
pub(super) fn location_text(location: &PsLocation) -> String {
    if location.provider == "FileSystem" {
        location.path.clone()
    } else {
        format!("{}:{}", location.drive, location.path)
    }
}

/// Implements the Get-Location cmdlet.
pub(super) fn get_location(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    if flag(cx, "Stack") {
        let stack_name = bound_text(cx, "StackName");
        let items: Vec<PsLocation> = cx.session().location_stack(stack_name.as_deref()).clone();
        for location in items.iter().rev() {
            cx.write_object(location_object(location))?;
        }
        return Ok(());
    }
    let location = cx.session().location();
    cx.write_object(location_object(&location))
}

/// Resolves the text to a location.
pub(super) fn resolve_location(
    cx: &mut dyn CmdletContext,
    text: &str,
) -> Result<PsLocation, RuntimeError> {
    let path = CallContext::resolve_path(cx, text);
    let metadata = std::fs::metadata(&path);
    match metadata {
        Ok(meta) if meta.is_dir() => {
            let drive = cx.session().location().drive.clone();
            Ok(PsLocation {
                drive,
                provider: "FileSystem".to_owned(),
                path: path.to_string_lossy().into_owned(),
            })
        }
        Ok(_) => Err(RuntimeError::new(
            "System.Management.Automation.ItemNotFoundException",
            format!(
                "Cannot find path '{}' because it is not a directory.",
                path.display()
            ),
        )
        .with_id("PathNotFound")
        .with_category(ErrorCategory::ObjectNotFound)),
        Err(_) => {
            let mut error = RuntimeError::new(
                "System.Management.Automation.ItemNotFoundException",
                format!(
                    "Cannot find path '{}' because it does not exist.",
                    path.display()
                ),
            )
            .with_id("PathNotFound")
            .with_category(ErrorCategory::ObjectNotFound);
            error.target = Some(Value::from(path.to_string_lossy().into_owned()));
            Err(error)
        }
    }
}

/// Implements the Set-Location cmdlet.
pub(super) fn set_location(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let text = match bound_text(cx, "Path").or_else(|| bound_text(cx, "LiteralPath")) {
        Some(text) => text,
        None => cx
            .get_variable("HOME")
            .map(|v| cx.to_text(&v))
            .unwrap_or_default(),
    };
    let previous = cx.session().location();
    let target = if text == "-" {
        let stored = cx.session().location_stack(Some("-")).last().cloned();
        match stored {
            Some(location) => location,
            None => return Err(RuntimeError::runtime("There is no previous location.")),
        }
    } else {
        match resolve_location(cx, &text) {
            Ok(location) => location,
            Err(error) => return cx.write_error(error),
        }
    };
    {
        let stack = cx.session().location_stack(Some("-"));
        stack.clear();
        stack.push(previous);
    }
    cx.session().set_location(target.clone());
    if flag(cx, "PassThru") {
        cx.write_object(location_object(&target))?;
    }
    Ok(())
}

/// Implements the Push-Location cmdlet.
pub(super) fn push_location(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let stack_name = bound_text(cx, "StackName");
    let current = cx.session().location();
    if let Some(text) = bound_text(cx, "Path").or_else(|| bound_text(cx, "LiteralPath")) {
        let target = match resolve_location(cx, &text) {
            Ok(location) => location,
            Err(error) => return cx.write_error(error),
        };
        cx.session()
            .location_stack(stack_name.as_deref())
            .push(current);
        cx.session().set_location(target.clone());
        if flag(cx, "PassThru") {
            cx.write_object(location_object(&target))?;
        }
        return Ok(());
    }
    cx.session()
        .location_stack(stack_name.as_deref())
        .push(current);
    Ok(())
}

/// Implements the Pop-Location cmdlet.
pub(super) fn pop_location(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let stack_name = bound_text(cx, "StackName");
    let popped = cx.session().location_stack(stack_name.as_deref()).pop();
    match popped {
        Some(location) => {
            cx.session().set_location(location.clone());
            if flag(cx, "PassThru") {
                cx.write_object(location_object(&location))?;
            }
            Ok(())
        }
        None => {
            let error = RuntimeError::new(
                "System.InvalidOperationException",
                "Cannot find a provider with the name '' or the stack is empty.",
            )
            .with_id("StackEmpty")
            .with_category(ErrorCategory::InvalidOperation);
            cx.write_error(error)
        }
    }
}

/// Builds the object of the drive.
pub(super) fn drive_object(drive: &DriveInfo) -> Value {
    let object = PsObject::custom();
    object.insert_type_name("System.Management.Automation.PSDriveInfo");
    object.set_note("Name", Value::from(drive.name.as_str()));
    object.set_note("Used", Value::Null);
    object.set_note("Free", Value::Null);
    object.set_note(
        "Provider",
        Value::from(format!("Microsoft.PowerShell.Core\\{}", drive.provider)),
    );
    object.set_note("Root", Value::from(drive.root.as_str()));
    object.set_note("Description", Value::from(drive.description.as_str()));
    object.set_note("CurrentLocation", Value::from(""));
    Value::Object(Arc::new(object))
}

/// Implements the Get-PSDrive cmdlet.
pub(super) fn get_psdrive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let providers = bound_texts(cx, "PSProvider");
    for drive in cx.session().drives() {
        let by_name = names.is_empty()
            || names
                .iter()
                .any(|n| crate::operators::wildcard_match(n, &drive.name, true));
        let by_provider = providers.is_empty()
            || providers
                .iter()
                .any(|n| crate::operators::wildcard_match(n, &drive.provider, true));
        if by_name && by_provider {
            cx.write_object(drive_object(&drive))?;
        }
    }
    Ok(())
}

/// Implements the New-PSDrive cmdlet.
pub(super) fn new_psdrive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name").unwrap_or_default();
    let provider = bound_text(cx, "PSProvider").unwrap_or_else(|| "FileSystem".to_owned());
    let root = bound_text(cx, "Root").unwrap_or_default();
    let description = bound_text(cx, "Description").unwrap_or_default();
    let drive = DriveInfo {
        name,
        provider,
        root,
        description,
    };
    cx.session().add_drive(drive.clone())?;
    cx.write_object(drive_object(&drive))
}

/// Implements the Remove-PSDrive cmdlet.
pub(super) fn remove_psdrive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    for name in bound_texts(cx, "Name") {
        if !cx.session().remove_drive(&name) {
            let error = RuntimeError::new(
                "System.Management.Automation.DriveNotFoundException",
                format!("Cannot find drive. A drive with the name '{name}' does not exist."),
            )
            .with_id("DriveNotFound")
            .with_category(ErrorCategory::ObjectNotFound);
            cx.write_error(error)?;
        }
    }
    Ok(())
}

/// Silences the unused warning of the host stream import used by tests.
#[allow(
    dead_code,
    reason = "the function keeps the stream import that the tests use"
)]
/// Returns the output stream of the host.
pub(super) fn output_stream() -> HostStream {
    HostStream::Output
}

/// A hashtable literal helper used by the other cmdlet files.
pub(crate) fn table_of(pairs: Vec<(&str, Value)>) -> Value {
    let table = PsHashtable::new(true);
    for (key, value) in pairs {
        table.insert(Value::from(key), value);
    }
    Value::Hashtable(table)
}

/// Registers the cmdlets of the language core.
pub fn register_core(registry: &mut CommandRegistry, platform: Platform) {
    const CORE: &str = "Microsoft.PowerShell.Core";
    const UTILITY: &str = "Microsoft.PowerShell.Utility";
    const MANAGEMENT: &str = "Microsoft.PowerShell.Management";

    let mut foreach = info(
        "ForEach-Object",
        CORE,
        &["foreach", "%"],
        vec![
            p("Process", "object[]")
                .position(0)
                .sets(&["ScriptBlockSet"]),
            p("InputObject", "object").from_pipeline(),
            p("Begin", "object[]"),
            p("End", "object[]"),
            p("RemainingScripts", "object[]").remaining(),
            p("MemberName", "string")
                .position(0)
                .sets(&["PropertyAndMethodSet"]),
            p("ArgumentList", "object[]").aliases(&["Args"]),
            p("Parallel", "scriptblock").sets(&["ParallelParameterSet"]),
            p("ThrottleLimit", "int").sets(&["ParallelParameterSet"]),
            p("TimeoutSeconds", "int").sets(&["ParallelParameterSet"]),
            sw("AsJob").sets(&["ParallelParameterSet"]),
            sw("UseNewRunspace").sets(&["ParallelParameterSet"]),
        ],
        "Performs an operation on each item in a collection of input objects.",
    );
    foreach.default_parameter_set = Some("ScriptBlockSet");
    add(registry, platform, foreach, || {
        Box::new(ForEachObject {
            blocks: Vec::new(),
            parallel_items: Vec::new(),
        })
    });

    let mut where_params = vec![
        p("FilterScript", "object")
            .position(0)
            .sets(&["ScriptBlockSet"]),
        p("InputObject", "object").from_pipeline(),
        p("Property", "string").sets(&["EqualSet"]),
        p("Value", "object").position(1),
        sw("Not"),
    ];
    for (name, _) in COMPARISONS {
        where_params.push(sw(name));
    }
    let mut where_info = info(
        "Where-Object",
        CORE,
        &["where", "?"],
        where_params,
        "Selects objects from a collection based on their property values.",
    );
    where_info.default_parameter_set = Some("ScriptBlockSet");
    add(registry, platform, where_info, || {
        only_process(where_process)
    });

    add(
        registry,
        platform,
        info(
            "Write-Output",
            UTILITY,
            &["echo", "write"],
            vec![
                p("InputObject", "object[]")
                    .position(0)
                    .from_pipeline()
                    .remaining(),
                sw("NoEnumerate"),
            ],
            "Sends the specified objects to the next command in the pipeline.",
        ),
        || only_process(write_output),
    );
    add(
        registry,
        platform,
        info(
            "Write-Error",
            UTILITY,
            &[],
            vec![
                p("Message", "string").position(0).aliases(&["Msg"]),
                p("Exception", "object"),
                p("ErrorRecord", "object"),
                p("Category", "string"),
                p("ErrorId", "string"),
                p("TargetObject", "object"),
                p("RecommendedAction", "string"),
                p("CategoryActivity", "string"),
                p("CategoryReason", "string"),
                p("CategoryTargetName", "string"),
                p("CategoryTargetType", "string"),
            ],
            "Writes an object to the error stream.",
        ),
        || only_process(write_error_cmd),
    );
    for (name, handler, synopsis) in [
        (
            "Write-Warning",
            write_warning_cmd as Handler,
            "Writes a warning message.",
        ),
        (
            "Write-Verbose",
            write_verbose_cmd as Handler,
            "Writes text to the verbose message stream.",
        ),
        (
            "Write-Debug",
            write_debug_cmd as Handler,
            "Writes a debug message to the console.",
        ),
    ] {
        let declared = info(
            name,
            UTILITY,
            &[],
            vec![
                p("Message", "string")
                    .position(0)
                    .mandatory()
                    .from_pipeline()
                    .aliases(&["Msg"]),
            ],
            synopsis,
        );
        let make: fn() -> Box<dyn CmdletInstance> = match name {
            "Write-Warning" => || only_process(write_warning_cmd),
            "Write-Verbose" => || only_process(write_verbose_cmd),
            _ => || only_process(write_debug_cmd),
        };
        let _ = handler;
        add(registry, platform, declared, make);
    }
    add(
        registry,
        platform,
        info(
            "Write-Information",
            UTILITY,
            &[],
            vec![
                p("MessageData", "object")
                    .position(0)
                    .mandatory()
                    .aliases(&["Msg"]),
                p("Tags", "string[]").position(1),
            ],
            "Specifies how PowerShell handles information stream data for a command.",
        ),
        || only_process(write_information_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Write-Host",
            UTILITY,
            &[],
            vec![
                p("Object", "object")
                    .position(0)
                    .from_pipeline()
                    .remaining(),
                sw("NoNewline"),
                p("Separator", "object"),
                p("ForegroundColor", "string"),
                p("BackgroundColor", "string"),
            ],
            "Writes customized output to a host.",
        ),
        || only_process(write_host_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Write-Progress",
            UTILITY,
            &[],
            vec![
                p("Activity", "string").position(0).mandatory(),
                p("Status", "string").position(1),
                p("Id", "int").position(2),
                p("PercentComplete", "int"),
                p("SecondsRemaining", "int"),
                p("CurrentOperation", "string"),
                p("ParentId", "int"),
                sw("Completed"),
                p("SourceId", "int"),
            ],
            "Displays a progress bar within a PowerShell command window.",
        ),
        || only_process(write_progress_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Out-Null",
            CORE,
            &[],
            vec![p("InputObject", "object").from_pipeline()],
            "Hides the output instead of sending it down the pipeline or displaying it.",
        ),
        || only_process(out_null),
    );
    for name in ["Out-Default", "Out-Host"] {
        let declared = info(
            if name == "Out-Default" {
                "Out-Default"
            } else {
                "Out-Host"
            },
            CORE,
            &[],
            vec![
                p("InputObject", "object").from_pipeline(),
                sw("Paging"),
                sw("Transcript"),
            ],
            "Sends the output to the host.",
        );
        add(registry, platform, declared, || Box::new(OutDefault));
    }
    add(
        registry,
        platform,
        info(
            "Out-String",
            UTILITY,
            &[],
            vec![
                p("InputObject", "object").from_pipeline(),
                sw("Stream"),
                p("Width", "int"),
                sw("NoNewline"),
            ],
            "Outputs input objects as a string.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: out_string_finish,
            })
        },
    );
    let format_params = || {
        vec![
            p("Property", "object[]").position(0),
            p("InputObject", "object").from_pipeline(),
            sw("AutoSize"),
            sw("HideTableHeaders"),
            sw("Wrap"),
            p("GroupBy", "object"),
            p("View", "string"),
            sw("Force"),
            p("ShowError", "switch"),
            p("DisplayError", "switch"),
            p("Column", "int"),
            p("Depth", "int"),
            p("Expand", "string"),
        ]
    };
    add(
        registry,
        platform,
        info(
            "Format-Table",
            UTILITY,
            &["ft"],
            format_params(),
            "Formats the output as a table.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: format_table_finish,
            })
        },
    );
    add(
        registry,
        platform,
        info(
            "Format-List",
            UTILITY,
            &["fl"],
            format_params(),
            "Formats the output as a list of properties.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: format_list_finish,
            })
        },
    );
    add(
        registry,
        platform,
        info(
            "Format-Wide",
            UTILITY,
            &["fw"],
            format_params(),
            "Formats objects as a wide table.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: format_wide_finish,
            })
        },
    );
    add(
        registry,
        platform,
        info(
            "Format-Custom",
            UTILITY,
            &["fc"],
            format_params(),
            "Uses a customized view to format the output.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: format_list_finish,
            })
        },
    );
    add(
        registry,
        platform,
        info(
            "Invoke-Expression",
            UTILITY,
            &["iex"],
            vec![
                p("Command", "string")
                    .position(0)
                    .mandatory()
                    .from_pipeline(),
            ],
            "Runs commands or expressions on the local computer.",
        ),
        || only_process(invoke_expression),
    );
    add(
        registry,
        platform,
        info(
            "Invoke-Command",
            CORE,
            &["icm"],
            vec![
                p("ScriptBlock", "scriptblock").position(0).mandatory(),
                p("ArgumentList", "object[]").aliases(&["Args"]),
                p("InputObject", "object").from_pipeline(),
                sw("NoNewScope"),
                p("ComputerName", "string[]"),
                p("Session", "object[]"),
                p("HostName", "string[]"),
            ],
            "Runs commands on local and remote computers.",
        ),
        || only_process(invoke_command),
    );
    add(
        registry,
        platform,
        info(
            "Set-StrictMode",
            CORE,
            &[],
            vec![
                p("Version", "string").mandatory().sets(&["Version"]),
                sw("Off").mandatory().sets(&["Off"]),
            ],
            "Establishes and enforces coding rules in expressions, scripts, and script blocks.",
        ),
        || only_process(set_strict_mode),
    );
    let variable_name = |mandatory: bool| {
        let spec = p("Name", "string[]")
            .position(0)
            .from_pipeline_by_name_flag();
        if mandatory { spec.mandatory() } else { spec }
    };
    add(
        registry,
        platform,
        info(
            "Get-Variable",
            UTILITY,
            &["gv"],
            vec![
                p("Name", "string[]").position(0),
                sw("ValueOnly"),
                p("Include", "string[]"),
                p("Exclude", "string[]"),
                p("Scope", "string"),
            ],
            "Gets the variables in the current console.",
        ),
        || only_process(get_variable),
    );
    let setter_params = || {
        vec![
            p("Name", "string[]")
                .position(0)
                .mandatory()
                .from_property(),
            p("Value", "object").position(1).from_pipeline(),
            p("Option", "string[]"),
            p("Description", "string"),
            p("Scope", "string"),
            sw("PassThru"),
            sw("Force"),
            p("Visibility", "string"),
        ]
    };
    add(
        registry,
        platform,
        info(
            "Set-Variable",
            UTILITY,
            &["set", "sv"],
            setter_params(),
            "Sets the value of a variable.",
        ),
        || only_process(set_variable_cmd),
    );
    add(
        registry,
        platform,
        info(
            "New-Variable",
            UTILITY,
            &["nv"],
            setter_params(),
            "Creates a new variable.",
        ),
        || only_process(new_variable_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Remove-Variable",
            UTILITY,
            &["rv"],
            vec![
                variable_name(true),
                p("Include", "string[]"),
                p("Exclude", "string[]"),
                sw("Force"),
                p("Scope", "string"),
            ],
            "Deletes a variable and its value.",
        ),
        || only_process(remove_variable_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Clear-Variable",
            UTILITY,
            &["clv"],
            vec![
                variable_name(true),
                p("Include", "string[]"),
                p("Exclude", "string[]"),
                sw("Force"),
                sw("PassThru"),
                p("Scope", "string"),
            ],
            "Deletes the value of a variable.",
        ),
        || only_process(clear_variable_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Get-Alias",
            UTILITY,
            &["gal"],
            vec![
                p("Name", "string[]").position(0),
                p("Exclude", "string[]"),
                p("Scope", "string"),
                p("Definition", "string[]"),
            ],
            "Gets the aliases for the current session.",
        ),
        || only_process(get_alias),
    );
    let alias_params = || {
        vec![
            p("Name", "string").position(0).mandatory(),
            p("Value", "string").position(1).mandatory(),
            p("Description", "string"),
            p("Option", "string[]"),
            sw("PassThru"),
            p("Scope", "string"),
            sw("Force"),
        ]
    };
    add(
        registry,
        platform,
        info(
            "Set-Alias",
            UTILITY,
            &["sal"],
            alias_params(),
            "Creates or changes an alias for a cmdlet or other command in the current PowerShell session.",
        ),
        || only_process(set_alias),
    );
    add(
        registry,
        platform,
        info(
            "New-Alias",
            UTILITY,
            &["nal"],
            alias_params(),
            "Creates a new alias.",
        ),
        || only_process(new_alias),
    );
    add(
        registry,
        platform,
        info(
            "Get-Command",
            CORE,
            &["gcm"],
            vec![
                p("Name", "string[]")
                    .position(0)
                    .from_pipeline()
                    .from_property(),
                p("CommandType", "string[]"),
                p("Module", "string[]"),
                sw("All"),
                sw("Syntax"),
                p("ArgumentList", "object[]"),
                sw("ListImported"),
                p("TotalCount", "int"),
                sw("ShowCommandInfo"),
            ],
            "Gets all commands.",
        ),
        || only_process(get_command),
    );
    add(
        registry,
        platform,
        info(
            "Get-Help",
            CORE,
            &["help", "man"],
            vec![
                p("Name", "string").position(0),
                sw("Full"),
                sw("Examples"),
                sw("Detailed"),
                sw("Online"),
                p("Category", "string[]"),
                p("Parameter", "string"),
            ],
            "Displays information about PowerShell commands and concepts.",
        ),
        || only_process(get_help),
    );
    add(
        registry,
        platform,
        info(
            "Get-Location",
            MANAGEMENT,
            &["gl", "pwd"],
            vec![
                sw("Stack"),
                p("StackName", "string[]"),
                p("PSProvider", "string[]"),
                p("PSDrive", "string[]"),
            ],
            "Gets information about the current working location or a location stack.",
        ),
        || only_process(get_location),
    );
    add(
        registry,
        platform,
        info(
            "Set-Location",
            MANAGEMENT,
            &["sl", "cd", "chdir"],
            vec![
                p("Path", "string")
                    .position(0)
                    .from_pipeline()
                    .from_property(),
                p("LiteralPath", "string").aliases(&["PSPath", "LP"]),
                sw("PassThru"),
                p("StackName", "string"),
            ],
            "Sets the current working location to a specified location.",
        ),
        || only_process(set_location),
    );
    add(
        registry,
        platform,
        info(
            "Push-Location",
            MANAGEMENT,
            &["pushd"],
            vec![
                p("Path", "string")
                    .position(0)
                    .from_pipeline()
                    .from_property(),
                p("LiteralPath", "string").aliases(&["PSPath", "LP"]),
                sw("PassThru"),
                p("StackName", "string"),
            ],
            "Adds the current location to the top of a location stack.",
        ),
        || only_process(push_location),
    );
    add(
        registry,
        platform,
        info(
            "Pop-Location",
            MANAGEMENT,
            &["popd"],
            vec![sw("PassThru"), p("StackName", "string")],
            "Changes your location to the location that was most recently pushed onto the stack.",
        ),
        || only_process(pop_location),
    );
    add(
        registry,
        platform,
        info(
            "Get-PSDrive",
            MANAGEMENT,
            &["gdr"],
            vec![
                p("Name", "string[]").position(0),
                p("PSProvider", "string[]"),
                p("Scope", "string"),
            ],
            "Gets drives in the current session.",
        ),
        || only_process(get_psdrive),
    );
    add(
        registry,
        platform,
        info(
            "New-PSDrive",
            MANAGEMENT,
            &["mount", "ndr"],
            vec![
                p("Name", "string").position(0).mandatory(),
                p("PSProvider", "string").position(1),
                p("Root", "string").position(2),
                p("Description", "string"),
                p("Scope", "string"),
                sw("Persist"),
            ],
            "Creates temporary and persistent mapped network drives.",
        ),
        || only_process(new_psdrive),
    );
    add(
        registry,
        platform,
        info(
            "Remove-PSDrive",
            MANAGEMENT,
            &["rdr"],
            vec![
                p("Name", "string[]").position(0).mandatory(),
                p("PSProvider", "string[]"),
                p("Scope", "string"),
                sw("Force"),
            ],
            "Removes temporary PowerShell drives and disconnects mapped network drives.",
        ),
        || only_process(remove_psdrive),
    );
    crate::core_more::register_more(registry, platform);
    crate::dsc::register(registry, platform);
}

pub(super) trait FromPipelineByName {
    fn from_pipeline_by_name_flag(self) -> Self;
}

impl FromPipelineByName for ParameterSpec {
    /// Marks the parameter as taking the value from the pipeline by property name.
    fn from_pipeline_by_name_flag(self) -> Self {
        self.from_property()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
