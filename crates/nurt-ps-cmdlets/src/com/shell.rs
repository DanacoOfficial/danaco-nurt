// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::com::shell
// Responsibility:   The WScript.Shell object and its helpers: Exec, Environment, SpecialFolders, shortcuts.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `WScript.Shell` object.
//!
//! | Member | Realisation |
//! |---|---|
//! | `Run` | `run [argv] cwd: … [background: true]`; the exit code when the call waits, otherwise 0 |
//! | `Exec` | `run [argv] cwd: …` to its end; `StdOut`, `StdErr`, `ExitCode` and `Status` of the finished process |
//! | `RegRead`, `RegWrite`, `RegDelete` | `read`, `write` and `remove` on a `registry:/…` path |
//! | `ExpandEnvironmentStrings` | the environment of the session |
//! | `Environment("PROCESS"\|"USER"\|"SYSTEM")` | the session, `environment scope: user`, `environment scope: machine` |
//! | `SpecialFolders` | the folders computed from `USERPROFILE`, `APPDATA`, `PUBLIC`, `ProgramData` and `WINDIR` |
//! | `CreateShortcut` | an object that writes a `.url` file with `write`; a `.lnk` file needs the command `shortcut.create`, which the engine does not have yet |
//! | `Popup` | the message goes to the host; the result is the default button |
//! | `SendKeys`, `AppActivate`, `LogEvent`, `Quit` | `E_COM_UNSUPPORTED` |
//!
//! `Exec` runs the program to its end before it returns, because the gateway
//! has no streaming: the object that it returns has `Status` 1 (finished)
//! from the start, and `Terminate` does nothing.

use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{CallContext, HostStream, MemberInfo, RuntimeError, Value};
use parking_lot::Mutex;

use super::collection::Collection;
use super::paths::{
    bool_arg, extension_name, int_arg, path_text, required_text, text_arg, unsupported_member,
};
use super::stream::read_text;
use super::{Node, wrap};
use crate::admin::support::{Prog, record_text, records, run_on, split_command_line};

const PROG_ID: &str = "WScript.Shell";

/// The object of the class `WScript.Shell`.
#[derive(Debug)]
pub(crate) struct WshShell;

/// The text with `%NAME%` replaced by the variables of the session; an
/// unknown name stays as it is.
pub(crate) fn expand_environment(cx: &dyn CallContext, text: &str) -> String {
    let environment = cx.environment();
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        result.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match environment
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
                {
                    Some((_, value)) => result.push_str(value),
                    None => {
                        result.push('%');
                        result.push_str(name);
                        result.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                result.push('%');
                rest = after;
            }
        }
    }
    result.push_str(rest);
    result
}

/// Returns the value of the environment variable.
fn variable(cx: &dyn CallContext, name: &str) -> Option<String> {
    cx.environment()
        .into_iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

/// The folders of `SpecialFolders`, in the order of the documentation.
pub(crate) fn special_folders(cx: &dyn CallContext) -> Vec<(String, String)> {
    let profile = variable(cx, "USERPROFILE");
    let app_data = variable(cx, "APPDATA");
    let public = variable(cx, "PUBLIC");
    let program_data = variable(cx, "ProgramData");
    let windows = variable(cx, "WINDIR").or_else(|| variable(cx, "SystemRoot"));
    let join = |base: &Option<String>, tail: &str| -> Option<String> {
        base.as_ref().map(|root| format!("{root}\\{tail}"))
    };
    let start_menu = join(&app_data, "Microsoft\\Windows\\Start Menu");
    let all_start_menu = join(&program_data, "Microsoft\\Windows\\Start Menu");
    let under = |base: &Option<String>, tail: &str| -> Option<String> {
        base.as_ref().map(|root| format!("{root}\\{tail}"))
    };
    let entries: Vec<(&str, Option<String>)> = vec![
        ("AllUsersDesktop", join(&public, "Desktop")),
        ("AllUsersStartMenu", all_start_menu.clone()),
        ("AllUsersPrograms", under(&all_start_menu, "Programs")),
        (
            "AllUsersStartup",
            under(&all_start_menu, "Programs\\Startup"),
        ),
        ("Desktop", join(&profile, "Desktop")),
        ("Favorites", join(&profile, "Favorites")),
        ("Fonts", join(&windows, "Fonts")),
        ("MyDocuments", join(&profile, "Documents")),
        (
            "NetHood",
            join(&app_data, "Microsoft\\Windows\\Network Shortcuts"),
        ),
        (
            "PrintHood",
            join(&app_data, "Microsoft\\Windows\\Printer Shortcuts"),
        ),
        ("Programs", under(&start_menu, "Programs")),
        ("Recent", join(&app_data, "Microsoft\\Windows\\Recent")),
        ("SendTo", join(&app_data, "Microsoft\\Windows\\SendTo")),
        ("StartMenu", start_menu.clone()),
        ("Startup", under(&start_menu, "Programs\\Startup")),
        (
            "Templates",
            join(&app_data, "Microsoft\\Windows\\Templates"),
        ),
    ];
    entries
        .into_iter()
        .filter_map(|(name, path)| path.map(|value| (name.to_owned(), value)))
        .collect()
}

/// `HKCU\Software\X\Name` as `registry:/HKCU/Software/X/Name`; a name that
/// ends with a backslash is a key and `is_key` is true.
pub(crate) fn registry_path(name: &str) -> (String, bool) {
    let is_key = name.ends_with('\\');
    let segments: Vec<String> = name
        .split('\\')
        .filter(|segment| !segment.is_empty())
        .map(|segment| segment.replace('%', "%25").replace('/', "%2F"))
        .collect();
    (format!("registry:/{}", segments.join("/")), is_key)
}

/// Builds the registry error for the action and the name.
fn registry_error(action: &str, name: &str, inner: RuntimeError) -> RuntimeError {
    RuntimeError::new(
        "System.Runtime.InteropServices.COMException",
        format!("Unable to {action} registry key or value \"{name}\"."),
    )
    .with_id("RegistryAccess")
    .with_inner(inner)
}

/// The argument list of the program that `Run` starts: a document or another
/// file that is not a program is opened through `cmd.exe /c start`.
fn launch_argv(argv: Vec<String>) -> Vec<String> {
    let Some(first) = argv.first() else {
        return argv;
    };
    let extension = extension_name(first).to_ascii_lowercase();
    if matches!(extension.as_str(), "" | "exe" | "com" | "bat" | "cmd") {
        return argv;
    }
    let mut command = vec![
        "cmd.exe".to_owned(),
        "/c".to_owned(),
        "start".to_owned(),
        String::new(),
    ];
    command.extend(argv);
    command
}

/// Returns the literal list of the arguments.
fn argv_literal(argv: &[String]) -> String {
    let parts: Vec<String> = argv.iter().map(|part| nurt_string(part)).collect();
    format!("[{}]", parts.join(", "))
}

/// Runs the program and returns its output.
fn run_program(cx: &mut dyn CallContext, argv: &[String], background: bool) -> String {
    let mut program = Prog::new("run")
        .arg(&argv_literal(argv))
        .str("cwd", &path_text(&cx.location()));
    if background {
        program = program.bool("background", true);
    }
    program.build()
}

/// Converts the registry record to a value.
fn registry_value(record: &serde_json::Value) -> Value {
    let kind = record_text(record, &["type"]);
    let Some(found) = record.get("value").filter(|value| !value.is_null()) else {
        return Value::Null;
    };
    match kind.as_str() {
        "dword" | "qword" => match found.as_i64() {
            Some(number) => match i32::try_from(number) {
                Ok(small) if kind == "dword" => Value::Int32(small),
                _ => Value::Int64(number),
            },
            None => crate::admin::support::json_to_value(found),
        },
        _ => crate::admin::support::json_to_value(found),
    }
}

/// Reads the registry value with the name.
fn reg_read(cx: &mut dyn CallContext, name: &str) -> Result<Value, RuntimeError> {
    let (path, is_key) = registry_path(name);
    let path = if is_key {
        format!("{path}/(default)")
    } else {
        path
    };
    let program = Prog::new("read").pos(&path).build();
    let result = run_on(&*cx, "read", &program, false)
        .map_err(|error| registry_error("open", name, error))?;
    let record = records(&result)
        .first()
        .ok_or_else(|| registry_error("read", name, RuntimeError::runtime("no value")))?;
    Ok(registry_value(record))
}

/// Writes the registry value with the name.
fn reg_write(
    cx: &mut dyn CallContext,
    name: &str,
    value: &Value,
    kind: &str,
) -> Result<(), RuntimeError> {
    let (path, is_key) = registry_path(name);
    if is_key {
        let program = Prog::new("create")
            .pos(path.trim_end_matches('/'))
            .word("type", "directory")
            .build();
        run_on(&*cx, "create", &program, false)?;
        return Ok(());
    }
    let value_type = match kind.to_ascii_uppercase().as_str() {
        "" | "REG_SZ" => "string",
        "REG_EXPAND_SZ" => "expand_string",
        "REG_DWORD" => "dword",
        "REG_MULTI_SZ" => "multi_string",
        other => {
            return Err(unsupported_member(
                PROG_ID,
                "RegWrite",
                &format!("the type {other} is not supported"),
            ));
        }
    };
    let text = match value {
        Value::Bool(flag) => i32::from(*flag).to_string(),
        other => cx.to_text(other),
    };
    let program = Prog::new("write")
        .pos(&path)
        .pos(&text)
        .word("mode", "overwrite")
        .word("value_type", value_type)
        .build();
    run_on(&*cx, "write", &program, false).map_err(|error| registry_error("write", name, error))?;
    Ok(())
}

/// Deletes the registry value or key with the name.
fn reg_delete(cx: &mut dyn CallContext, name: &str) -> Result<(), RuntimeError> {
    let (path, _) = registry_path(name);
    let program = Prog::new("remove")
        .pos(&path)
        .word("on_missing", "error")
        .build();
    run_on(&*cx, "remove", &program, false)
        .map_err(|error| registry_error("delete", name, error))?;
    Ok(())
}

/// `Environment("PROCESS" | "USER" | "SYSTEM")`.
fn environment_collection(cx: &mut dyn CallContext, scope: &str) -> Result<Value, RuntimeError> {
    let pairs: Vec<(String, String)> = match scope.to_ascii_uppercase().as_str() {
        "" | "PROCESS" => cx.environment(),
        "USER" | "SYSTEM" => {
            let word = if scope.eq_ignore_ascii_case("USER") {
                "user"
            } else {
                "machine"
            };
            let program = Prog::new("environment").word("scope", word).build();
            let result = run_on(&*cx, "environment", &program, false)?;
            records(&result)
                .iter()
                .map(|record| {
                    (
                        record_text(record, &["name"]),
                        record_text(record, &["value"]),
                    )
                })
                .collect()
        }
        _ => Vec::new(),
    };
    let items: Vec<Value> = pairs
        .iter()
        .map(|(name, value)| Value::from(format!("{name}={value}")))
        .collect();
    let named: Vec<(String, Value)> = pairs
        .into_iter()
        .map(|(name, value)| (name, Value::from(value)))
        .collect();
    Ok(wrap(
        Collection::with_names("WshEnvironment", items, named).missing(Value::from("")),
    ))
}

/// Builds the collection of the special folders.
fn special_folders_collection(cx: &dyn CallContext) -> Value {
    let folders = special_folders(cx);
    let items: Vec<Value> = folders
        .iter()
        .map(|(_, path)| Value::from(path.as_str()))
        .collect();
    let named: Vec<(String, Value)> = folders
        .into_iter()
        .map(|(name, path)| (name, Value::from(path)))
        .collect();
    wrap(Collection::with_names("WshCollection", items, named))
}

impl Node for WshShell {
    /// Returns the class name of the shell object.
    fn class(&self) -> &'static str {
        PROG_ID
    }

    /// Returns the members of the shell object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("CurrentDirectory", "string CurrentDirectory {get;}"),
            MemberInfo::property("Environment", "IWshEnvironment Environment {get;}"),
            MemberInfo::property("SpecialFolders", "IWshCollection SpecialFolders {get;}"),
            MemberInfo::method("CreateShortcut", "IDispatch CreateShortcut (string)"),
            MemberInfo::method("Exec", "IWshExec Exec (string)"),
            MemberInfo::method(
                "ExpandEnvironmentStrings",
                "string ExpandEnvironmentStrings (string)",
            ),
            MemberInfo::method("Popup", "int Popup (string, Variant, Variant, Variant)"),
            MemberInfo::method("RegDelete", "void RegDelete (string)"),
            MemberInfo::method("RegRead", "Variant RegRead (string)"),
            MemberInfo::method("RegWrite", "void RegWrite (string, Variant, Variant)"),
            MemberInfo::method("Run", "int Run (string, Variant, Variant)"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        match name.to_ascii_lowercase().as_str() {
            "currentdirectory" => Ok(Some(Value::from(path_text(&cx.location())))),
            "environment" => environment_collection(cx, "PROCESS").map(Some),
            "specialfolders" => Ok(Some(special_folders_collection(&*cx))),
            _ => Ok(None),
        }
    }

    /// Sets the value of the property.
    fn set(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (value, cx);
        if name.eq_ignore_ascii_case("CurrentDirectory") {
            return Err(unsupported_member(
                PROG_ID,
                "CurrentDirectory",
                "the location belongs to the session; use Set-Location",
            ));
        }
        Ok(false)
    }

    /// Calls the method of the shell object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        match name.to_ascii_lowercase().as_str() {
            "run" => {
                let command = required_text(cx, args, 0, "Run")?;
                let wait = bool_arg(args, 2, false);
                let argv = launch_argv(split_command_line(&command));
                let program = run_program(cx, &argv, !wait);
                let result = run_on(&*cx, "run", &program, false)?;
                let code = if wait {
                    result.exit_code.unwrap_or(0)
                } else {
                    0
                };
                Ok(Some(Value::Int32(code)))
            }
            "exec" => {
                let command = required_text(cx, args, 0, "Exec")?;
                let argv = split_command_line(&command);
                let program = run_program(cx, &argv, false);
                let result = run_on(&*cx, "run", &program, false)?;
                Ok(Some(wrap(WshScriptExec {
                    exit_code: result.exit_code.unwrap_or(0),
                    stdout: result.stdout.unwrap_or_default(),
                    stderr: result.stderr.unwrap_or_default(),
                })))
            }
            "regread" => {
                let key = required_text(cx, args, 0, "RegRead")?;
                reg_read(cx, &key).map(Some)
            }
            "regwrite" => {
                let key = required_text(cx, args, 0, "RegWrite")?;
                let value = args.get(1).cloned().unwrap_or(Value::Null);
                let kind = text_arg(cx, args, 2).unwrap_or_default();
                reg_write(cx, &key, &value, &kind)?;
                Ok(Some(Value::AutomationNull))
            }
            "regdelete" => {
                let key = required_text(cx, args, 0, "RegDelete")?;
                reg_delete(cx, &key)?;
                Ok(Some(Value::AutomationNull))
            }
            "expandenvironmentstrings" => {
                let text = required_text(cx, args, 0, "ExpandEnvironmentStrings")?;
                Ok(Some(Value::from(expand_environment(&*cx, &text))))
            }
            "environment" => {
                let scope = text_arg(cx, args, 0).unwrap_or_default();
                environment_collection(cx, &scope).map(Some)
            }
            "specialfolders" => Ok(Some(special_folders_collection(&*cx))),
            "createshortcut" => {
                let path = required_text(cx, args, 0, "CreateShortcut")?;
                let full = path_text(&cx.resolve_path(&path));
                Ok(Some(wrap(Shortcut::new(full))))
            }
            "popup" => {
                let message = required_text(cx, args, 0, "Popup")?;
                let title =
                    text_arg(cx, args, 2).unwrap_or_else(|| "Windows Script Host".to_owned());
                let kind = int_arg(args, 3).unwrap_or(0);
                cx.host()
                    .write(HostStream::Output, &format!("{title}: {message}\n"));
                let button = match kind & 0x7 {
                    2 => 3,
                    3 | 4 => 6,
                    5 => 4,
                    _ => 1,
                };
                Ok(Some(Value::Int32(button)))
            }
            "sendkeys" => Err(unsupported_member(
                PROG_ID,
                "SendKeys",
                "keystrokes cannot be sent to a window",
            )),
            "appactivate" => Err(unsupported_member(
                PROG_ID,
                "AppActivate",
                "windows cannot be activated",
            )),
            "logevent" => Err(unsupported_member(
                PROG_ID,
                "LogEvent",
                "the event log of the application is not written",
            )),
            "quit" => Err(unsupported_member(
                PROG_ID,
                "Quit",
                "the host script is not ended",
            )),
            _ => Ok(None),
        }
    }

    /// Returns the text form of the object.
    fn text(&self) -> String {
        "System.__ComObject".to_owned()
    }
}

/// The result of `Exec`.
#[derive(Debug)]
struct WshScriptExec {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

impl Node for WshScriptExec {
    /// Returns the class name of the execution object.
    fn class(&self) -> &'static str {
        "WshScriptExec"
    }

    /// Returns the members of the execution object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("ExitCode", "int ExitCode {get;}"),
            MemberInfo::property("ProcessID", "int ProcessID {get;}"),
            MemberInfo::property("Status", "WshExecStatus Status {get;}"),
            MemberInfo::property("StdErr", "ITextStream StdErr {get;}"),
            MemberInfo::property("StdOut", "ITextStream StdOut {get;}"),
            MemberInfo::method("Terminate", "void Terminate ()"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        match name.to_ascii_lowercase().as_str() {
            "exitcode" => Ok(Some(Value::Int32(self.exit_code))),
            "status" => Ok(Some(Value::Int32(1))),
            "processid" => Ok(Some(Value::Int32(0))),
            "stdout" => Ok(Some(read_text(self.stdout.clone()))),
            "stderr" => Ok(Some(read_text(self.stderr.clone()))),
            "stdin" => Err(unsupported_member(
                PROG_ID,
                "Exec.StdIn",
                "the program has run to its end when Exec returns",
            )),
            _ => Ok(None),
        }
    }

    /// Calls the method of the execution object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (args, cx);
        if name.eq_ignore_ascii_case("Terminate") {
            return Ok(Some(Value::AutomationNull));
        }
        Ok(None)
    }
}

/// The state of a shortcut object.
#[derive(Clone, Debug, Default)]
struct ShortcutState {
    target: String,
    arguments: String,
    working_directory: String,
    description: String,
    icon_location: String,
    hotkey: String,
    window_style: i32,
}

/// The result of `CreateShortcut`.
#[derive(Debug)]
struct Shortcut {
    path: String,
    state: Mutex<ShortcutState>,
}

impl Shortcut {
    /// Creates the shortcut of the path.
    fn new(path: String) -> Self {
        Shortcut {
            path,
            state: Mutex::new(ShortcutState {
                window_style: 1,
                ..ShortcutState::default()
            }),
        }
    }

    /// Returns whether the shortcut is an internet shortcut.
    fn is_url(&self) -> bool {
        self.path.to_ascii_lowercase().ends_with(".url")
    }
}

impl Node for Shortcut {
    /// Returns the class name of the shortcut object.
    fn class(&self) -> &'static str {
        "WshShortcut"
    }

    /// Returns the members of the shortcut object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("Arguments", "string Arguments {get;set;}"),
            MemberInfo::property("Description", "string Description {get;set;}"),
            MemberInfo::property("FullName", "string FullName {get;}"),
            MemberInfo::property("Hotkey", "string Hotkey {get;set;}"),
            MemberInfo::property("IconLocation", "string IconLocation {get;set;}"),
            MemberInfo::property("TargetPath", "string TargetPath {get;set;}"),
            MemberInfo::property("WindowStyle", "int WindowStyle {get;set;}"),
            MemberInfo::property("WorkingDirectory", "string WorkingDirectory {get;set;}"),
            MemberInfo::method("Save", "void Save ()"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        let state = self.state.lock();
        let value = match name.to_ascii_lowercase().as_str() {
            "fullname" => Value::from(self.path.as_str()),
            "targetpath" => Value::from(state.target.as_str()),
            "arguments" => Value::from(state.arguments.as_str()),
            "workingdirectory" => Value::from(state.working_directory.as_str()),
            "description" => Value::from(state.description.as_str()),
            "iconlocation" => Value::from(state.icon_location.as_str()),
            "hotkey" => Value::from(state.hotkey.as_str()),
            "windowstyle" => Value::Int32(state.window_style),
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Sets the value of the property.
    fn set(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let text = cx.to_text(&value);
        let mut state = self.state.lock();
        match name.to_ascii_lowercase().as_str() {
            "targetpath" => state.target = text,
            "arguments" => state.arguments = text,
            "workingdirectory" => state.working_directory = text,
            "description" => state.description = text,
            "iconlocation" => state.icon_location = text,
            "hotkey" => state.hotkey = text,
            "windowstyle" => {
                state.window_style =
                    i32::try_from(int_arg(std::slice::from_ref(&value), 0).unwrap_or(1))
                        .unwrap_or(1);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Calls the method of the shortcut object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = args;
        if !name.eq_ignore_ascii_case("Save") {
            return Ok(None);
        }
        let state = self.state.lock().clone();
        if self.is_url() {
            let mut text = format!("[InternetShortcut]\r\nURL={}\r\n", state.target);
            if !state.icon_location.is_empty() {
                text.push_str(&format!("IconFile={}\r\n", state.icon_location));
            }
            let program = Prog::new("write")
                .pos(&self.path)
                .pos(&text)
                .word("mode", "overwrite")
                .build();
            run_on(&*cx, "write", &program, false)?;
        } else {
            let program = Prog::new("shortcut.create")
                .pos(&self.path)
                .str("target", &state.target)
                .str("arguments", &state.arguments)
                .str("working_directory", &state.working_directory)
                .str("description", &state.description)
                .str("icon", &state.icon_location)
                .int("window_style", i64::from(state.window_style))
                .build();
            run_on(&*cx, "shortcut.create", &program, false)?;
        }
        Ok(Some(Value::AutomationNull))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
