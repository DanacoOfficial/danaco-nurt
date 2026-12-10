// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::link
// Responsibility:   The connection parameters that a log entry keeps so that an undo reaches the same directory, and the marker of the entry.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The connection parameters that a log entry keeps so that an undo
//! reaches the same directory, and the marker of the entry.
//!
//! A password is never kept. The program that undoes a change reads the
//! password from the environment variable `NURT_DIRECTORY_PASSWORD` or uses
//! the credentials of the signed-in user (Kerberos), as the original call did.

use nurt_contracts::report::{Irreversible, IrreversibleEntry};

/// Prefix of the `detail` of the marker of a directory change.
pub const MARKER_PREFIX: &str = "directory:";

/// Values of `tls` that a program can name.
const TLS_MODES: [&str; 3] = ["ldaps", "starttls", "none"];

/// Values of `auth` that a program can name after the choice was made.
const AUTH_MODES: [&str; 3] = ["simple", "kerberos", "ntlm"];

/// How a command reached the directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Server, as a host name or an LDAP URL.
    pub server: String,
    /// Transport security: `ldaps`, `starttls` or `none`.
    pub tls: String,
    /// Authentication: `simple`, `kerberos` or `ntlm`.
    pub auth: String,
    /// Name of the account that bound, for the simple and NTLM binds.
    pub bind_user: Option<String>,
    /// The certificate of the server was verified.
    pub verify: bool,
    /// Base name given to the command.
    pub base: Option<String>,
}

/// Text of a value as a quoted text of the language; `None` when the value
/// has a control character, which has no written form.
///
/// ```
/// use nurt_directory::link::quoted;
///
/// assert_eq!(quoted("CN=a\\, b").unwrap(), "\"CN=a\\\\, b\"");
/// assert!(quoted("a\nb").is_none());
/// ```
/// The example shows the use of `quoted`.
#[must_use]
pub fn quoted(text: &str) -> Option<String> {
    if text.chars().any(char::is_control) {
        return None;
    }
    Some(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

impl Link {
    /// The link as a JSON document, for the marker.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut map = serde_json::Map::new();
        map.insert(
            "server".to_owned(),
            serde_json::Value::from(self.server.as_str()),
        );
        map.insert("tls".to_owned(), serde_json::Value::from(self.tls.as_str()));
        map.insert(
            "auth".to_owned(),
            serde_json::Value::from(self.auth.as_str()),
        );
        if let Some(user) = &self.bind_user {
            map.insert(
                "bind_user".to_owned(),
                serde_json::Value::from(user.as_str()),
            );
        }
        map.insert("verify".to_owned(), serde_json::Value::from(self.verify));
        if let Some(base) = &self.base {
            map.insert("base".to_owned(), serde_json::Value::from(base.as_str()));
        }
        serde_json::Value::Object(map).to_string()
    }

    /// The link of a JSON document written by [`Link::to_json`]; `None` when
    /// the document is not valid or names a mode that no program can write.
    #[must_use]
    pub fn from_json(text: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        let text_of = |key: &str| value.get(key).and_then(serde_json::Value::as_str);
        let tls = text_of("tls")?;
        let auth = text_of("auth")?;
        if !TLS_MODES.contains(&tls) || !AUTH_MODES.contains(&auth) {
            return None;
        }
        Some(Self {
            server: text_of("server")?.to_owned(),
            tls: tls.to_owned(),
            auth: auth.to_owned(),
            bind_user: text_of("bind_user").map(str::to_owned),
            verify: value
                .get("verify")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true),
            base: text_of("base").map(str::to_owned),
        })
    }

    /// The named parameters that reach the same directory, each preceded by a
    /// space; `None` when a value cannot be written in a program.
    ///
    /// ```
    /// use nurt_directory::link::Link;
    ///
    /// let link = Link {
    ///     server: "dc1.corp.example".to_owned(),
    ///     tls: "ldaps".to_owned(),
    ///     auth: "kerberos".to_owned(),
    ///     bind_user: None,
    ///     verify: true,
    ///     base: None,
    /// };
    /// assert_eq!(
    ///     link.parameters().unwrap(),
    ///     " server: \"dc1.corp.example\" tls: ldaps auth: kerberos"
    /// );
    /// ```
    /// The example shows the use of `parameters`.
    #[must_use]
    pub fn parameters(&self) -> Option<String> {
        let mut text = format!(
            " server: {} tls: {} auth: {}",
            quoted(&self.server)?,
            self.tls,
            self.auth
        );
        if let Some(user) = &self.bind_user {
            text.push_str(&format!(" bind_user: {}", quoted(user)?));
        }
        if !self.verify {
            text.push_str(" verify_tls: false");
        }
        if let Some(base) = &self.base {
            text.push_str(&format!(" context: {}", quoted(base)?));
        }
        Some(text)
    }
}

/// The marker that opens the log entry of a change of the directory; the
/// engine removes it when it derives the inverse from the recorded states.
#[must_use]
pub fn marker(command: &str, target: &str, link: &Link) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.path = Some(target.to_owned());
    entry.detail = Some(format!("{MARKER_PREFIX}{command}:{}", link.to_json()));
    entry
}

/// Whether `entry` is the marker of a directory change.
#[must_use]
pub fn is_marker(entry: &IrreversibleEntry) -> bool {
    entry.reason == Irreversible::ExternalEffect
        && entry
            .detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with(MARKER_PREFIX))
}

/// The command and the link of a marker.
#[must_use]
pub fn read_marker(entry: &IrreversibleEntry) -> Option<(String, Link)> {
    let detail = entry.detail.as_deref()?.strip_prefix(MARKER_PREFIX)?;
    let (command, json) = detail.split_once(':')?;
    Some((command.to_owned(), Link::from_json(json)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates the link used by the tests.
    fn link() -> Link {
        Link {
            server: "ldaps://dc1.corp.example:636".to_owned(),
            tls: "ldaps".to_owned(),
            auth: "simple".to_owned(),
            bind_user: Some("CN=admin,DC=corp,DC=example".to_owned()),
            verify: false,
            base: Some("DC=corp,DC=example".to_owned()),
        }
    }

    /// Covers the case: a link survives the marker.
    #[test]
    fn a_link_survives_the_marker() {
        let entry = marker("directory.modify", "directory:CN=a,DC=b", &link());
        assert!(is_marker(&entry));
        let (command, read) = read_marker(&entry).unwrap();
        assert_eq!(command, "directory.modify");
        assert_eq!(read, link());
    }

    /// Covers the case: parameters write every part of the link.
    #[test]
    fn parameters_write_every_part_of_the_link() {
        let text = link().parameters().unwrap();
        assert_eq!(
            text,
            " server: \"ldaps://dc1.corp.example:636\" tls: ldaps auth: simple bind_user: \"CN=admin,DC=corp,DC=example\" verify_tls: false context: \"DC=corp,DC=example\""
        );
    }

    /// Covers the case: unknown modes and control characters are refused.
    #[test]
    fn unknown_modes_and_control_characters_are_refused() {
        let bad = r#"{"server":"x","tls":"rot13","auth":"simple"}"#;
        assert!(Link::from_json(bad).is_none());
        let mut with_newline = link();
        with_newline.server = "a\nb".to_owned();
        assert!(with_newline.parameters().is_none());
    }

    /// Covers the case: a marker of another kind is not ours.
    #[test]
    fn a_marker_of_another_kind_is_not_ours() {
        let mut other = IrreversibleEntry::new(Irreversible::ExternalEffect);
        other.detail = Some("admin:firewall.allow".to_owned());
        assert!(!is_marker(&other));
        assert!(read_marker(&other).is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
