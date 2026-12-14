// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::remote_wsman
// Responsibility:   The run of a script on a remote computer through the PowerShell remoting protocol over WS-Management.
// Dependencies:     nurt_remote, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The run of a script on a remote computer through WS-Management.
//!
//! `-ComputerName` reaches a computer as PowerShell does: with the remoting
//! protocol over WS-Management. The connection is HTTPS (port 5986 unless
//! `-Port` says another), and the account is proved with NTLM (`-Authentication
//! Negotiate` or `Default` with a `-Credential`), with the Kerberos ticket of
//! the user (`-Authentication Kerberos`, or no `-Credential`) or with a user
//! name and password (`-Authentication Basic`). The output of the script comes
//! back as the text of its objects.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nurt_ps_runtime::{CmdletContext, RuntimeError, Value};
use nurt_remote::psrp_run::ScriptOutcome;
use nurt_remote::curl::CurlHttp;
use nurt_remote::tls::{TlsHttp, client_config};
use nurt_remote::winrm::{Auth, Environment, Http, Winrm};

use super::support::{property, value_text};
use crate::utility::secure::secure_text;

/// How long one request waits for the answer of the host.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a script may run on the host.
const SCRIPT_LIMIT: Duration = Duration::from_secs(3600);
/// The type of the error of a failed connection.
const TRANSPORT_ERROR: &str = "System.Management.Automation.Remoting.PSRemotingTransportException";

/// The account of a connection.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    /// Account name.
    pub user: String,
    /// Domain; empty for a local account or a user principal name.
    pub domain: String,
    /// Password.
    pub password: String,
}

impl std::fmt::Debug for Login {
    /// Writes the debug form of the value to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login")
            .field("user", &self.user)
            .field("domain", &self.domain)
            .finish_non_exhaustive()
    }
}

/// The account that the credential `credential` (`UserName` and `Password`)
/// holds; a user name `DOMAIN\user` is split into the domain and the name.
pub fn login_of(cx: &mut dyn CmdletContext, credential: &Value) -> Option<Login> {
    let name = property(credential, "UserName").map(|value| value_text(cx, &value))?;
    let password = property(credential, "Password")
        .and_then(|value| secure_text(&value))
        .unwrap_or_default();
    let (domain, user) = split_account(name);
    Some(Login {
        user,
        domain,
        password,
    })
}

/// The domain and the name of the account `name`: `DOMAIN\user` is split, any
/// other form (`user`, `user@domain`) is a name without a domain.
fn split_account(name: String) -> (String, String) {
    match name.split_once('\\') {
        Some((domain, user)) => (domain.to_owned(), user.to_owned()),
        None => (String::new(), name),
    }
}

/// The authentication of a connection by the value of `-Authentication`.
fn auth_of(login: Login, authentication: Option<&str>) -> Auth {
    if authentication.is_some_and(|name| name.eq_ignore_ascii_case("Basic")) {
        let user = if login.domain.is_empty() {
            login.user
        } else {
            format!("{}\\{}", login.domain, login.user)
        };
        Auth::Basic {
            user,
            password: login.password,
        }
    } else {
        Auth::Ntlm {
            user: login.user,
            domain: login.domain,
            password: login.password,
        }
    }
}

/// Returns a random number.
fn random_number() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// Returns the current time in nanoseconds.
fn now_nanos() -> i128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i128::try_from(elapsed.as_nanos()).unwrap_or(0))
}

/// Runs `script` on `host` and returns what it wrote.
///
/// # Errors
///
/// A transport error of PowerShell for a connection, credentials or service
/// that fail, and for a script that does not end in time.
pub fn run(
    host: &str,
    port: Option<u16>,
    login: Option<Login>,
    authentication: Option<&str>,
    script: &str,
) -> Result<ScriptOutcome, RuntimeError> {
    let failed = |message: String| {
        RuntimeError::new(TRANSPORT_ERROR, message)
            .with_id("WSManRemoteFailed")
            .with_target(Value::from(host))
    };
    let named = |wanted: &str| authentication.is_some_and(|name| name.eq_ignore_ascii_case(wanted));
    let kerberos = named("Kerberos") || (login.is_none() && !named("Basic"));
    let http: Box<dyn Http> = if kerberos {
        Box::new(CurlHttp::new(REQUEST_TIMEOUT, true))
    } else {
        let config = client_config(true).map_err(|error| failed(error.to_string()))?;
        Box::new(TlsHttp::new(config, REQUEST_TIMEOUT))
    };
    let auth = match (kerberos, login) {
        (true, None) => Auth::Kerberos,
        (true, Some(_)) => {
            return Err(failed(
                "Kerberos uses the ticket of the user, not a credential; get a ticket with kinit or log on, or use NTLM"
                    .to_owned(),
            ));
        }
        (false, Some(login)) => auth_of(login, authentication),
        (false, None) => {
            return Err(failed(
                "-Authentication Basic needs a -Credential".to_owned(),
            ));
        }
    };
    let clock = now_nanos;
    let tick = || Ok(());
    let workstation = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "NURT".to_owned());
    let environment = Environment {
        now_nanos: &clock,
        random: &random_number,
        tick: &tick,
        workstation: &workstation,
    };
    Winrm::new(
        http.as_ref(),
        host,
        port.unwrap_or(nurt_remote::args::WINRM_PORT),
        auth,
        environment,
    )
    .powershell()
    .run_script(script, SCRIPT_LIMIT)
    .map_err(|error| failed(error.to_string()))
}

#[cfg(test)]
#[path = "tests/remote_wsman.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
