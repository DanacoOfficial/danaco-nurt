// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::args
// Responsibility:   The arguments of the remote commands: the host, the transport and the credentials.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The arguments of the remote commands: the host, the transport and the
//! credentials.
//!
//! | Environment variable | Replaces |
//! |---|---|
//! | `NURT_REMOTE_USER` | `user` |
//! | `NURT_REMOTE_PASSWORD` | `password` of WinRM |
//!
//! A password is never written in the log or the report: the catalog marks
//! the parameter secret, and the target keeps it out of the `Debug` text.

use std::fmt;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::BoundArgs;
use nurt_contracts::value::Value;

use crate::engine::EngineMode;

/// Name of the environment variable that holds the user.
pub const ENV_USER: &str = "NURT_REMOTE_USER";
/// Name of the environment variable that holds the password of WinRM.
pub const ENV_PASSWORD: &str = "NURT_REMOTE_PASSWORD";

/// Port of WinRM over HTTPS.
pub const WINRM_PORT: u16 = 5986;

/// The transport to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// The `ssh` program of the system.
    Ssh,
    /// WS-Management over HTTPS.
    Winrm,
}

/// How WinRM authenticates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinAuth {
    /// User and password in the header `Authorization: Basic`.
    Basic,
    /// NTLM version 2.
    Ntlm,
}

/// The host and how to reach it.
#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    /// Name or address of the host.
    pub host: String,
    /// The transport.
    pub via: Via,
    /// Account name.
    pub user: Option<String>,
    /// Port; 22 for ssh and 5986 for WinRM when absent.
    pub port: Option<u16>,
    /// File of the private key for ssh.
    pub identity: Option<String>,
    /// Domain of the account for WinRM.
    pub domain: String,
    /// Password for WinRM.
    pub password: Option<String>,
    /// Authentication of WinRM.
    pub auth: WinAuth,
    /// Verify the certificate of the WinRM service.
    pub verify_tls: bool,
    /// Take the key of an unknown ssh host into `known_hosts`.
    pub accept_new_host: bool,
    /// The program that the remote host runs as the engine.
    pub nurt: String,
    /// How long to wait for the remote program.
    pub wait: Duration,
}

impl fmt::Debug for Target {
    /// Writes the target for debugging.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Target")
            .field("host", &self.host)
            .field("via", &self.via)
            .field("user", &self.user)
            .field("port", &self.port)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .finish_non_exhaustive()
    }
}

impl Target {
    /// The port that the connection uses.
    #[must_use]
    pub fn effective_port(&self) -> u16 {
        self.port.unwrap_or(match self.via {
            Via::Ssh => 22,
            Via::Winrm => WINRM_PORT,
        })
    }

    /// The target of the changes that the log records: `remote:<host>`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("remote:{}", self.host)
    }
}

/// Builds the error for an invalid value.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// Returns the text of the argument, or `None` when it is missing or null.
fn text(args: &BoundArgs, name: &str) -> Result<Option<String>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text) | Value::Enum(text) | Value::Path(text)) => Ok(Some(text.clone())),
        Some(_) => args.text(name).map(|_| None),
    }
}

/// Returns the text of the required argument, or reports it as missing.
fn required(args: &BoundArgs, name: &str) -> Result<String> {
    args.require(name)?;
    text(args, name)?.ok_or_else(|| {
        Error::new(
            ErrorCode::MissingParam,
            format!("`{}` needs a value for `{name}`", args.command()),
        )
    })
}

/// Checks a host name or address.
///
/// # Errors
///
/// `E_INVALID_VALUE` for an empty name, one that starts with `-` (ssh would
/// read it as an option) or one with a character that is not valid in a name.
pub fn check_host(host: &str) -> Result<()> {
    let good = !host.is_empty()
        && !host.starts_with('-')
        && host.len() <= 253
        && host.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']' | '%')
        });
    if good {
        Ok(())
    } else {
        Err(invalid(format!("`{host}` is not a host name or an address")).with_found(host))
    }
}

/// Checks that the user name is not empty, does not start with a hyphen and has no control or white space characters.
fn check_user(user: &str) -> Result<()> {
    let bad = user.is_empty()
        || user.starts_with('-')
        || user.chars().any(|c| c.is_control() || c.is_whitespace());
    if bad {
        return Err(invalid(format!("`{user}` is not a user name")).with_found(user));
    }
    Ok(())
}

/// Returns the duration of the argument, or the default when it is missing.
fn duration(args: &BoundArgs, name: &str, default: Duration) -> Result<Duration> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Duration(value)) => u64::try_from(value.as_millis())
            .map(Duration::from_millis)
            .map_err(|_| invalid(format!("`{name}` is not negative"))),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{}` expects duration for `{name}`, not {}",
                args.command(),
                other.type_name()
            ),
        )),
    }
}

/// Reads the host and the connection from the arguments; `env` gives the
/// value of an environment variable.
///
/// # Errors
///
/// `E_MISSING_PARAM`, `E_TYPE` or `E_INVALID_VALUE` for an argument that is
/// missing or not valid, and `E_MISSING_PARAM` when WinRM has no user or no
/// password.
pub fn target(args: &BoundArgs, env: &dyn Fn(&str) -> Option<String>) -> Result<Target> {
    let host = required(args, "host")?;
    check_host(&host)?;
    let via = match text(args, "via")?.as_deref() {
        None | Some("ssh") => Via::Ssh,
        Some("winrm") => Via::Winrm,
        Some(other) => {
            return Err(
                invalid(format!("`{other}` is not valid for `via`: ssh, winrm")).with_found(other),
            );
        }
    };
    let port = match args.int("port")? {
        None => None,
        Some(number) => Some(
            u16::try_from(number)
                .ok()
                .filter(|port| *port != 0)
                .ok_or_else(|| invalid("`port` is a number from 1 to 65535"))?,
        ),
    };
    let user = text(args, "user")?.or_else(|| env(ENV_USER));
    if let Some(user) = &user {
        check_user(user)?;
    }
    let auth = match text(args, "auth")?.as_deref() {
        None | Some("ntlm") => WinAuth::Ntlm,
        Some("basic") => WinAuth::Basic,
        Some(other) => {
            return Err(
                invalid(format!("`{other}` is not valid for `auth`: ntlm, basic"))
                    .with_found(other),
            );
        }
    };
    let password = text(args, "password")?.or_else(|| env(ENV_PASSWORD));
    if via == Via::Winrm {
        if user.is_none() {
            return Err(Error::new(
                ErrorCode::MissingParam,
                format!("WinRM needs `user` (or {ENV_USER})"),
            ));
        }
        if password.is_none() {
            return Err(Error::new(
                ErrorCode::MissingParam,
                format!("WinRM needs `password` (or {ENV_PASSWORD})"),
            ));
        }
    }
    let identity = text(args, "identity")?;
    if let Some(file) = &identity
        && (file.is_empty() || file.chars().any(char::is_control))
    {
        return Err(invalid(format!("`{file}` is not a key file")).with_found(file.clone()));
    }
    let nurt = text(args, "nurt")?.unwrap_or_else(|| "nurt".to_owned());
    if nurt.is_empty() || nurt.starts_with('-') || nurt.chars().any(char::is_control) {
        return Err(invalid(format!("`{nurt}` is not a program")).with_found(nurt));
    }
    Ok(Target {
        host,
        via,
        user,
        port,
        identity,
        domain: text(args, "domain")?.unwrap_or_default(),
        password,
        auth,
        verify_tls: args.bool("verify_tls")?.unwrap_or(true),
        accept_new_host: args.bool("accept_new_host")?.unwrap_or(false),
        nurt,
        wait: duration(args, "wait", Duration::from_secs(120))?,
    })
}

/// The text of the program or the command of the call.
///
/// # Errors
///
/// `E_MISSING_PARAM` when the call has none and `E_INVALID_VALUE` when it is
/// empty or holds a NUL character.
pub fn payload(args: &BoundArgs, name: &str) -> Result<String> {
    let given = required(args, name)?;
    if given.trim().is_empty() || given.contains('\0') {
        return Err(invalid(format!(
            "`{name}` is empty or holds a NUL character"
        )));
    }
    Ok(given)
}

/// The arguments of `remote.run` that choose and bound the engine on the
/// host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineArgs {
    /// The parameter `engine`; the key `remote.engine` when absent.
    pub mode: Option<EngineMode>,
    /// The parameter `engine_file`.
    pub file: Option<String>,
    /// The parameter `transfer_wait`.
    pub transfer_wait: Duration,
    /// The parameter `approve_remote`.
    pub approve: bool,
}

impl Default for EngineArgs {
    /// The arguments of a call that names none: the mode of the
    /// configuration, five minutes for the transfer and no approval.
    fn default() -> Self {
        Self {
            mode: None,
            file: None,
            transfer_wait: Duration::from_secs(300),
            approve: false,
        }
    }
}

/// Reads the arguments of the engine of `remote.run` for the transport `via`.
///
/// # Errors
///
/// Fails with `E_UNKNOWN_VALUE` for an unknown mode, with `E_INVALID_VALUE`
/// for an empty file, and with `E_UNSUPPORTED` and
/// `problem = engine_via_winrm` for `engine: upload` over WinRM, which
/// cannot upload an engine yet.
pub fn engine(args: &BoundArgs, via: Via) -> Result<EngineArgs> {
    let mode = text(args, "engine")?
        .as_deref()
        .map(EngineMode::parse)
        .transpose()?;
    if via == Via::Winrm && mode == Some(EngineMode::Upload) {
        return Err(Error::new(
            ErrorCode::Unsupported,
            "WinRM cannot upload an engine; use `via: ssh` or install `nurt` on the host",
        )
        .with_problem("engine_via_winrm"));
    }
    let file = text(args, "engine_file")?;
    if let Some(given) = &file
        && (given.is_empty() || given.chars().any(char::is_control))
    {
        return Err(
            invalid(format!("`{given}` is not a file of an engine")).with_found(given.clone())
        );
    }
    let defaults = EngineArgs::default();
    Ok(EngineArgs {
        mode,
        file,
        transfer_wait: duration(args, "transfer_wait", defaults.transfer_wait)?,
        approve: args.bool("approve_remote")?.unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::ArgValue;

    use super::*;

    /// Builds the bound arguments of `remote.run` from the values.
    fn args(values: &[(&str, Value)]) -> BoundArgs {
        values
            .iter()
            .fold(BoundArgs::new("remote.run"), |args, (name, value)| {
                args.with(*name, ArgValue::Value(value.clone()), false)
            })
    }

    /// Returns the text value.
    fn word(text: &str) -> Value {
        Value::Text(text.to_owned())
    }

    /// Returns no environment variable.
    fn no_env(_: &str) -> Option<String> {
        None
    }

    /// Covers the case: reads an ssh target with its defaults.
    #[test]
    fn reads_an_ssh_target_with_its_defaults() {
        let given = args(&[("host", word("web01")), ("user", word("deploy"))]);
        let found = target(&given, &no_env).unwrap();
        assert_eq!(found.via, Via::Ssh);
        assert_eq!(found.effective_port(), 22);
        assert_eq!(found.nurt, "nurt");
        assert_eq!(found.wait, Duration::from_secs(120));
        assert_eq!(found.label(), "remote:web01");
    }

    /// Covers the case: winrm needs a user and a password from the call or the environment.
    #[test]
    fn winrm_needs_a_user_and_a_password_from_the_call_or_the_environment() {
        let given = args(&[("host", word("win01")), ("via", word("winrm"))]);
        assert_eq!(
            target(&given, &no_env).unwrap_err().code(),
            ErrorCode::MissingParam
        );
        let env = |name: &str| match name {
            ENV_USER => Some("admin".to_owned()),
            ENV_PASSWORD => Some("secret".to_owned()),
            _ => None,
        };
        let found = target(&given, &env).unwrap();
        assert_eq!(found.effective_port(), 5986);
        assert_eq!(found.auth, WinAuth::Ntlm);
        assert_eq!(found.user.as_deref(), Some("admin"));
    }

    /// Covers the case: the debug text hides the password.
    #[test]
    fn the_debug_text_hides_the_password() {
        let given = args(&[
            ("host", word("h")),
            ("via", word("winrm")),
            ("user", word("u")),
            ("password", word("hunter2")),
        ]);
        let text = format!("{:?}", target(&given, &no_env).unwrap());
        assert!(!text.contains("hunter2"));
        assert!(text.contains("***"));
    }

    /// Covers the case: refuses values that ssh would read as options.
    #[test]
    fn refuses_values_that_ssh_would_read_as_options() {
        for bad in ["-oProxyCommand=x", "a b", "", "a;b"] {
            let given = args(&[("host", word(bad))]);
            assert!(target(&given, &no_env).is_err(), "{bad:?}");
        }
        let user = args(&[("host", word("h")), ("user", word("-l"))]);
        assert!(target(&user, &no_env).is_err());
        let port = args(&[("host", word("h")), ("port", Value::Int(70_000))]);
        assert!(target(&port, &no_env).is_err());
        let via = args(&[("host", word("h")), ("via", word("telnet"))]);
        assert!(target(&via, &no_env).is_err());
    }

    /// Covers the case: the payload is required and not empty.
    #[test]
    fn the_payload_is_required_and_not_empty() {
        let given = args(&[("host", word("h")), ("command", word("uname -a"))]);
        assert_eq!(payload(&given, "command").unwrap(), "uname -a");
        let blank = args(&[("command", word("  "))]);
        assert!(payload(&blank, "command").is_err());
        assert_eq!(
            payload(&args(&[]), "command").unwrap_err().code(),
            ErrorCode::MissingParam
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
