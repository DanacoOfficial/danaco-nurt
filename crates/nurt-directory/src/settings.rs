// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::settings
// Responsibility:   Connection settings of the directory commands: server, transport security, authentication and credentials.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Connection settings of the directory commands: server, transport
//! security, authentication and credentials.
//!
//! Every command takes the same parameters (`server`, `tls`, `auth`,
//! `bind_user`, `bind_password`, `verify_tls`, `context`). A parameter that the call
//! leaves out comes from the environment, so that a session names the
//! directory once:
//!
//! | Variable | Parameter |
//! |---|---|
//! | `NURT_DIRECTORY_SERVER` | `server`; on Windows `USERDNSDOMAIN` when it is not set |
//! | `NURT_DIRECTORY_USER` | `bind_user` |
//! | `NURT_DIRECTORY_PASSWORD` | `bind_password` |

use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::link::Link;

/// Whether this build can authenticate with Kerberos.
pub const KERBEROS_AVAILABLE: bool = cfg!(any(windows, feature = "gssapi"));

/// Whether this build can authenticate with NTLM.
pub const NTLM_AVAILABLE: bool = false;

/// Time that one connection and each operation may take.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Transport security of the connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tls {
    /// TLS from the first byte (`ldaps://`, port 636).
    Ldaps,
    /// A plain connection upgraded with the StartTLS operation (port 389).
    StartTls,
    /// No transport security.
    None,
}

impl Tls {
    /// The mode named by `text`.
    ///
    /// ```
    /// use nurt_directory::settings::Tls;
    ///
    /// assert_eq!(Tls::parse("starttls"), Some(Tls::StartTls));
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "ldaps" => Some(Self::Ldaps),
            "starttls" => Some(Self::StartTls),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    /// The name of the mode in the catalog.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ldaps => "ldaps",
            Self::StartTls => "starttls",
            Self::None => "none",
        }
    }
}

/// Authentication of the connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    /// Kerberos when the call gives no password, otherwise a simple bind.
    Auto,
    /// A bind with a name and a password; needs transport security.
    Simple,
    /// Kerberos through GSSAPI (SSPI on Windows) with the signed-in user.
    Kerberos,
    /// NTLM with a name and a password.
    Ntlm,
}

impl Auth {
    /// The mode named by `text`.
    ///
    /// ```
    /// use nurt_directory::settings::Auth;
    ///
    /// assert_eq!(Auth::parse("ntlm"), Some(Auth::Ntlm));
    /// ```
    /// The example shows the use of `parse`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "auto" => Some(Self::Auto),
            "simple" => Some(Self::Simple),
            "kerberos" => Some(Self::Kerberos),
            "ntlm" => Some(Self::Ntlm),
            _ => None,
        }
    }

    /// The name of the mode in the catalog.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Simple => "simple",
            Self::Kerberos => "kerberos",
            Self::Ntlm => "ntlm",
        }
    }
}

/// A password that no debug output shows.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wraps the password.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The password.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    /// Writes the hidden form of the secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(hidden)")
    }
}

/// How a command reaches the directory.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Server as written: a host name, `host:port` or an LDAP URL.
    pub server: String,
    /// Transport security.
    pub tls: Tls,
    /// Authentication, after the choice of [`Auth::Auto`].
    pub auth: Auth,
    /// Name that binds, for the simple and NTLM binds.
    pub bind_user: Option<String>,
    /// Password of the simple and NTLM binds.
    pub bind_password: Option<Secret>,
    /// Verify the certificate of the server.
    pub verify: bool,
    /// Base name given to the command.
    pub base: Option<String>,
    /// Time that the connection and each operation may take.
    pub timeout: Duration,
}

/// Creates the error of an unsupported setting with the fix.
fn unsupported(what: &str, fix: &str) -> Error {
    Error::new(ErrorCode::Unsupported, format!("{what}; {fix}")).with_help("help directory.find")
}

impl Settings {
    /// Settings for `server` with the defaults of the catalog: LDAPS,
    /// automatic authentication, a verified certificate.
    #[must_use]
    pub fn new(server: &str) -> Self {
        Self {
            server: server.to_owned(),
            tls: Tls::Ldaps,
            auth: Auth::Auto,
            bind_user: None,
            bind_password: None,
            verify: true,
            base: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// The URL of the server: the server as written when it has a scheme,
    /// otherwise `ldaps://host` or `ldap://host` by the transport security.
    ///
    /// ```
    /// use nurt_directory::settings::{Settings, Tls};
    ///
    /// let mut settings = Settings::new("dc1.corp.example");
    /// assert_eq!(settings.url(), "ldaps://dc1.corp.example");
    /// settings.tls = Tls::StartTls;
    /// assert_eq!(settings.url(), "ldap://dc1.corp.example");
    /// assert_eq!(Settings::new("ldaps://dc1:3269").url(), "ldaps://dc1:3269");
    /// ```
    /// The example shows the use of `url`.
    #[must_use]
    pub fn url(&self) -> String {
        if self.server.contains("://") {
            return self.server.clone();
        }
        match self.tls {
            Tls::Ldaps => format!("ldaps://{}", self.server),
            Tls::StartTls | Tls::None => format!("ldap://{}", self.server),
        }
    }

    /// The host name of the server, for the Kerberos service name.
    ///
    /// ```
    /// use nurt_directory::settings::Settings;
    ///
    /// assert_eq!(Settings::new("ldaps://dc1.corp.example:636").host(), "dc1.corp.example");
    /// assert_eq!(Settings::new("dc1:389").host(), "dc1");
    /// ```
    /// The example shows the use of `host`.
    #[must_use]
    pub fn host(&self) -> String {
        let without_scheme = self
            .server
            .split_once("://")
            .map_or(self.server.as_str(), |(_, rest)| rest);
        let authority = without_scheme.split('/').next().unwrap_or(without_scheme);
        authority
            .rsplit_once(':')
            .map_or(authority, |(host, _)| host)
            .trim_matches(['[', ']'])
            .to_owned()
    }

    /// Whether the connection is encrypted, so that a password may be sent.
    #[must_use]
    pub fn secure(&self) -> bool {
        self.tls != Tls::None || self.server.starts_with("ldaps://")
    }

    /// Chooses the authentication: the one that the call names, or for
    /// `auto` Kerberos without a password and a bind with the password
    /// otherwise.
    ///
    /// # Errors
    ///
    /// `E_UNSUPPORTED` when this build lacks the method, `E_MISSING_PARAM`
    /// when the method needs a name and a password that the call does not
    /// give, and `E_INVALID_VALUE` for a simple bind without transport
    /// security.
    pub fn choose_auth(&self) -> Result<Auth> {
        let credentials = self.bind_user.is_some() && self.bind_password.is_some();
        let chosen = match self.auth {
            Auth::Auto if credentials => Auth::Simple,
            Auth::Auto if KERBEROS_AVAILABLE => Auth::Kerberos,
            Auth::Auto => {
                return Err(Error::new(
                    ErrorCode::MissingParam,
                    "the call has no credentials and this build has no Kerberos; give `bind_user` and `bind_password`",
                )
                .with_help("help directory.find"));
            }
            other => other,
        };
        match chosen {
            Auth::Kerberos if !KERBEROS_AVAILABLE => Err(unsupported(
                "Kerberos is not built into this program",
                "use `auth: simple` over LDAPS with `bind_user` and `bind_password`, or a build with the feature `gssapi`",
            )),
            Auth::Ntlm if !NTLM_AVAILABLE => Err(unsupported(
                "NTLM is not built into this program",
                "use `auth: simple` over LDAPS with `bind_user` and `bind_password`, or `auth: kerberos`",
            )),
            Auth::Simple | Auth::Ntlm if !credentials => Err(Error::new(
                ErrorCode::MissingParam,
                "this authentication needs `bind_user` and `bind_password` (or NURT_DIRECTORY_USER and NURT_DIRECTORY_PASSWORD)",
            )),
            Auth::Simple if !self.secure() => Err(Error::new(
                ErrorCode::InvalidValue,
                "a simple bind sends the password as it is; use `tls: ldaps` or `tls: starttls`",
            )),
            other => Ok(other),
        }
    }

    /// The link that a log entry keeps for an undo.
    #[must_use]
    pub fn link(&self, auth: Auth) -> Link {
        Link {
            server: self.server.clone(),
            tls: self.tls.as_str().to_owned(),
            auth: auth.as_str().to_owned(),
            bind_user: self.bind_user.clone(),
            verify: self.verify,
            base: self.base.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates settings with credentials for the server for the tests.
    fn with_credentials(server: &str) -> Settings {
        let mut settings = Settings::new(server);
        settings.bind_user = Some("CN=admin,DC=x".to_owned());
        settings.bind_password = Some(Secret::new("pw"));
        settings
    }

    /// Covers the case: the url follows the transport security.
    #[test]
    fn the_url_follows_the_transport_security() {
        let mut settings = Settings::new("dc1");
        assert_eq!(settings.url(), "ldaps://dc1");
        settings.tls = Tls::None;
        assert_eq!(settings.url(), "ldap://dc1");
        assert!(!settings.secure());
        assert!(Settings::new("ldaps://dc1").secure());
    }

    /// Covers the case: the host is taken from every form of the server.
    #[test]
    fn the_host_is_taken_from_every_form_of_the_server() {
        assert_eq!(Settings::new("dc1").host(), "dc1");
        assert_eq!(Settings::new("ldap://dc1.x:389/").host(), "dc1.x");
        assert_eq!(Settings::new("[::1]:636").host(), "::1");
    }

    /// Covers the case: a password and tls choose a simple bind.
    #[test]
    fn a_password_and_tls_choose_a_simple_bind() {
        let settings = with_credentials("dc1");
        assert_eq!(settings.choose_auth().unwrap(), Auth::Simple);
    }

    /// Covers the case: a simple bind without tls is refused.
    #[test]
    fn a_simple_bind_without_tls_is_refused() {
        let mut settings = with_credentials("dc1");
        settings.tls = Tls::None;
        settings.auth = Auth::Simple;
        assert_eq!(
            settings.choose_auth().unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: a bind without credentials is refused.
    #[test]
    fn a_bind_without_credentials_is_refused() {
        let mut settings = Settings::new("dc1");
        settings.auth = Auth::Simple;
        assert_eq!(
            settings.choose_auth().unwrap_err().code(),
            ErrorCode::MissingParam
        );
    }

    /// Covers the case: the password is never in the debug output.
    #[test]
    fn the_password_is_never_in_the_debug_output() {
        let settings = with_credentials("dc1");
        assert!(!format!("{settings:?}").contains("\"pw\""));
        assert!(format!("{settings:?}").contains("hidden"));
    }

    /// Covers the case: the link keeps the chosen mode and no password.
    #[test]
    fn the_link_keeps_the_chosen_mode_and_no_password() {
        let settings = with_credentials("dc1");
        let link = settings.link(Auth::Simple);
        assert_eq!(link.auth, "simple");
        assert_eq!(link.bind_user.as_deref(), Some("CN=admin,DC=x"));
        assert!(!link.to_json().contains("pw"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
