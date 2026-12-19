// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::config::remote_section
// Responsibility:   The section `[remote]` of the configuration: the engine of `remote.run` on another host.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Section `[remote]`: the engine of `remote.run` on another host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct RemoteConfig {
    /// Key `remote.engine`, variable `NURT_REMOTE_ENGINE`: how `remote.run`
    /// gets an engine on the host when the call names none. Default `auto`.
    pub engine: RemoteEngine,
    /// Key `remote.engine_dir`, variable `NURT_REMOTE_ENGINE_DIR`: local
    /// directory with the release archives `nurt-<version>-<target>.tar.gz`
    /// and their `checksums.txt`, the source of a temporary engine for a host
    /// whose target the running program does not serve. Default empty.
    pub engine_dir: String,
    /// Key `remote.engine_max_bytes`: largest temporary engine after
    /// unpacking. Default `128mib`.
    pub engine_max_bytes: SizeSetting,
    /// Key `remote.stale_after`: age after which an upload removes the
    /// abandoned temporary directories of the account on the host. Default
    /// `1h`.
    pub stale_after: DurationSetting,
}

impl Default for RemoteConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            engine: RemoteEngine::default(),
            engine_dir: String::new(),
            engine_max_bytes: SizeSetting::from_bytes(128 << 20),
            stale_after: DurationSetting::from_secs(3600),
        }
    }
}

/// How `remote.run` gets an engine on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RemoteEngine {
    /// The installed `nurt`, or a temporary engine when it is missing.
    #[default]
    Auto,
    /// The installed `nurt` only.
    Installed,
    /// Always a temporary engine.
    Upload,
}

impl RemoteEngine {
    /// Name of the mode.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Installed => "installed",
            Self::Upload => "upload",
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
