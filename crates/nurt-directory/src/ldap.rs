// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::ldap
// Responsibility:   The connection to an LDAP server: bind, paged searches, changes and the mapping of LDAP result codes to errors.
// Dependencies:     ldap3, nurt_contracts, rustls
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The connection to an LDAP server: bind, paged searches, changes and the
//! mapping of LDAP result codes to errors.
//!
//! TLS is Rustls with the certificates of the operating system. A search
//! runs with the paged-results control, so that a result larger than the
//! limit of the server (1000 entries in Active Directory) arrives complete.

use std::collections::HashSet;

use indexmap::IndexMap;
use ldap3::adapters::{Adapter, EntriesOnly, PagedResults};
use ldap3::controls::RawControl;
use ldap3::result::{LdapError, LdapResult};
use ldap3::{LdapConn, LdapConnSettings, Mod, Scope as LdapScope, SearchEntry, SearchOptions};
use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::model::{Directory, Entry, Modification, Scope, SearchRequest};
use crate::settings::{Auth, Secret, Settings, Tls};

/// Entries per page of a search.
const PAGE_SIZE: i32 = 500;

/// Longest text of the server that an error repeats, in characters.
const MAX_SERVER_TEXT: usize = 300;

/// Control that deletes an object together with everything below it.
const TREE_DELETE_CONTROL: &str = "1.2.840.113556.1.4.805";

/// An open connection to an LDAP server.
pub struct LdapDirectory {
    connection: LdapConn,
    context: Option<String>,
}

impl std::fmt::Debug for LdapDirectory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LdapDirectory")
            .field("context", &self.context)
            .finish_non_exhaustive()
    }
}

/// Installs the cryptographic provider of Rustls for the process unless one
/// is installed already, so that the TLS layer of the client never has to
/// choose between providers that other crates enable.
fn install_crypto_provider() {
    let _installed = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

fn server_text(result: &LdapResult) -> String {
    let text = result.text.trim();
    if text.is_empty() {
        String::new()
    } else {
        let shown: String = text.chars().take(MAX_SERVER_TEXT).collect();
        format!(": {shown}")
    }
}

/// The error for the result of an operation that the server refused.
fn result_error(result: &LdapResult) -> Error {
    let (code, what) = match result.rc {
        32 => (ErrorCode::NotFound, "no such object"),
        16 => (ErrorCode::NotFound, "no such attribute"),
        49 => (ErrorCode::Permission, "invalid credentials"),
        50 => (ErrorCode::Permission, "insufficient access rights"),
        68 => (ErrorCode::Exists, "the object already exists"),
        20 => (ErrorCode::Exists, "the attribute already has the value"),
        66 => (ErrorCode::InUse, "the object has objects below it"),
        53 => (
            ErrorCode::StageFailed,
            "the server is unwilling to perform the operation (a password needs TLS and must satisfy the password policy of the domain)",
        ),
        19 => (
            ErrorCode::InvalidValue,
            "the value violates a constraint of the directory",
        ),
        17 | 21 | 34 | 64 | 65 => (
            ErrorCode::InvalidValue,
            "the directory does not accept the attribute or its value",
        ),
        4 | 11 => (ErrorCode::Limit, "a limit of the server was exceeded"),
        3 => (ErrorCode::Timeout, "the time limit of the server passed"),
        51 | 52 | 81 | 91 => (ErrorCode::Network, "the directory is not available"),
        _ => (
            ErrorCode::StageFailed,
            "the directory refused the operation",
        ),
    };
    Error::new(
        code,
        format!("{what} (LDAP result {}){}", result.rc, server_text(result)),
    )
    .with_detail("ldap_result", serde_json::Value::from(result.rc))
}

/// The error for a failure of the client library.
fn failure(error: &LdapError) -> Error {
    match error {
        LdapError::LdapResult { result } => result_error(result),
        LdapError::Timeout { .. } => {
            Error::new(ErrorCode::Timeout, "the directory did not answer in time")
        }
        LdapError::Rustls { source } => Error::new(
            ErrorCode::Network,
            format!(
                "the TLS connection to the directory failed: {source}; check the certificate of the server, or use `verify_tls: false` for a test"
            ),
        ),
        LdapError::Io { source } => Error::new(
            ErrorCode::Network,
            format!("the connection to the directory failed: {source}"),
        ),
        other => Error::new(
            ErrorCode::Network,
            format!("the connection to the directory failed: {other}"),
        ),
    }
}

fn checked(result: ldap3::result::Result<LdapResult>) -> Result<()> {
    result
        .and_then(LdapResult::success)
        .map(|_| ())
        .map_err(|error| failure(&error))
}

#[cfg(any(windows, feature = "gssapi"))]
fn kerberos_bind(
    connection: &mut LdapConn,
    settings: &Settings,
) -> ldap3::result::Result<LdapResult> {
    connection.sasl_gssapi_bind(&settings.host())
}

#[cfg(not(any(windows, feature = "gssapi")))]
fn kerberos_bind(
    _connection: &mut LdapConn,
    _settings: &Settings,
) -> ldap3::result::Result<LdapResult> {
    Err(LdapError::Io {
        source: std::io::Error::other("Kerberos is not built into this program"),
    })
}

#[cfg(any(windows, feature = "ntlm"))]
fn ntlm_bind(
    connection: &mut LdapConn,
    user: &str,
    password: &str,
) -> ldap3::result::Result<LdapResult> {
    connection.sasl_ntlm_bind(user, password)
}

#[cfg(not(any(windows, feature = "ntlm")))]
fn ntlm_bind(
    _connection: &mut LdapConn,
    _user: &str,
    _password: &str,
) -> ldap3::result::Result<LdapResult> {
    Err(LdapError::Io {
        source: std::io::Error::other("NTLM is not built into this program"),
    })
}

fn bind(connection: &mut LdapConn, settings: &Settings, auth: Auth) -> Result<()> {
    let user = settings.bind_user.as_deref().unwrap_or_default();
    let password = settings
        .bind_password
        .as_ref()
        .map(Secret::expose)
        .unwrap_or_default();
    match auth {
        Auth::Simple => checked(connection.simple_bind(user, password)),
        Auth::Ntlm => checked(ntlm_bind(connection, user, password)),
        Auth::Kerberos => checked(kerberos_bind(connection, settings)),
        Auth::Auto => Err(Error::new(
            ErrorCode::StageFailed,
            "the authentication was not chosen before the bind",
        )),
    }
}

impl LdapDirectory {
    /// Connects to the server of `settings` and binds with `auth`.
    ///
    /// # Errors
    ///
    /// `E_NETWORK` when the server cannot be reached or the TLS handshake
    /// fails, `E_TIMEOUT` when the server does not answer in time,
    /// `E_PERMISSION` for credentials that the server rejects.
    pub fn connect(settings: &Settings, auth: Auth) -> Result<Self> {
        install_crypto_provider();
        let mut tuning = LdapConnSettings::new()
            .set_conn_timeout(settings.timeout)
            .set_no_tls_verify(!settings.verify);
        if settings.tls == Tls::StartTls && !settings.server.starts_with("ldaps://") {
            tuning = tuning.set_starttls(true);
        }
        let mut connection =
            LdapConn::with_settings(tuning, &settings.url()).map_err(|error| failure(&error))?;
        connection.with_timeout(settings.timeout);
        bind(&mut connection, settings, auth)?;
        Ok(Self {
            connection,
            context: None,
        })
    }
}

fn scope_of(scope: Scope) -> LdapScope {
    match scope {
        Scope::Base => LdapScope::Base,
        Scope::OneLevel => LdapScope::OneLevel,
        Scope::Subtree => LdapScope::Subtree,
    }
}

fn entry_of(found: SearchEntry) -> Entry {
    let mut names: Vec<&String> = found.attrs.keys().collect();
    names.sort();
    let mut attributes: IndexMap<String, Vec<Vec<u8>>> = IndexMap::new();
    for name in names {
        let values = found.attrs.get(name).map(|texts| {
            texts
                .iter()
                .map(|text| text.clone().into_bytes())
                .collect::<Vec<Vec<u8>>>()
        });
        if let Some(values) = values {
            attributes.insert(name.clone(), values);
        }
    }
    let mut binary: Vec<(&String, &Vec<Vec<u8>>)> = found.bin_attrs.iter().collect();
    binary.sort_by(|left, right| left.0.cmp(right.0));
    for (name, values) in binary {
        attributes.insert(name.clone(), values.clone());
    }
    Entry {
        dn: found.dn,
        attributes,
    }
}

fn values_set(values: &[Vec<u8>]) -> HashSet<Vec<u8>> {
    values.iter().cloned().collect()
}

impl Directory for LdapDirectory {
    fn naming_context(&mut self) -> Result<String> {
        if let Some(known) = &self.context {
            return Ok(known.clone());
        }
        let request = SearchRequest {
            base: String::new(),
            scope: Scope::Base,
            filter: "(objectClass=*)".to_owned(),
            attributes: vec![
                "defaultNamingContext".to_owned(),
                "namingContexts".to_owned(),
            ],
            limit: Some(1),
        };
        let entries = self.search(&request)?;
        let context = entries.first().and_then(|entry| {
            entry
                .text("defaultNamingContext")
                .or_else(|| entry.texts("namingContexts").into_iter().next())
        });
        match context {
            Some(name) => {
                self.context = Some(name.clone());
                Ok(name)
            }
            None => Err(Error::new(
                ErrorCode::NotFound,
                "the server names no default naming context; give `context`",
            )),
        }
    }

    fn search(&mut self, request: &SearchRequest) -> Result<Vec<Entry>> {
        let limit = request.limit.and_then(|count| usize::try_from(count).ok());
        if let Some(size) = request.limit.and_then(|count| i32::try_from(count).ok()) {
            self.connection
                .with_search_options(SearchOptions::new().sizelimit(size));
        }
        let adapters: Vec<Box<dyn Adapter<'_, _, _>>> = vec![
            Box::new(EntriesOnly::new()),
            Box::new(PagedResults::new(PAGE_SIZE)),
        ];
        let mut stream = self
            .connection
            .streaming_search_with(
                adapters,
                &request.base,
                scope_of(request.scope),
                &request.filter,
                request.attributes.clone(),
            )
            .map_err(|error| failure(&error))?;
        let mut found: Vec<Entry> = Vec::new();
        let mut stopped = false;
        loop {
            match stream.next() {
                Ok(Some(raw)) => {
                    if limit.is_none_or(|count| found.len() < count) {
                        found.push(entry_of(SearchEntry::construct(raw)));
                    }
                    if limit.is_some_and(|count| found.len() >= count) {
                        stopped = true;
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => return Err(failure(&error)),
            }
        }
        let identifier = stream.last_id();
        let result = stream.result();
        if stopped {
            let _abandoned = self.connection.abandon(identifier);
            if matches!(result.rc, 0 | 4 | 88) {
                return Ok(found);
            }
        } else if limit.is_some() && result.rc == 4 {
            return Ok(found);
        }
        result.success().map_err(|error| failure(&error))?;
        Ok(found)
    }

    fn add(&mut self, dn: &str, attributes: &[(String, Vec<Vec<u8>>)]) -> Result<()> {
        let converted: Vec<(Vec<u8>, HashSet<Vec<u8>>)> = attributes
            .iter()
            .map(|(name, values)| (name.clone().into_bytes(), values_set(values)))
            .collect();
        checked(self.connection.add(dn, converted))
    }

    fn modify(&mut self, dn: &str, changes: &[Modification]) -> Result<()> {
        let converted: Vec<Mod<Vec<u8>>> = changes
            .iter()
            .map(|change| match change {
                Modification::Add(name, values) => {
                    Mod::Add(name.clone().into_bytes(), values_set(values))
                }
                Modification::Delete(name, values) => {
                    Mod::Delete(name.clone().into_bytes(), values_set(values))
                }
                Modification::Replace(name, values) => {
                    Mod::Replace(name.clone().into_bytes(), values_set(values))
                }
            })
            .collect();
        checked(self.connection.modify(dn, converted))
    }

    fn rename(&mut self, dn: &str, rdn: &str, new_parent: Option<&str>) -> Result<()> {
        checked(self.connection.modifydn(dn, rdn, true, new_parent))
    }

    fn delete(&mut self, dn: &str, subtree: bool) -> Result<()> {
        if subtree {
            self.connection.with_controls(RawControl {
                ctype: TREE_DELETE_CONTROL.to_owned(),
                crit: true,
                val: None,
            });
        }
        checked(self.connection.delete(dn))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(rc: u32, text: &str) -> LdapResult {
        LdapResult {
            rc,
            matched: String::new(),
            text: text.to_owned(),
            refs: Vec::new(),
            ctrls: Vec::new(),
        }
    }

    #[test]
    fn result_codes_map_to_error_codes() {
        let cases = [
            (32, ErrorCode::NotFound),
            (49, ErrorCode::Permission),
            (50, ErrorCode::Permission),
            (68, ErrorCode::Exists),
            (66, ErrorCode::InUse),
            (53, ErrorCode::StageFailed),
            (19, ErrorCode::InvalidValue),
            (4, ErrorCode::Limit),
            (81, ErrorCode::Network),
            (2, ErrorCode::StageFailed),
        ];
        for (rc, expected) in cases {
            assert_eq!(result_error(&result(rc, "")).code(), expected, "rc {rc}");
        }
    }

    #[test]
    fn the_text_of_the_server_is_kept_and_bounded() {
        let long = "x".repeat(1_000);
        let message = result_error(&result(53, &long)).to_string();
        assert!(message.contains("LDAP result 53"));
        assert!(message.len() < 700);
        let short = result_error(&result(32, "0000208D: NameErr")).to_string();
        assert!(short.contains("0000208D: NameErr"));
    }

    #[test]
    fn entries_keep_text_and_binary_values() {
        let mut found = SearchEntry {
            dn: "CN=a,DC=b".to_owned(),
            attrs: std::collections::HashMap::new(),
            bin_attrs: std::collections::HashMap::new(),
        };
        found
            .attrs
            .insert("sAMAccountName".to_owned(), vec!["a".to_owned()]);
        found
            .bin_attrs
            .insert("objectGUID".to_owned(), vec![vec![1, 2, 3]]);
        let entry = entry_of(found);
        assert_eq!(entry.text("samaccountname").as_deref(), Some("a"));
        assert_eq!(entry.values("objectGUID").unwrap()[0], [1, 2, 3]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
