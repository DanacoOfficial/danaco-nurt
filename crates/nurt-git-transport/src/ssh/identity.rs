// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-transport::ssh::identity
// Responsibility:   Client keys: private key files and the SSH agent.
// Dependencies:     nurt_contracts, russh
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Client keys: private key files and the SSH agent.
//!
//! The order of attempts follows OpenSSH: keys held by the agent come first
//! (with `IdentitiesOnly`, only those that correspond to a configured key
//! file), then key files the agent does not hold. Keys protected by a
//! passphrase are used through the agent or with the passphrase read from
//! the file named by `NURT_SSH_KEY_PASSPHRASE_FILE`; no terminal prompt is
//! shown. Security keys (`sk-*` algorithms) need a hardware token and are
//! not supported.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::{PrivateKey, PublicKey};

use super::config::AgentSetting;

/// Agent connection with the stream type erased.
pub(crate) type Agent = AgentClient<Box<dyn AgentStream + Send + Unpin + 'static>>;

/// Named pipe of the OpenSSH agent on Windows.
#[cfg(windows)]
const WINDOWS_AGENT_PIPE: &str = r"\\.\pipe\openssh-ssh-agent";

/// Permission bits that must be clear on the passphrase file.
#[cfg(unix)]
const GROUP_OTHER_BITS: u32 = 0o077;

/// A configured private key file.
#[derive(Debug, Clone)]
pub(crate) struct KeyFile {
    pub(crate) path: PathBuf,
    pub(crate) public: Option<PublicKey>,
    pub(crate) state: KeyState,
}

/// Usability of a key file.
#[derive(Debug, Clone)]
pub(crate) enum KeyState {
    /// The private key is available.
    Ready(Arc<PrivateKey>),
    /// The key is protected by a passphrase that is not available.
    Locked,
    /// The key cannot be used; the text says why.
    Unsupported(String),
}

/// A key to offer to the server.
#[derive(Debug, Clone)]
pub(crate) enum Credential {
    /// A key held by the agent.
    Agent { key: PublicKey, comment: String },
    /// A key read from a file.
    File { path: PathBuf, key: Arc<PrivateKey> },
}

impl Credential {
    /// Public key offered to the server.
    pub(crate) fn public_key(&self) -> &PublicKey {
        match self {
            Self::Agent { key, .. } => key,
            Self::File { key, .. } => key.public_key(),
        }
    }

    /// Description of the source without secrets, for error details.
    pub(crate) fn describe(&self) -> String {
        let fingerprint = super::known_hosts::fingerprint(self.public_key());
        match self {
            Self::Agent { comment, .. } if comment.is_empty() => format!("agent {fingerprint}"),
            Self::Agent { comment, .. } => format!("agent {fingerprint} ({comment})"),
            Self::File { path, .. } => format!("{} {fingerprint}", path.display()),
        }
    }
}

/// Keys to offer and keys that could not be used.
#[derive(Debug, Clone, Default)]
pub(crate) struct Identities {
    pub(crate) credentials: Vec<Credential>,
    pub(crate) locked: Vec<PathBuf>,
    pub(crate) unsupported: Vec<(PathBuf, String)>,
}

/// Reads a key file; `None` when the file does not exist.
pub(crate) fn load_key_file(path: &Path, passphrase: Option<&str>) -> Option<KeyFile> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut public_path = path.as_os_str().to_owned();
    public_path.push(".pub");
    let public = russh::keys::load_public_key(PathBuf::from(public_path)).ok();
    let state = match russh::keys::decode_secret_key(&text, None) {
        Ok(key) => KeyState::Ready(Arc::new(key)),
        Err(russh::keys::Error::KeyIsEncrypted) => match passphrase {
            Some(passphrase) => russh::keys::decode_secret_key(&text, Some(passphrase))
                .map_or(KeyState::Locked, |key| KeyState::Ready(Arc::new(key))),
            None => KeyState::Locked,
        },
        Err(err) => KeyState::Unsupported(err.to_string()),
    };
    let public = public.or_else(|| match &state {
        KeyState::Ready(key) => Some(key.public_key().clone()),
        _ => None,
    });
    let state = match &public {
        Some(key) if key.algorithm().as_str().starts_with("sk-") => {
            KeyState::Unsupported("security keys need a hardware token".to_owned())
        }
        _ => state,
    };
    // OpenSSH ignores a private key that other accounts can read.
    let state = if readable_by_others(path) {
        KeyState::Unsupported(
            "the key file is accessible by other users; restrict it with `chmod 600`".to_owned(),
        )
    } else {
        state
    };
    Some(KeyFile {
        path: path.to_path_buf(),
        public,
        state,
    })
}

/// Whether the group or other users have any access to `path`.
#[cfg(unix)]
fn readable_by_others(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & GROUP_OTHER_BITS != 0)
}

/// Permissions of key files are not checked where the platform has no
/// group and other bits.
#[cfg(not(unix))]
fn readable_by_others(_path: &Path) -> bool {
    false
}

/// Orders the keys as OpenSSH does.
pub(crate) fn plan(
    files: Vec<KeyFile>,
    agent_keys: Vec<(PublicKey, String)>,
    identities_only: bool,
) -> Identities {
    let mut identities = Identities::default();
    let mut files: Vec<Option<KeyFile>> = files.into_iter().map(Some).collect();
    for (key, comment) in agent_keys {
        let matching = files.iter_mut().find(|file| {
            file.as_ref()
                .and_then(|file| file.public.as_ref())
                .is_some_and(|public| public.key_data() == key.key_data())
        });
        match matching {
            Some(slot) => {
                *slot = None;
                identities
                    .credentials
                    .push(Credential::Agent { key, comment });
            }
            None if !identities_only => identities
                .credentials
                .push(Credential::Agent { key, comment }),
            None => {}
        }
    }
    for file in files.into_iter().flatten() {
        match file.state {
            KeyState::Ready(key) => identities.credentials.push(Credential::File {
                path: file.path,
                key,
            }),
            KeyState::Locked => identities.locked.push(file.path),
            KeyState::Unsupported(reason) => identities.unsupported.push((file.path, reason)),
        }
    }
    identities
}

/// Reads the first line of the passphrase file.
///
/// On Unix the account of the file must be the account of the home
/// directory, and the group and other accounts must have no access. Fails
/// with `E_GIT_AUTH` and problem `passphrase_file` when the file
/// cannot be read or other accounts can access it.
pub(crate) fn read_passphrase_file(path: &Path, home: &Path) -> Result<String> {
    let failure = |reason: String| {
        Error::new(
            ErrorCode::GitAuth,
            format!("passphrase file `{}` {reason}", path.display()),
        )
        .with_problem("passphrase_file")
    };
    let metadata =
        std::fs::metadata(path).map_err(|err| failure(format!("cannot be read: {err}")))?;
    check_permissions(path, &metadata, home).map_err(|reason| {
        failure(reason).with_fix(format!("run [\"chmod\", \"600\", \"{}\"]", path.display()))
    })?;
    let text =
        std::fs::read_to_string(path).map_err(|err| failure(format!("cannot be read: {err}")))?;
    Ok(text.lines().next().unwrap_or_default().to_owned())
}

/// Checks the permissions of the identity file.
#[cfg(unix)]
fn check_permissions(
    _path: &Path,
    metadata: &std::fs::Metadata,
    home: &Path,
) -> std::result::Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    if metadata.mode() & GROUP_OTHER_BITS != 0 {
        return Err("is accessible to other accounts; allow access to the owner only".to_owned());
    }
    let owner = std::fs::metadata(home).map(|home| home.uid()).ok();
    if owner.is_some_and(|owner| owner != metadata.uid()) {
        return Err("belongs to another account".to_owned());
    }
    Ok(())
}

/// Skips the permission check on this platform.
#[cfg(not(unix))]
fn check_permissions(
    _path: &Path,
    _metadata: &std::fs::Metadata,
    _home: &Path,
) -> std::result::Result<(), String> {
    Ok(())
}

/// Connects to the agent selected by `IdentityAgent`; `None` when no agent
/// is reachable.
pub(crate) async fn connect_agent(
    setting: &AgentSetting,
    auth_sock: Option<&Path>,
) -> Option<Agent> {
    let path = match setting {
        AgentSetting::Disabled => return None,
        AgentSetting::Path(path) => Some(path.as_path()),
        AgentSetting::Default => auth_sock,
    };
    connect_platform_agent(path).await
}

/// Connects to the agent of the platform.
#[cfg(unix)]
async fn connect_platform_agent(path: Option<&Path>) -> Option<Agent> {
    let client = AgentClient::connect_uds(path?).await.ok()?;
    Some(client.dynamic())
}

/// Connects to the agent over the named pipe.
#[cfg(windows)]
async fn connect_platform_agent(path: Option<&Path>) -> Option<Agent> {
    let pipe = path.map_or_else(
        || std::ffi::OsString::from(WINDOWS_AGENT_PIPE),
        |path| path.as_os_str().to_owned(),
    );
    if let Ok(client) = AgentClient::connect_named_pipe(&pipe).await {
        return Some(client.dynamic());
    }
    if path.is_some() {
        return None;
    }
    AgentClient::connect_pageant()
        .await
        .ok()
        .map(AgentClient::dynamic)
}

/// Returns none because the agent is not available on this platform.
#[cfg(not(any(unix, windows)))]
async fn connect_platform_agent(_path: Option<&Path>) -> Option<Agent> {
    None
}

/// Public keys held by the agent; certificates are skipped.
pub(crate) async fn agent_keys(agent: &mut Agent) -> Vec<(PublicKey, String)> {
    agent
        .request_identities()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|identity| match identity {
            russh::keys::agent::AgentIdentity::PublicKey { key, comment } => Some((key, comment)),
            russh::keys::agent::AgentIdentity::Certificate { .. } => None,
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/identity.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
