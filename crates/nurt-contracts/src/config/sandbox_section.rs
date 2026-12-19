// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::config::sandbox_section
// Responsibility:   The section `[sandbox]` of the configuration: layers of copy-on-write runs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Section `[sandbox]`: runs of `run` in a copy-on-write layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct SandboxConfig {
    /// Key `sandbox.enabled`: `false` turns the layers off, and `run` with
    /// `sandbox` fails with `E_UNSUPPORTED` with the reason `disabled`.
    /// Default `false` until the layers are complete.
    pub enabled: bool,
    /// Key `sandbox.mode`: how a layer is built. Default `auto`.
    pub mode: SandboxMode,
    /// Key `sandbox.net`: network of a program in a layer. Default `block`.
    pub net: SandboxNet,
    /// Key `sandbox.identity`: identity of a program in a layer. Default
    /// `user`.
    pub identity: SandboxIdentity,
    /// Key `sandbox.store`: where the writes of a layer are kept. Default
    /// `memory`.
    pub store: SandboxStore,
    /// Key `sandbox.store_dir`: directory of the stores on disk, used only
    /// with `store = "disk"`; it must lie on a file system that no layer
    /// covers. Default empty.
    pub store_dir: String,
    /// Key `sandbox.max_size`: largest size of the writes of one layer; the
    /// program gets `ENOSPC` above it. Default `2gib`.
    pub max_size: SizeSetting,
    /// Key `sandbox.max_entries`: largest number of changed entries of one
    /// layer after the export. Default `500000`.
    pub max_entries: u64,
    /// Key `sandbox.max_events`: largest number of process and network
    /// events kept before they are counted only. Default `50000`.
    pub max_events: u64,
    /// Key `sandbox.export_timeout`: time for the export of a layer after
    /// the program ends. Default `120s`.
    pub export_timeout: DurationSetting,
    /// Key `sandbox.retention`: how long committed, discarded, failed and
    /// lost layers are kept. Default `24h`.
    pub retention: DurationSetting,
    /// Key `sandbox.pending_max_age`: how long layers waiting for a commit
    /// are kept. Default `7d`.
    pub pending_max_age: DurationSetting,
    /// Key `sandbox.store_max_size`: largest size of all stores; above it a
    /// new layer fails with `E_LIMIT`. Default `8gib`.
    pub store_max_size: SizeSetting,
    /// Key `sandbox.max_layers`: largest number of kept layers. Default
    /// `64`.
    pub max_layers: u32,
    /// Key `sandbox.hardening`: profile of the limits of system calls and
    /// capabilities. Default `default`.
    pub hardening: SandboxHardening,
    /// Key `sandbox.unsupported_fs`: behaviour on a file system that cannot
    /// carry a layer (FUSE, CIFS, ecryptfs, 9p). Default `readonly`.
    pub unsupported_fs: SandboxUnsupportedFs,
    /// Key `sandbox.mask`: paths replaced by an empty entry that cannot be
    /// written. Default the sockets of system services.
    pub mask: Vec<String>,
    /// Key `sandbox.diff_max_bytes`: largest file for which a text
    /// difference is computed. Default `1mib`.
    pub diff_max_bytes: SizeSetting,
    /// Key `sandbox.diff_exclude`: patterns of files whose report gives only
    /// hashes. Default the patterns of secrets.
    pub diff_exclude: Vec<String>,
    /// Key `sandbox.observe`: which system calls of a layer are recorded.
    /// Default `all`.
    pub observe: SandboxObserve,
    /// Key `sandbox.kill_on_exit`: the remaining processes of a layer end
    /// when its main program ends. Default `true`.
    pub kill_on_exit: bool,
}

impl Default for SandboxConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            enabled: false,
            mode: SandboxMode::default(),
            net: SandboxNet::default(),
            identity: SandboxIdentity::default(),
            store: SandboxStore::default(),
            store_dir: String::new(),
            max_size: SizeSetting::from_bytes(2 << 30),
            max_entries: 500_000,
            max_events: 50_000,
            export_timeout: DurationSetting::from_secs(120),
            retention: DurationSetting::from_secs(24 * 3600),
            pending_max_age: DurationSetting::from_secs(7 * 24 * 3600),
            store_max_size: SizeSetting::from_bytes(8 << 30),
            max_layers: 64,
            hardening: SandboxHardening::default(),
            unsupported_fs: SandboxUnsupportedFs::default(),
            mask: strings(&[
                "/run/docker.sock",
                "/var/run/docker.sock",
                "/run/containerd/containerd.sock",
                "/run/podman/podman.sock",
                "/run/dbus/system_bus_socket",
                "/run/systemd/private",
                "/run/snapd.socket",
            ]),
            diff_max_bytes: SizeSetting::from_bytes(1 << 20),
            diff_exclude: strings(&[
                "**/.env",
                "**/.env.*",
                "**/*.pem",
                "**/*.key",
                "**/id_rsa*",
                "**/id_ed25519*",
                "**/.netrc",
                "/etc/shadow",
                "/etc/gshadow",
            ]),
            observe: SandboxObserve::default(),
            kill_on_exit: true,
        }
    }
}

/// How a layer is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SandboxMode {
    /// `identity` for the administrator, otherwise `rootless`, otherwise
    /// `fuse` when `fuse-overlayfs` is installed.
    #[default]
    Auto,
    /// User namespace with the identity of the account mapped.
    Rootless,
    /// Mount namespace of the administrator with the real identities.
    Identity,
    /// `fuse-overlayfs` in a user namespace.
    Fuse,
}

/// Network of a program in a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SandboxNet {
    /// Own network namespace with the loopback interface only; attempts to
    /// connect are recorded and fail.
    #[default]
    Block,
    /// Real network; attempts to connect are recorded and pass.
    Log,
    /// Real network without recording.
    Allow,
}

/// Identity of a program in a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SandboxIdentity {
    /// The identifier of the calling account.
    #[default]
    User,
    /// Identifier 0 inside the user namespace.
    Root,
}

/// Where the writes of a layer are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SandboxStore {
    /// A memory file system bounded by `sandbox.max_size`.
    #[default]
    Memory,
    /// A directory below `sandbox.store_dir`.
    Disk,
}

/// Profile of the limits of system calls and capabilities of a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SandboxHardening {
    /// The calls that change the kernel or other namespaces are denied.
    #[default]
    Default,
    /// The default profile and the calls of debugging and of new
    /// namespaces.
    Strict,
    /// Only the calls that would leave the layer are denied.
    Relaxed,
}

/// Behaviour on a file system that cannot carry a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SandboxUnsupportedFs {
    /// The file system is visible and cannot be written.
    #[default]
    Readonly,
    /// Writes reach the real file system and are reported as such.
    Passthrough,
    /// The run fails with `E_UNSUPPORTED`.
    Fail,
}

/// Which system calls of a layer are recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SandboxObserve {
    /// Starts of programs and attempts to connect.
    #[default]
    All,
    /// Attempts to connect only.
    Network,
    /// Nothing; the network namespace still blocks the network.
    None,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
