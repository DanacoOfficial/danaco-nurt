// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::remote
// Responsibility:   Remote execution over SSH and WS-Management: Invoke-Command, New-PSSession, Enter-PSSession, Remove-PSSession and Copy-Item -ToSession.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Remote execution: over SSH on the native commands of Nurt (package P9)
//! and over WS-Management with the PowerShell remoting protocol.
//!
//! `-HostName` (and `-ComputerName` with `-SSHTransport`) reach the computer
//! over SSH as PowerShell 7 does. `-ComputerName` reaches it over
//! WS-Management as PowerShell does ([`super::remote_wsman`]): HTTPS, NTLM or
//! a user name and password, the account from `-Credential`. A session is an
//! object that holds the connection parameters; the SSH commands are
//!
//! | Command | Meaning |
//! |---|---|
//! | `remote.run <host> command: [argv] [user:] [port:] [key:]` | run a program on the host and return `stdout`, `stderr` and `exit_code` |
//! | `remote.copy <from> to: <to> [user:] [port:] [key:]` | copy a file; one side is `host:path` |
//! | `remote.shell <host> [user:] [port:] [key:]` | interactive shell on the host |
//!
//! A script block runs on the host as `pwsh -NoProfile -NonInteractive
//! -Command "& { … } args"`; the output comes back as lines of text, not as
//! deserialized objects. A command with no remote parameter runs the script
//! block in the local session.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{CallContext, CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::remote_wsman::{self, Login};
use crate::utility::secure::secure_string;

use super::support::{
    Def, Prog, add_all, change, elements, emit, execute, flag, int, invalid_parameters,
    is_local_computer, list, object, p, property, psrp_unsupported, raw, records, sw, text,
    value_text,
};

const SESSION_TYPES: &[&str] = &["System.Management.Automation.Runspaces.PSSession"];

/// Connection parameters of a host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    /// Host name or address.
    pub host: String,
    /// User name.
    pub user: Option<String>,
    /// Port.
    pub port: Option<i64>,
    /// Private key file.
    pub key: Option<String>,
    /// The computer is reached over WS-Management, not over SSH.
    pub wsman: bool,
    /// The account of a WS-Management connection.
    pub login: Option<Login>,
    /// The value of `-Authentication` of a WS-Management connection.
    pub authentication: Option<String>,
}

/// Registers the cmdlets of remote execution.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "Microsoft.PowerShell.Core";
    let connection = || {
        vec![
            p("ComputerName", "string[]").position(0).aliases(&["Cn"]),
            p("HostName", "string[]"),
            p("UserName", "string"),
            p("KeyFilePath", "string").aliases(&["IdentityFilePath"]),
            p("Port", "int"),
            p("Credential", "object"),
            p("Authentication", "string"),
            sw("UseSSL"),
            sw("SSHTransport"),
        ]
    };
    let mut invoke = connection();
    invoke.extend(vec![
        p("ScriptBlock", "scriptblock").position(1).mandatory(),
        p("Session", "object[]"),
        p("ArgumentList", "object[]").aliases(&["Args"]),
        p("InputObject", "object").from_pipeline(),
        p("ThrottleLimit", "int"),
        sw("NoNewScope"),
    ]);
    let defs = vec![
        Def::new(
            "Invoke-Command",
            MODULE,
            "Runs commands on local and remote computers.",
            invoke_command,
        )
        .params(invoke),
        Def::new(
            "New-PSSession",
            MODULE,
            "Creates a persistent connection to a local or remote computer.",
            new_ps_session,
        )
        .params({
            let mut parameters = connection();
            parameters.push(p("Name", "string[]"));
            parameters
        })
        .changes(ConfirmImpact::None),
        Def::new(
            "Enter-PSSession",
            MODULE,
            "Starts an interactive session with a remote computer.",
            enter_ps_session,
        )
        .params({
            let mut parameters = connection();
            parameters.push(p("Session", "object").position(0));
            parameters
        }),
        Def::new(
            "Remove-PSSession",
            MODULE,
            "Closes one or more PowerShell sessions.",
            remove_ps_session,
        )
        .params(vec![
            p("Session", "object[]").position(0).from_pipeline(),
            p("Id", "int[]"),
            p("Name", "string[]"),
        ])
        .changes(ConfirmImpact::Medium),
    ];
    add_all(registry, platform, defs);
}

/// The credential that a session of WS-Management keeps for its commands.
fn credential_object(login: &Login) -> Value {
    let name = if login.domain.is_empty() {
        login.user.clone()
    } else {
        format!("{}\\{}", login.domain, login.user)
    };
    object(
        vec![
            ("UserName", Value::from(name.as_str())),
            ("Password", secure_string(&login.password)),
        ],
        &["System.Management.Automation.PSCredential"],
    )
}

/// Builds the object of the remote session.
fn session_object(connection: &Connection, id: i64, name: &str) -> Value {
    object(
        vec![
            ("Id", Value::Int32(i32::try_from(id).unwrap_or(1))),
            ("Name", Value::from(name)),
            ("ComputerName", Value::from(connection.host.as_str())),
            (
                "ConfigurationName",
                if connection.wsman {
                    Value::from("Microsoft.PowerShell")
                } else {
                    Value::Null
                },
            ),
            (
                "Transport",
                Value::from(if connection.wsman { "WSMan" } else { "SSH" }),
            ),
            (
                "Authentication",
                connection
                    .authentication
                    .as_deref()
                    .map_or(Value::Null, Value::from),
            ),
            (
                "Credential",
                connection
                    .login
                    .as_ref()
                    .map_or(Value::Null, credential_object),
            ),
            ("State", Value::from("Opened")),
            ("Availability", Value::from("Available")),
            (
                "UserName",
                connection.user.as_deref().map_or(Value::Null, Value::from),
            ),
            ("Port", connection.port.map_or(Value::Null, Value::Int64)),
            (
                "KeyFilePath",
                connection.key.as_deref().map_or(Value::Null, Value::from),
            ),
        ],
        SESSION_TYPES,
    )
}

/// Returns the connection of the session object.
fn connection_of_session(
    cx: &mut dyn CmdletContext,
    session: &Value,
) -> Result<Connection, RuntimeError> {
    let host = property(session, "ComputerName")
        .map(|value| value_text(cx, &value))
        .ok_or_else(|| invalid_parameters("The session object has no ComputerName."))?;
    Ok(Connection {
        host,
        user: property(session, "UserName")
            .filter(|value| !value.is_null())
            .map(|value| value_text(cx, &value)),
        port: property(session, "Port").and_then(|value| super::support::as_i64(&value)),
        key: property(session, "KeyFilePath")
            .filter(|value| !value.is_null())
            .map(|value| value_text(cx, &value)),
        wsman: property(session, "Transport")
            .is_some_and(|value| value_text(cx, &value).eq_ignore_ascii_case("WSMan")),
        login: property(session, "Credential")
            .filter(|value| !value.is_null())
            .and_then(|value| remote_wsman::login_of(cx, &value)),
        authentication: property(session, "Authentication")
            .filter(|value| !value.is_null())
            .map(|value| value_text(cx, &value)),
    })
}

/// The connections that the parameters name: `-HostName`, `-ComputerName`
/// and `-Session`; empty for a command with none of them.
fn connections(cx: &mut dyn CmdletContext) -> Result<Vec<Connection>, RuntimeError> {
    let mut hosts = list(cx, "HostName");
    let computers = list(cx, "ComputerName");
    let mut user = text(cx, "UserName");
    let key = text(cx, "KeyFilePath");
    let port = int(cx, "Port");
    if let Some(credential) = raw(cx, "Credential")
        && user.is_none()
    {
        user = property(&credential, "UserName").map(|value| value_text(cx, &value));
    }
    let mut out = Vec::new();
    if let Some(sessions) = raw(cx, "Session") {
        for session in elements(&sessions) {
            out.push(connection_of_session(cx, &session)?);
        }
    }
    let over_ssh = flag(cx, "SSHTransport");
    let login =
        raw(cx, "Credential").and_then(|credential| remote_wsman::login_of(cx, &credential));
    let authentication = text(cx, "Authentication");
    hosts.retain(|host| !host.is_empty());
    let named = hosts
        .into_iter()
        .map(|host| (host, false))
        .chain(computers.into_iter().map(|host| (host, !over_ssh)));
    for (host, wsman) in named {
        let (parsed_user, parsed_host) = match host.split_once('@') {
            Some((name, rest)) if !wsman => (Some(name.to_owned()), rest.to_owned()),
            _ => (None, host.clone()),
        };
        out.push(Connection {
            host: parsed_host,
            user: parsed_user.or_else(|| user.clone()),
            port,
            key: key.clone(),
            wsman,
            login: login.clone().filter(|_| wsman),
            authentication: authentication.clone(),
        });
    }
    Ok(out)
}

/// Adds the port of the connection to the program.
fn with_port(program: Prog, connection: &Connection) -> Prog {
    match connection.port {
        Some(port) => program.int("port", port),
        None => program,
    }
}

/// Single-quoted PowerShell literal of a value.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The text that a remote `pwsh` runs for a script block and arguments.
#[must_use]
pub fn remote_script(block_text: &str, arguments: &[String]) -> String {
    let rendered: Vec<String> = arguments.iter().map(|argument| quote(argument)).collect();
    if rendered.is_empty() {
        format!("& {{ {} }}", block_text.trim())
    } else {
        format!("& {{ {} }} {}", block_text.trim(), rendered.join(" "))
    }
}

/// Runs the script on the remote host and returns its output.
fn run_program(connection: &Connection, script: &str) -> String {
    let argv = ["pwsh", "-NoProfile", "-NonInteractive", "-Command", script];
    let literals: Vec<String> = argv.iter().map(|part| nurt_string(part)).collect();
    let program = Prog::new("remote.run")
        .pos(&connection.host)
        .word("command", &format!("[{}]", literals.join(", ")))
        .opt("user", connection.user.as_deref())
        .opt("key", connection.key.as_deref());
    with_port(program, connection).build()
}

/// Runs `script` on the computer of `connection` over WS-Management and adds
/// the lines of its output to `out`; its error records and warnings go to the
/// streams of the cmdlet.
fn run_wsman(
    cx: &mut dyn CmdletContext,
    connection: &Connection,
    script: &str,
    out: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    if let Some(name) = connection.authentication.as_deref()
        && name.eq_ignore_ascii_case("Credssp")
    {
        return Err(psrp_unsupported("-Authentication Credssp"));
    }
    if connection.port == Some(5985) {
        return Err(psrp_unsupported(
            "WS-Management over HTTP (port 5985); use the HTTPS listener (port 5986)",
        ));
    }
    let login = connection.login.clone();
    let port = connection.port.and_then(|port| u16::try_from(port).ok());
    let result = remote_wsman::run(
        &connection.host,
        port,
        login,
        connection.authentication.as_deref(),
        script,
    )?;
    out.extend(
        result
            .output
            .iter()
            .flat_map(|text| text.lines())
            .map(Value::from),
    );
    for error in &result.errors {
        cx.write_error(
            RuntimeError::new(
                "System.Management.Automation.RemoteException",
                error.trim().to_owned(),
            )
            .with_id("RemoteException")
            .with_target(Value::from(connection.host.as_str())),
        )?;
    }
    for warning in &result.warnings {
        cx.write_warning(warning.trim());
    }
    if result.failed && result.errors.is_empty() {
        return Err(RuntimeError::new(
            "System.Management.Automation.RemoteException",
            format!("The remote script on {} did not complete.", connection.host),
        )
        .with_id("RemoteScriptFailed"));
    }
    Ok(())
}

/// Implements the Invoke-Command cmdlet.
fn invoke_command(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let block = match raw(cx, "ScriptBlock") {
        Some(Value::ScriptBlock(block)) => block,
        _ => return Err(invalid_parameters("-ScriptBlock is required.")),
    };
    let arguments: Vec<Value> = raw(cx, "ArgumentList")
        .map(|value| elements(&value))
        .unwrap_or_default();
    let targets = connections(cx)?;
    let explicit_remote = !list(cx, "HostName").is_empty() || raw(cx, "Session").is_some();
    let all_local = targets
        .iter()
        .all(|connection| is_local_computer(cx, &connection.host));
    if targets.is_empty() || (all_local && !explicit_remote) {
        let input = cx.input().cloned();
        let outputs = cx.invoke_script_block(&block, None, input, arguments)?;
        return emit(cx, outputs);
    }
    let block_text = cx.to_text(&Value::ScriptBlock(block.clone()));
    let rendered: Vec<String> = arguments
        .iter()
        .map(|value| value_text(cx, value))
        .collect();
    let script = remote_script(&block_text, &rendered);
    let mut out = Vec::new();
    for connection in targets {
        if connection.wsman {
            run_wsman(cx, &connection, &script, &mut out)?;
            continue;
        }
        let program = run_program(&connection, &script);
        let result = execute(cx, "remote.run", &program, false)?;
        let mut produced = false;
        for record in records(&result) {
            produced = true;
            let stdout = record
                .get("stdout")
                .map(super::support::json_text)
                .unwrap_or_default();
            for line in stdout.lines() {
                out.push(Value::from(line));
            }
            let exit_code = record
                .get("exit_code")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            if exit_code != 0 {
                let stderr = record
                    .get("stderr")
                    .map(super::support::json_text)
                    .unwrap_or_default();
                cx.write_error(
                    RuntimeError::new(
                        "System.Management.Automation.Remoting.PSRemotingTransportException",
                        format!(
                            "The remote command on {} ended with the exit code {exit_code}. {}",
                            connection.host,
                            stderr.trim()
                        ),
                    )
                    .with_id("RemoteCommandFailed")
                    .with_category(nurt_ps_runtime::ErrorCategory::OperationStopped)
                    .with_target(Value::from(connection.host.as_str())),
                )?;
            }
        }
        if !produced && let Some(stdout) = &result.stdout {
            for line in stdout.lines() {
                out.push(Value::from(line));
            }
        }
    }
    emit(cx, out)
}

/// Implements the New-PSSession cmdlet.
fn new_ps_session(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let targets = connections(cx)?;
    if targets.is_empty() {
        return Err(invalid_parameters(
            "-HostName or -ComputerName is required.",
        ));
    }
    let names = list(cx, "Name");
    let mut out = Vec::new();
    for (index, connection) in targets.iter().enumerate() {
        if is_local_computer(cx, &connection.host) {
            return Err(psrp_unsupported(&format!(
                "New-PSSession -ComputerName {}",
                connection.host
            )));
        }
        if connection.wsman {
            run_wsman(cx, connection, "$true", &mut Vec::new())?;
        } else {
            let program = with_port(
                Prog::new("remote.run")
                    .pos(&connection.host)
                    .word("command", "[\"true\"]")
                    .opt("user", connection.user.as_deref())
                    .opt("key", connection.key.as_deref()),
                connection,
            )
            .build();
            execute(cx, "remote.run", &program, false)?;
        }
        let number = i64::try_from(index + 1).unwrap_or(1);
        let name = names
            .get(index)
            .cloned()
            .unwrap_or_else(|| format!("Runspace{number}"));
        out.push(session_object(connection, number, &name));
    }
    emit(cx, out)
}

/// Implements the Enter-PSSession cmdlet.
fn enter_ps_session(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let target = match connections(cx)?.into_iter().next() {
        Some(connection) => connection,
        None => {
            return Err(invalid_parameters(
                "-HostName, -ComputerName or -Session is required.",
            ));
        }
    };
    if target.wsman {
        return enter_wsman(cx, &target);
    }
    let program = with_port(
        Prog::new("remote.shell")
            .pos(&target.host)
            .opt("user", target.user.as_deref())
            .opt("key", target.key.as_deref()),
        &target,
    )
    .build();
    execute(cx, "remote.shell", &program, false)?;
    Ok(())
}

/// `Enter-PSSession` over WS-Management: each line that the host reads runs
/// in a runspace pool of its own, and `exit` ends the session.
fn enter_wsman(cx: &mut dyn CmdletContext, target: &Connection) -> Result<(), RuntimeError> {
    let prompt = format!("[{}]: PS> ", target.host);
    while let Some(line) = cx.host().read_line(Some(&prompt)) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.eq_ignore_ascii_case("exit") || line.eq_ignore_ascii_case("Exit-PSSession") {
            break;
        }
        let mut out = Vec::new();
        run_wsman(cx, target, line, &mut out)?;
        emit(cx, out)?;
    }
    Ok(())
}

/// Implements the Remove-PSSession cmdlet.
fn remove_ps_session(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let sessions = raw(cx, "Session")
        .map(|value| elements(&value))
        .unwrap_or_default();
    for session in sessions {
        let name = property(&session, "Name")
            .map(|value| value_text(cx, &value))
            .unwrap_or_default();
        cx.should_process(&name, "Remove-PSSession")?;
    }
    Ok(())
}

/// `Copy-Item -ToSession` and `-FromSession`: copies between the local
/// computer and a session. Returns `Ok(false)` when neither parameter is
/// bound, so that the cmdlet falls back to the local copy.
///
/// # Errors
///
/// An invalid parameter error without `-Path` or `-Destination`, and the
/// error of the engine.
pub fn copy_item_session(cx: &mut dyn CmdletContext) -> Result<bool, RuntimeError> {
    let to = raw(cx, "ToSession");
    let from = raw(cx, "FromSession");
    let (session, upload) = match (to, from) {
        (Some(session), None) => (session, true),
        (None, Some(session)) => (session, false),
        (None, None) => return Ok(false),
        (Some(_), Some(_)) => {
            return Err(invalid_parameters(
                "-ToSession and -FromSession cannot be used together.",
            ));
        }
    };
    let connection = connection_of_session(cx, &session)?;
    let path = text(cx, "Path").ok_or_else(|| invalid_parameters("-Path is required."))?;
    let destination =
        text(cx, "Destination").ok_or_else(|| invalid_parameters("-Destination is required."))?;
    let (source, target) = if upload {
        (
            cx.resolve_path(&path).to_string_lossy().into_owned(),
            format!("{}:{destination}", connection.host),
        )
    } else {
        (
            format!("{}:{path}", connection.host),
            cx.resolve_path(&destination).to_string_lossy().into_owned(),
        )
    };
    let mut program = Prog::new("remote.copy").pos(&source).str("to", &target);
    program = program
        .opt("user", connection.user.as_deref())
        .opt("key", connection.key.as_deref());
    program = with_port(program, &connection);
    if flag(cx, "Recurse") {
        program = program.bool("recursive", true);
    }
    let built = program.build();
    change(cx, &target, "Copy-Item", "remote.copy", &built)?;
    Ok(true)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
