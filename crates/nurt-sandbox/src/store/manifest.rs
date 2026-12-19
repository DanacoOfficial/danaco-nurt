// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::store::manifest
// Responsibility:   The record of a layer in the format nurt-sandbox/1 and the states of a layer.
// Dependencies:     nurt_contracts, serde, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The record of a layer, `layer.json` of the format `nurt-sandbox/1`, and
//! the states of a layer.

use nurt_contracts::error::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};

/// Name and version of the format of the store.
pub const FORMAT: &str = "nurt-sandbox/1";

/// The state of a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerState {
    /// The store of the layer is being prepared.
    Creating,
    /// The program runs in the layer.
    Running,
    /// The changes of the layer are being exported.
    Exporting,
    /// The changes wait for a commit or a discard.
    Pending,
    /// A part of the changes is committed.
    Partial,
    /// Every change is committed.
    Committed,
    /// The layer was discarded.
    Discarded,
    /// The layer could not run or export.
    Failed,
    /// The process that held the layer ended while it ran or exported.
    Lost,
}

impl LayerState {
    /// Every state, in the order of the life of a layer.
    pub const ALL: [Self; 9] = [
        Self::Creating,
        Self::Running,
        Self::Exporting,
        Self::Pending,
        Self::Partial,
        Self::Committed,
        Self::Discarded,
        Self::Failed,
        Self::Lost,
    ];

    /// Name of the state.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Creating => "creating",
            Self::Running => "running",
            Self::Exporting => "exporting",
            Self::Pending => "pending",
            Self::Partial => "partial",
            Self::Committed => "committed",
            Self::Discarded => "discarded",
            Self::Failed => "failed",
            Self::Lost => "lost",
        }
    }

    /// The state of the name `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.as_str() == name)
    }

    /// Whether a process holds the layer in this state.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Creating | Self::Running | Self::Exporting)
    }

    /// Whether the state is the end of the life of a layer.
    #[must_use]
    pub const fn is_final(self) -> bool {
        matches!(
            self,
            Self::Committed | Self::Discarded | Self::Failed | Self::Lost
        )
    }

    /// Whether a layer may move from this state to `next`.
    ///
    /// ```
    /// use nurt_sandbox::store::LayerState;
    ///
    /// assert!(LayerState::Running.may_become(LayerState::Exporting));
    /// assert!(LayerState::Pending.may_become(LayerState::Discarded));
    /// assert!(!LayerState::Committed.may_become(LayerState::Pending));
    /// ```
    /// The example shows the use of `may_become`.
    #[must_use]
    pub fn may_become(self, next: Self) -> bool {
        use LayerState::{
            Committed, Creating, Discarded, Exporting, Failed, Lost, Partial, Pending, Running,
        };
        match self {
            Creating => matches!(next, Running | Failed | Discarded),
            Running => matches!(next, Exporting | Failed | Lost),
            Exporting => matches!(next, Pending | Failed | Lost),
            Pending => matches!(next, Running | Partial | Committed | Discarded),
            Partial => matches!(next, Partial | Committed | Discarded),
            Failed | Lost => next == Discarded,
            Committed | Discarded => false,
        }
    }
}

/// One run of a program in a layer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerRun {
    /// The program and its arguments.
    pub command: Vec<String>,
    /// Exit code of the program.
    pub exit_code: Option<i32>,
    /// Signal that ended the program.
    pub signal: Option<i32>,
    /// Start, in nanoseconds since the Unix epoch.
    pub started_ns: i64,
    /// End, in nanoseconds since the Unix epoch.
    pub finished_ns: Option<i64>,
    /// Number of processes of the run.
    pub processes: u64,
}

/// The counts of the changes of a layer, from its export.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerCounts {
    /// Every changed entry.
    pub entries: u64,
    /// Created entries.
    pub created: u64,
    /// Entries with a changed content.
    pub modified: u64,
    /// Deleted entries.
    pub deleted: u64,
    /// Entries with changed attributes only.
    pub attributes: u64,
    /// New hard links.
    pub links: u64,
    /// Entries that conflicted with the system at the last check.
    pub conflicts: u64,
    /// Recorded processes.
    pub processes: u64,
    /// Recorded attempts to connect.
    pub net_attempts: u64,
}

/// The record of a layer, `layer.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerManifest {
    /// The format, [`FORMAT`]; the first field of the file.
    pub format: String,
    /// The identifier `sb<N>`.
    pub id: String,
    /// The state.
    pub state: LayerState,
    /// The session that created the layer.
    #[serde(default)]
    pub session: Option<String>,
    /// Creation, in nanoseconds since the Unix epoch.
    pub created_ns: i64,
    /// The end of the last run, in nanoseconds since the Unix epoch.
    #[serde(default)]
    pub finished_ns: Option<i64>,
    /// The mode: `rootless`, `identity` or `rootless_fuse`.
    pub mode: String,
    /// The identity of the program: `user` or `root`.
    pub identity: String,
    /// The network: `block`, `log` or `allow`.
    pub net: String,
    /// The store of the writes: `memory` or `disk`.
    pub store: String,
    /// The layer runs with elevated rights.
    #[serde(default)]
    pub elevated: bool,
    /// The mechanism of the elevation.
    #[serde(default)]
    pub backend: Option<String>,
    /// Numeric user of the account that created the layer.
    #[serde(default)]
    pub uid: Option<u32>,
    /// Numeric group of the account that created the layer.
    #[serde(default)]
    pub gid: Option<u32>,
    /// The program of the first run and its arguments.
    #[serde(default)]
    pub command: Vec<String>,
    /// The working directory of the first run.
    #[serde(default)]
    pub cwd: String,
    /// The largest size of the writes, in bytes.
    pub limit: u64,
    /// The size of the writes, in bytes.
    #[serde(default)]
    pub used: u64,
    /// Numbers of overlays, read-only mounts and hidden paths.
    #[serde(default)]
    pub mounts_overlaid: u64,
    /// Number of mounts shown read-only.
    #[serde(default)]
    pub mounts_readonly: u64,
    /// Number of hidden paths and mounts.
    #[serde(default)]
    pub mounts_hidden: u64,
    /// The runs of programs in the layer.
    #[serde(default)]
    pub runs: Vec<LayerRun>,
    /// The counts of the changes.
    #[serde(default)]
    pub counts: LayerCounts,
    /// Number of the log entry of the last commit.
    #[serde(default)]
    pub committed_op: Option<u64>,
    /// Short notes, such as `proc_fallback`.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Largest size of `layer.json`, in bytes.
pub const MAX_MANIFEST_BYTES: u64 = 4 << 20;

/// The error of a damaged store of the layer `id`.
pub(crate) fn corrupt(id: &str, why: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::SandboxCorrupt,
        format!("the store of the layer {id} is damaged: {why}; discard it with sandbox.discard {id}"),
    )
    .with_detail("id", serde_json::json!(id))
}

/// Whether `id` is an identifier of a layer: `sb` and a number without a
/// leading zero.
///
/// ```
/// use nurt_sandbox::store::is_layer_id;
///
/// assert!(is_layer_id("sb12"));
/// assert!(!is_layer_id("sb012"));
/// assert!(!is_layer_id("sb"));
/// assert!(!is_layer_id("sb1/x"));
/// ```
/// The example shows the use of `is_layer_id`.
#[must_use]
pub fn is_layer_id(id: &str) -> bool {
    id.strip_prefix("sb").is_some_and(|digits| {
        !digits.is_empty()
            && !digits.starts_with('0')
            && digits.len() <= 19
            && digits.bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// The number of the identifier `id`.
#[must_use]
pub fn layer_number(id: &str) -> Option<u64> {
    if is_layer_id(id) {
        id.strip_prefix("sb").and_then(|digits| digits.parse().ok())
    } else {
        None
    }
}

impl LayerManifest {
    /// Reads the record of the layer `id` from the bytes of `layer.json`.
    ///
    /// Fails with `E_SANDBOX_CORRUPT` when the bytes are not a record of the
    /// format [`FORMAT`] or name another layer: the program of the layer
    /// could reach its store, so every value is checked.
    pub fn read(id: &str, bytes: &[u8]) -> Result<Self> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|error| corrupt(id, format!("layer.json is not JSON: {error}")))?;
        let format = value.get("format").and_then(serde_json::Value::as_str);
        if format != Some(FORMAT) {
            return Err(corrupt(
                id,
                format!(
                    "layer.json has the format {}, not {FORMAT}",
                    format.unwrap_or("none")
                ),
            ));
        }
        let manifest: Self = serde_json::from_value(value)
            .map_err(|error| corrupt(id, format!("layer.json is not valid: {error}")))?;
        if manifest.id != id {
            return Err(corrupt(id, format!("layer.json names the layer {}", manifest.id)));
        }
        Ok(manifest)
    }

    /// The bytes of `layer.json`.
    ///
    /// Fails with `E_INTERNAL` when the record cannot be written as JSON.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|error| {
            Error::new(
                ErrorCode::Internal,
                format!("the record of the layer {} cannot be written: {error}", self.id),
            )
        })?;
        bytes.push(b'\n');
        Ok(bytes)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
