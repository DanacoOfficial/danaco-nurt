// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::sys
// Responsibility:   System.Environment, System.Console, System.GC and System.OperatingSystem.
// Dependencies:     nurt-ps-runtime, sysinfo, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Environment`, `System.Console`, `System.GC` and
//! `System.OperatingSystem`.
//!
//! Environment variables and the working directory come from the session
//! through [`CallContext`]. `[Environment]::CurrentDirectory` cannot be
//! assigned: the runtime interface has no setter for it.

use std::io::Write as _;

use nurt_ps_runtime::context::{CallContext, HostStream, Platform};
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{PsHashtable, Value, arg};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, defs, make};
use crate::enums::{CONSOLE_COLOR, ENV_TARGET, SPECIAL_FOLDER};
use crate::string::composite_format;
use crate::util::{enum_arg, enum_value, no_overload, string_array, text_arg, to_i64};

/// The line terminator of the platform.
pub(crate) fn newline(cx: &dyn CallContext) -> &'static str {
    if cx.platform() == Platform::Windows {
        "\r\n"
    } else {
        "\n"
    }
}

/// Returns the home directory of the user.
fn home(cx: &dyn CallContext) -> String {
    let key = if cx.platform() == Platform::Windows {
        "USERPROFILE"
    } else {
        "HOME"
    };
    cx.env_var(key).unwrap_or_default()
}

/// Joins the base path and the tail.
fn join(base: &str, tail: &str) -> String {
    if base.is_empty() {
        return String::new();
    }
    let sep = if base.contains('\\') && !base.contains('/') {
        '\\'
    } else {
        '/'
    };
    format!("{}{sep}{}", base.trim_end_matches(['/', '\\']), tail)
}

/// `Environment.GetFolderPath`.
fn special_folder(cx: &dyn CallContext, number: i128) -> String {
    let windows = cx.platform() == Platform::Windows;
    let home = home(cx);
    let name = SPECIAL_FOLDER
        .iter()
        .find(|(_, n)| *n == number)
        .map_or("", |(n, _)| *n);
    if windows {
        let var = |k: &str| cx.env_var(k).unwrap_or_default();
        return match name {
            "ApplicationData" => var("APPDATA"),
            "LocalApplicationData" => var("LOCALAPPDATA"),
            "CommonApplicationData" => var("ProgramData"),
            "UserProfile" => home,
            "ProgramFiles" => var("ProgramFiles"),
            "ProgramFilesX86" => var("ProgramFiles(x86)"),
            "CommonProgramFiles" => var("CommonProgramFiles"),
            "CommonProgramFilesX86" => var("CommonProgramFiles(x86)"),
            "Windows" => var("SystemRoot"),
            "System" | "SystemX86" => join(&var("SystemRoot"), "System32"),
            "Desktop" | "DesktopDirectory" => join(&home, "Desktop"),
            "MyDocuments" | "Personal" => join(&home, "Documents"),
            "MyMusic" => join(&home, "Music"),
            "MyPictures" => join(&home, "Pictures"),
            "MyVideos" => join(&home, "Videos"),
            "Favorites" => join(&home, "Favorites"),
            "Templates" => join(&var("APPDATA"), "Microsoft\\Windows\\Templates"),
            "StartMenu" => join(&var("APPDATA"), "Microsoft\\Windows\\Start Menu"),
            "Programs" => join(&var("APPDATA"), "Microsoft\\Windows\\Start Menu\\Programs"),
            "Startup" => join(
                &var("APPDATA"),
                "Microsoft\\Windows\\Start Menu\\Programs\\Startup",
            ),
            "Recent" => join(&var("APPDATA"), "Microsoft\\Windows\\Recent"),
            "SendTo" => join(&var("APPDATA"), "Microsoft\\Windows\\SendTo"),
            "InternetCache" => join(&var("LOCALAPPDATA"), "Microsoft\\Windows\\INetCache"),
            "Cookies" => join(&var("LOCALAPPDATA"), "Microsoft\\Windows\\INetCookies"),
            "History" => join(&var("LOCALAPPDATA"), "Microsoft\\Windows\\History"),
            "Fonts" => join(&var("SystemRoot"), "Fonts"),
            _ => String::new(),
        };
    }
    let config = cx
        .env_var("XDG_CONFIG_HOME")
        .unwrap_or_else(|| join(&home, ".config"));
    let data = cx
        .env_var("XDG_DATA_HOME")
        .unwrap_or_else(|| join(&home, ".local/share"));
    match name {
        "ApplicationData" => config,
        "LocalApplicationData" => data,
        "CommonApplicationData" => "/usr/share".to_owned(),
        "UserProfile" | "MyDocuments" | "Personal" | "MyMusic" | "MyPictures" | "MyVideos" => {
            match name {
                "MyMusic" => join(&home, "Music"),
                "MyPictures" => join(&home, "Pictures"),
                "MyVideos" => join(&home, "Videos"),
                _ => home,
            }
        }
        "Desktop" | "DesktopDirectory" => join(&home, "Desktop"),
        "Templates" => join(&home, "Templates"),
        "InternetCache" => join(&home, ".cache"),
        "Fonts" => join(&data, "fonts"),
        "ProgramFiles"
        | "ProgramFilesX86"
        | "System"
        | "SystemX86"
        | "Windows"
        | "CommonProgramFiles"
        | "CommonProgramFilesX86" => String::new(),
        _ => String::new(),
    }
}

/// Expands the environment variables in the text.
fn expand_variables(cx: &dyn CallContext, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match cx.env_var(name) {
                    Some(value) if !name.is_empty() => {
                        out.push_str(&value);
                        rest = &after[end + 1..];
                    }
                    _ => {
                        out.push('%');
                        rest = after;
                    }
                }
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The roots of the logical drives.
pub(crate) fn logical_drives(cx: &dyn CallContext) -> Vec<String> {
    if cx.platform() == Platform::Windows {
        ('A'..='Z')
            .map(|c| format!("{c}:\\"))
            .filter(|d| std::path::Path::new(d).exists())
            .collect()
    } else {
        vec!["/".to_owned()]
    }
}

/// The name of the machine, for `Environment.MachineName` and `Dns.GetHostName`.
pub(crate) fn machine_name(cx: &dyn CallContext) -> String {
    if let Some(name) = cx.env_var("COMPUTERNAME") {
        return name;
    }
    if let Ok(name) = sysinfo::System::host_name() {
        return name;
    }
    cx.env_var("HOSTNAME").unwrap_or_default()
}

/// Returns the name of the current user.
fn user_name(cx: &dyn CallContext) -> String {
    cx.env_var("USERNAME")
        .or_else(|| cx.env_var("USER"))
        .or_else(|| cx.env_var("LOGNAME"))
        .unwrap_or_default()
}

/// Returns the name and the version of the operating system.
fn os_version_parts(cx: &dyn CallContext) -> (String, String) {
    match cx.platform() {
        Platform::Windows => {
            let version = sysinfo::System::kernel_version().unwrap_or_else(|_| "10.0.0".to_owned());
            (
                format!("{version}.0"),
                format!("Microsoft Windows NT {version}.0"),
            )
        }
        Platform::Linux | Platform::MacOs => {
            let kernel = sysinfo::System::kernel_version().unwrap_or_else(|_| "0.0.0".to_owned());
            let numeric: String = kernel
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            let numeric = numeric.trim_end_matches('.').to_owned();
            let parts: Vec<&str> = numeric.split('.').collect();
            let four = match parts.as_slice() {
                [] => String::new(),
                [a] => format!("{a}.0.0.0"),
                [a, b] => format!("{a}.{b}.0.0"),
                [a, b, c] => format!("{a}.{b}.{c}.0"),
                [a, b, c, d, ..] => format!("{a}.{b}.{c}.{d}"),
            };
            (four.clone(), format!("Unix {four}"))
        }
    }
}

struct OsData {
    version: String,
    text: String,
    platform: i128,
}

/// Returns the environment variable target given in the arguments at the index.
fn target_of(args: &[Value], index: usize) -> i128 {
    args.get(index)
        .and_then(|v| enum_arg(v, ENV_TARGET))
        .unwrap_or(0)
}

/// `System.Environment`.
pub(crate) struct EnvironmentModule;

impl Module for EnvironmentModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let value = match name {
            "newline" => Value::string(newline(cx)),
            "machinename" => Value::string(machine_name(cx)),
            "username" => Value::string(user_name(cx)),
            "userdomainname" => {
                Value::string(cx.env_var("USERDOMAIN").unwrap_or_else(|| machine_name(cx)))
            }
            "userinteractive" => Value::Bool(cx.host().is_interactive()),
            "osversion" => {
                let (version, text) = os_version_parts(cx);
                // The platform of .NET on macOS is `Unix`, as on Linux; `MacOSX`
                // (6) is a value of Silverlight that PowerShell 7 never returns.
                let platform = match cx.platform() {
                    Platform::Windows => 2,
                    Platform::Linux | Platform::MacOs => 4,
                };
                make(
                    "System.OperatingSystem",
                    OsData {
                        version,
                        text,
                        platform,
                    },
                )?
            }
            "processorcount" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
            )),
            "is64bitoperatingsystem" | "is64bitprocess" => {
                Value::Bool(cfg!(target_pointer_width = "64"))
            }
            "currentdirectory" => {
                Value::string(cx.process_directory().to_string_lossy().into_owned())
            }
            "tickcount64" => Value::Int64(
                num_traits::AsPrimitive::<i64>::as_(sysinfo::System::uptime().unwrap_or(0)) * 1000,
            ),
            "tickcount" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                num_traits::AsPrimitive::<i64>::as_(sysinfo::System::uptime().unwrap_or(0)) * 1000,
            )),
            "processid" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(std::process::id())),
            "currentmanagedthreadid" => Value::Int32(1),
            "systempagesize" => Value::Int32(4096),
            "hasshutdownstarted" => Value::Bool(false),
            "version" => crate::ident::version_value_of(9, 0, 0)?,
            "systemdirectory" => Value::string(special_folder(cx, 37)),
            "processpath" => Value::string(
                std::env::current_exe()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
            "stacktrace" => Value::string(""),
            "exitcode" => Value::Int32(0),
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Sets the static member with the name to the value.
    fn static_set(
        &self,
        _ty: &BclType,
        name: &str,
        _value: Value,
        _cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        match name {
            "currentdirectory" => Err(RuntimeError::new(
                "System.NotSupportedException",
                "Setting [Environment]::CurrentDirectory is not supported in Danaco Nurt; use Set-Location.",
            )),
            "exitcode" => Ok(true),
            _ => Ok(false),
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("getenvironmentvariable", 1 | 2) => {
                let key = text_arg(cx, &arg(args, 0));
                if args.len() == 2 && target_of(args, 1) != 0 {
                    return Ok(Some(Value::Null));
                }
                Ok(Some(match cx.env_var(&key) {
                    Some(v) => Value::string(v),
                    None => Value::Null,
                }))
            }
            ("getenvironmentvariables", 0 | 1) => {
                let table = PsHashtable::new(false);
                for (k, v) in cx.environment() {
                    table.insert(Value::string(k), Value::string(v));
                }
                Ok(Some(Value::Hashtable(table)))
            }
            ("setenvironmentvariable", 2 | 3) => {
                let key = text_arg(cx, &arg(args, 0));
                if key.is_empty() || key.contains('=') {
                    return Err(RuntimeError::argument(
                        "Environment variable name cannot contain equal character. (Parameter 'variable')",
                    ));
                }
                if target_of(args, 2) != 0 {
                    return Ok(Some(Value::AutomationNull));
                }
                let value = match arg(args, 1) {
                    Value::Null | Value::AutomationNull => None,
                    other => {
                        let text = text_arg(cx, &other);
                        if text.is_empty() { None } else { Some(text) }
                    }
                };
                cx.set_env_var(&key, value);
                Ok(Some(Value::AutomationNull))
            }
            ("expandenvironmentvariables", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                Ok(Some(Value::string(expand_variables(cx, &text))))
            }
            ("getfolderpath", 1 | 2) => {
                let number = enum_arg(&arg(args, 0), SPECIAL_FOLDER)
                    .ok_or_else(|| crate::util::arg_range("folder"))?;
                Ok(Some(Value::string(special_folder(cx, number))))
            }
            ("getcommandlineargs", 0) => {
                let items: Vec<String> = std::env::args().collect();
                Ok(Some(string_array(cx, &items)))
            }
            ("getlogicaldrives", 0) => {
                let drives = logical_drives(cx);
                Ok(Some(string_array(cx, &drives)))
            }
            ("exit", 1) => {
                let code = num_traits::AsPrimitive::<i32>::as_(to_i64(cx, &arg(args, 0))?);
                std::io::stdout().flush().ok();
                std::io::stderr().flush().ok();
                std::process::exit(code)
            }
            ("failfast", 1 | 2) => {
                std::io::stdout().flush().ok();
                std::process::exit(134)
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("CommandLine", "string CommandLine {get;}"),
                ("CurrentDirectory", "string CurrentDirectory {get;set;}"),
                (
                    "CurrentManagedThreadId",
                    "int CurrentManagedThreadId {get;}",
                ),
                ("ExitCode", "int ExitCode {get;set;}"),
                (
                    "Is64BitOperatingSystem",
                    "bool Is64BitOperatingSystem {get;}",
                ),
                ("Is64BitProcess", "bool Is64BitProcess {get;}"),
                ("MachineName", "string MachineName {get;}"),
                ("NewLine", "string NewLine {get;}"),
                ("OSVersion", "System.OperatingSystem OSVersion {get;}"),
                ("ProcessId", "int ProcessId {get;}"),
                ("ProcessorCount", "int ProcessorCount {get;}"),
                ("SystemDirectory", "string SystemDirectory {get;}"),
                ("SystemPageSize", "int SystemPageSize {get;}"),
                ("TickCount", "int TickCount {get;}"),
                ("TickCount64", "long TickCount64 {get;}"),
                ("UserDomainName", "string UserDomainName {get;}"),
                ("UserInteractive", "bool UserInteractive {get;}"),
                ("UserName", "string UserName {get;}"),
                ("Version", "version Version {get;}"),
                (
                    "ExpandEnvironmentVariables",
                    "string ExpandEnvironmentVariables(string name)",
                ),
                ("Exit", "void Exit(int exitCode)"),
                ("FailFast", "void FailFast(string message)"),
                ("GetCommandLineArgs", "string[] GetCommandLineArgs()"),
                (
                    "GetEnvironmentVariable",
                    "string GetEnvironmentVariable(string variable), string GetEnvironmentVariable(string variable, System.EnvironmentVariableTarget target)",
                ),
                (
                    "GetEnvironmentVariables",
                    "System.Collections.IDictionary GetEnvironmentVariables()",
                ),
                (
                    "GetFolderPath",
                    "string GetFolderPath(System.Environment+SpecialFolder folder), string GetFolderPath(System.Environment+SpecialFolder folder, System.Environment+SpecialFolderOption option)",
                ),
                ("GetLogicalDrives", "string[] GetLogicalDrives()"),
                (
                    "SetEnvironmentVariable",
                    "void SetEnvironmentVariable(string variable, string value), void SetEnvironmentVariable(string variable, string value, System.EnvironmentVariableTarget target)",
                ),
            ],
            true,
        )
    }
}

/// `System.OperatingSystem`.
pub(crate) struct OperatingSystemModule;

impl Module for OperatingSystemModule {
    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(os) = obj.data::<OsData>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "platform" => enum_value("System.PlatformID", os.platform),
            "version" => {
                let parts: Vec<i32> = os
                    .version
                    .split('.')
                    .map(|p| p.parse::<i32>().unwrap_or(0))
                    .collect();
                crate::ident::version_value_parts(&parts)?
            }
            "versionstring" => Value::string(os.text.as_str()),
            "servicepack" => Value::string(""),
            _ => return Ok(None),
        }))
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<OsData>()
            .map(|o| o.text.clone())
            .unwrap_or_default()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Platform", "System.PlatformID Platform {get;}"),
                ("ServicePack", "string ServicePack {get;}"),
                ("Version", "version Version {get;}"),
                ("VersionString", "string VersionString {get;}"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

static FOREGROUND: Mutex<i128> = Mutex::new(7);
static BACKGROUND: Mutex<i128> = Mutex::new(0);
static TITLE: Mutex<String> = Mutex::new(String::new());

/// Returns the console color given by the value.
fn color_arg(value: &Value) -> Result<i128, RuntimeError> {
    enum_arg(value, CONSOLE_COLOR)
        .ok_or_else(|| RuntimeError::argument("The ConsoleColor enumeration value is not valid."))
}

/// Returns the text that the console writes for the arguments.
pub(crate) fn console_text(
    cx: &mut dyn CallContext,
    args: &[Value],
) -> Result<String, RuntimeError> {
    match args {
        [] => Ok(String::new()),
        [one] => Ok(match one {
            Value::Null | Value::AutomationNull => String::new(),
            Value::Array(array)
                if array
                    .element_type
                    .as_ref()
                    .is_some_and(|t| t.full_name() == "System.Char") =>
            {
                let units: Vec<u16> = array
                    .to_vec()
                    .iter()
                    .filter_map(|v| match v {
                        Value::Char(c) => Some(*c),
                        _ => None,
                    })
                    .collect();
                String::from_utf16_lossy(&units)
            }
            other => text_arg(cx, other),
        }),
        [fmt, rest @ ..] => {
            let format = text_arg(cx, fmt);
            let items: Vec<Value> = match rest {
                [Value::Array(a)] => a.to_vec(),
                _ => rest.to_vec(),
            };
            let culture = crate::culture::current(cx);
            composite_format(cx, culture, &format, &items)
        }
    }
}

/// `System.Console`.
pub(crate) struct ConsoleModule;

impl Module for ConsoleModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let value = match name {
            "out" => crate::io::host_writer(HostStream::Output)?,
            "error" => crate::io::host_writer(HostStream::Error)?,
            "in" => crate::io::console_reader()?,
            "outputencoding" | "inputencoding" => {
                let mut e = crate::text::EncData::UTF8;
                e.bom = false;
                make("System.Text.Encoding", e)?
            }
            "windowwidth" | "bufferwidth" | "largestwindowwidth" => {
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(cx.host().width()))
            }
            "windowheight" | "bufferheight" | "largestwindowheight" => Value::Int32(30),
            "cursorleft" | "cursortop" | "windowleft" | "windowtop" => Value::Int32(0),
            "foregroundcolor" => enum_value("System.ConsoleColor", *FOREGROUND.lock()),
            "backgroundcolor" => enum_value("System.ConsoleColor", *BACKGROUND.lock()),
            "title" => Value::string(TITLE.lock().clone()),
            "keyavailable" | "capslock" | "numberlock" | "treatcontrolcasinput" => {
                Value::Bool(false)
            }
            "isoutputredirected" | "isinputredirected" | "iserrorredirected" => {
                Value::Bool(!cx.host().is_interactive())
            }
            "cursorvisible" => Value::Bool(true),
            "cursorsize" => Value::Int32(25),
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Sets the static member with the name to the value.
    fn static_set(
        &self,
        _ty: &BclType,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        match name {
            "foregroundcolor" => {
                *FOREGROUND.lock() = color_arg(&value)?;
                Ok(true)
            }
            "backgroundcolor" => {
                *BACKGROUND.lock() = color_arg(&value)?;
                Ok(true)
            }
            "title" => {
                *TITLE.lock() = text_arg(cx, &value);
                Ok(true)
            }
            "outputencoding"
            | "inputencoding"
            | "windowwidth"
            | "windowheight"
            | "bufferwidth"
            | "bufferheight"
            | "cursorleft"
            | "cursortop"
            | "cursorvisible"
            | "cursorsize"
            | "treatcontrolcasinput" => Ok(true),
            _ => Ok(false),
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match name {
            "writeline" | "write" => {
                if args.len() > 1 && !matches!(args, [Value::String(_), ..]) && name == "write" {
                    return Err(no_overload("Write", args.len()));
                }
                let mut text = console_text(cx, args)?;
                if name == "writeline" {
                    text.push_str(newline(cx));
                }
                cx.host().write(HostStream::Output, &text);
                Ok(Some(Value::AutomationNull))
            }
            "readline" if args.is_empty() => Ok(Some(match cx.host().read_line(None) {
                Some(line) => Value::string(line),
                None => Value::Null,
            })),
            "read" if args.is_empty() => Ok(Some(match cx.host().read_line(None) {
                Some(line) => match line.chars().next() {
                    Some(c) => Value::Int32(c as i32),
                    None => Value::Int32(10),
                },
                None => Value::Int32(-1),
            })),
            "resetcolor" => {
                *FOREGROUND.lock() = 7;
                *BACKGROUND.lock() = 0;
                Ok(Some(Value::AutomationNull))
            }
            "clear" => {
                if cx.host().supports_ansi() {
                    cx.host().write(HostStream::Output, "\u{1b}[2J\u{1b}[H");
                }
                Ok(Some(Value::AutomationNull))
            }
            "beep" | "setcursorposition" | "setwindowsize" | "setbuffersize"
            | "openstandardoutput" => Ok(Some(Value::AutomationNull)),
            "openstandardinput" | "openstandarderror" => Ok(Some(Value::AutomationNull)),
            "setout" | "seterror" | "setin" => Ok(Some(Value::AutomationNull)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "BackgroundColor",
                    "System.ConsoleColor BackgroundColor {get;set;}",
                ),
                ("BufferHeight", "int BufferHeight {get;set;}"),
                ("BufferWidth", "int BufferWidth {get;set;}"),
                ("CursorVisible", "bool CursorVisible {get;set;}"),
                ("Error", "System.IO.TextWriter Error {get;}"),
                (
                    "ForegroundColor",
                    "System.ConsoleColor ForegroundColor {get;set;}",
                ),
                ("In", "System.IO.TextReader In {get;}"),
                (
                    "InputEncoding",
                    "System.Text.Encoding InputEncoding {get;set;}",
                ),
                ("IsErrorRedirected", "bool IsErrorRedirected {get;}"),
                ("IsInputRedirected", "bool IsInputRedirected {get;}"),
                ("IsOutputRedirected", "bool IsOutputRedirected {get;}"),
                ("KeyAvailable", "bool KeyAvailable {get;}"),
                ("Out", "System.IO.TextWriter Out {get;}"),
                (
                    "OutputEncoding",
                    "System.Text.Encoding OutputEncoding {get;set;}",
                ),
                ("Title", "string Title {get;set;}"),
                ("WindowHeight", "int WindowHeight {get;set;}"),
                ("WindowWidth", "int WindowWidth {get;set;}"),
                ("Beep", "void Beep()"),
                ("Clear", "void Clear()"),
                ("Read", "int Read()"),
                ("ReadLine", "string ReadLine()"),
                ("ResetColor", "void ResetColor()"),
                (
                    "Write",
                    "void Write(string value), void Write(char value), void Write(System.Object value), void Write(string format, System.Object arg0)",
                ),
                (
                    "WriteLine",
                    "void WriteLine(), void WriteLine(string value), void WriteLine(System.Object value), void WriteLine(string format, System.Object arg0)",
                ),
            ],
            true,
        )
    }
}

/// `System.GC`.
pub(crate) struct GcModule;

impl Module for GcModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "maxgeneration" => Some(Value::Int32(2)),
            _ => None,
        })
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        _args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match name {
            "collect"
            | "waitforpendingfinalizers"
            | "keepalive"
            | "suppressfinalize"
            | "reregisterforfinalize"
            | "addmemorypressure"
            | "removememorypressure" => Ok(Some(Value::AutomationNull)),
            "gettotalmemory" => Ok(Some(Value::Int64(0))),
            "gettotalallocatedbytes" => Ok(Some(Value::Int64(0))),
            "collectioncount" => Ok(Some(Value::Int32(0))),
            "getgeneration" => Ok(Some(Value::Int32(0))),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("MaxGeneration", "int MaxGeneration {get;}"),
                (
                    "Collect",
                    "void Collect(), void Collect(int generation), void Collect(int generation, System.GCCollectionMode mode)",
                ),
                ("CollectionCount", "int CollectionCount(int generation)"),
                (
                    "GetTotalMemory",
                    "long GetTotalMemory(bool forceFullCollection)",
                ),
                ("GetTotalAllocatedBytes", "long GetTotalAllocatedBytes()"),
                ("KeepAlive", "void KeepAlive(System.Object obj)"),
                (
                    "SuppressFinalize",
                    "void SuppressFinalize(System.Object obj)",
                ),
                (
                    "WaitForPendingFinalizers",
                    "void WaitForPendingFinalizers()",
                ),
            ],
            true,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
