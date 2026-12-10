// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::config::part_two
// Responsibility:   Second part of config: the items that follow the first part
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Section `[git.hooks]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitHooksConfig {
    /// Key `git.hooks.timeout`: time limit of a repository hook. Default
    /// `10m`.
    pub timeout: DurationSetting,
}

impl Default for GitHooksConfig {
    fn default() -> Self {
        Self {
            timeout: DurationSetting::from_secs(10 * 60),
        }
    }
}

/// Section `[git.ssh]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitSshConfig {
    /// Key `git.ssh.known_hosts`: verification of host keys (`strict` or
    /// `accept_new`). Default `strict`.
    pub known_hosts: KnownHosts,
    /// Key `git.ssh.identity_files`: private key files. Default empty: the
    /// standard identity files of the user.
    pub identity_files: Vec<String>,
}

/// Section `[git.signing]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitSigningConfig {
    /// Key `git.signing.key_file`: key file for signing commits when the
    /// repository configuration does not name one. Default none.
    pub key_file: Option<String>,
    /// Key `git.signing.openpgp_source`: the only holder of the secret key
    /// used for OpenPGP signatures (`gpg_agent` or `key_file`). Default none:
    /// gpg-agent first, then the key file.
    pub openpgp_source: Option<OpenPgpSource>,
}

/// Section `[git.checkpoint]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitCheckpointConfig {
    /// Key `git.checkpoint.keep`: checkpoints kept per repository. Default
    /// `50`.
    pub keep: u32,
}

impl Default for GitCheckpointConfig {
    fn default() -> Self {
        Self { keep: 50 }
    }
}

/// Section `[git.status]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitStatusConfig {
    /// Key `git.status.limit`: entries listed by `git.status` before paging.
    /// Default `200`.
    pub limit: u32,
}

impl Default for GitStatusConfig {
    fn default() -> Self {
        Self { limit: 200 }
    }
}

/// Section `[git.network]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitNetworkConfig {
    /// Key `git.network.timeout`: time limit of a network operation. Default
    /// `5m`.
    pub timeout: DurationSetting,
}

impl Default for GitNetworkConfig {
    fn default() -> Self {
        Self {
            timeout: DurationSetting::from_secs(5 * 60),
        }
    }
}

/// Section `[verify]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct VerifyConfig {
    /// Key `verify.history_max`: test runs kept for comparison. Default `50`.
    pub history_max: u32,
}

impl Default for VerifyConfig {
    fn default() -> Self {
        Self { history_max: 50 }
    }
}

/// Section `[ext]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct ExtConfig {
    /// Key `ext.dir`, variable `NURT_EXT_DIR`: directory of extensions.
    /// Default none: `ext` in the configuration directory.
    pub dir: Option<String>,
    /// Key `ext.native`: allow native extension libraries besides WebAssembly.
    /// Default `false`.
    pub native: bool,
}

/// Section `[service]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct ServiceConfig {
    /// Key `service.mode`: installation mode of the service (`user` or
    /// `system`). Default `user`.
    pub mode: ServiceMode,
}

/// Section `[state]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct StateConfig {
    /// Key `state.dir`, variable `NURT_STATE_DIR`: state directory. Default
    /// none: the state directory of the operating system.
    pub dir: Option<String>,
}

/// Section `[log]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct LogConfig {
    /// Key `log.level`, variable `NURT_LOG`: level of diagnostic logs
    /// (`error`, `warn`, `info`, `debug`, `trace`). Default `warn`.
    pub level: LogLevel,
}

/// Section `[privilege]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct PrivilegeConfig {
    /// Key `privilege.default`: value of the call parameter `privilege` when
    /// a call does not give it; the embedding engine may set it. Default
    /// `account`.
    pub default: Privilege,
    /// Key `privilege.allowed`: when `false`, `elevated` and `auto` end with
    /// `E_PRIVILEGE` and the reason `disabled_by_configuration`; the switch
    /// with which the embedding engine applies its policy. Default `true`.
    pub allowed: bool,
    /// Key `privilege.backends`: allowed elevation backends in order of
    /// trial (`self`, `broker`, `sudo`, `doas`, `run0`). Default none: the
    /// list of the system, `["self", "broker", "sudo", "doas", "run0"]` on
    /// Linux, `["self", "broker", "sudo"]` on macOS and `["self", "broker"]`
    /// on Windows.
    pub backends: Option<Vec<String>>,
    /// Key `privilege.group`: group allowed to connect to the service
    /// `nurt-elevation`. Default none: `sudo` or `wheel` on Linux, `admin` on
    /// macOS.
    pub group: Option<String>,
}

impl Default for PrivilegeConfig {
    fn default() -> Self {
        Self {
            default: Privilege::Account,
            allowed: true,
            backends: None,
            group: None,
        }
    }
}

/// Section `[session]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct SessionConfig {
    /// Key `session.id`, variable `NURT_SESSION`: session identifier recorded
    /// in the log. Default none.
    pub id: Option<String>,
    /// Key `session.ttl`: time without calls after which session settings
    /// expire. Default `24h`.
    pub ttl: DurationSetting,
    /// Key `session.prompt`: format of the left prompt of the interactive
    /// session, text with placeholders in braces such as `{dir}`, `{git}`,
    /// `{code}`, `{time}`, `{user}` and `{host}`. Default none: the prompt
    /// of the product with the base directory.
    pub prompt: Option<String>,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            id: None,
            ttl: DurationSetting::from_secs(24 * 3600),
            prompt: None,
        }
    }
}

/// Section `[mcp]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct McpConfig {
    /// Key `mcp.notify_jobs`: when `true`, the MCP server sends the events
    /// `job.started` and `job.finished` of the jobs of a session to that
    /// session as `notifications/message` (logger `nurt.job`, level
    /// `notice`), also after the call that started the job has ended.
    /// Default `false`.
    pub notify_jobs: bool,
}

/// Level of the configuration, in increasing precedence.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ConfigLevel {
    /// Built-in defaults.
    Builtin,
    /// System file: `/etc/nurt/nurt.toml`,
    /// `/Library/Application Support/Nurt/nurt.toml` or
    /// `%PROGRAMDATA%\Nurt\nurt.toml`.
    System,
    /// User file: `$XDG_CONFIG_HOME/nurt/nurt.toml`,
    /// `~/Library/Application Support/Nurt/nurt.toml` or
    /// `%APPDATA%\Nurt\nurt.toml`.
    User,
    /// Project file `.nurt.toml`; limited to the keys allowed by
    /// [`allowed_at`].
    Project,
    /// File named by `NURT_CONFIG`, or the configuration given by an
    /// embedding application when it opens the engine.
    ConfigFile,
    /// `NURT_*` environment variables, read when the process starts.
    Environment,
    /// Run-time settings: invocation parameters, request options and
    /// `trash.limits`.
    Runtime,
}

impl ConfigLevel {
    /// All levels, in increasing precedence.
    pub const ALL: [Self; 7] = [
        Self::Builtin,
        Self::System,
        Self::User,
        Self::Project,
        Self::ConfigFile,
        Self::Environment,
        Self::Runtime,
    ];

    /// Stable identifier of the level.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::System => "system",
            Self::User => "user",
            Self::Project => "project",
            Self::ConfigFile => "config_file",
            Self::Environment => "environment",
            Self::Runtime => "runtime",
        }
    }
}

impl fmt::Display for ConfigLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Reason why a key of a configuration layer was not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ConfigNoteKind {
    /// A trust key or a service key outside the levels that may set it.
    TrustConfigIgnored,
    /// A log key in the file of a project that is not trusted.
    TrashConfigIgnored,
    /// A key that a project file may not set.
    ProjectConfigIgnored,
    /// A key that the format does not define.
    UnknownKey,
}

impl ConfigNoteKind {
    /// Code of the notable effect that reports the note, when there is one.
    #[must_use]
    pub const fn notable(self) -> Option<&'static str> {
        match self {
            Self::TrustConfigIgnored => Some("trust_config_ignored"),
            Self::TrashConfigIgnored => Some("trash_config_ignored"),
            Self::ProjectConfigIgnored => Some("project_config_ignored"),
            Self::UnknownKey => None,
        }
    }
}

/// Whether a key may be set at a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KeyAccess {
    /// The key is applied.
    Allowed,
    /// The key is applied only when the project is trusted.
    TrustedProjectOnly,
    /// The key is ignored and reported.
    Ignored(ConfigNoteKind),
}

impl KeyAccess {
    /// Decision for a project that is or is not trusted.
    ///
    /// # Errors
    ///
    /// Returns the kind of the note when the key is not applied.
    pub const fn permits(self, project_trusted: bool) -> Result<(), ConfigNoteKind> {
        match self {
            Self::Allowed => Ok(()),
            Self::TrustedProjectOnly if project_trusted => Ok(()),
            Self::TrustedProjectOnly => Err(ConfigNoteKind::TrashConfigIgnored),
            Self::Ignored(kind) => Err(kind),
        }
    }
}

/// Whether the dotted `key` may be set at `level`.
///
/// Every key may be set at every level except the following:
///
/// * trust keys (`scope.trust*`) are ignored in a project file and at run
///   time, so that neither a repository nor a request can grant trust;
/// * `service.*` and `privilege.*` are ignored in a project file;
/// * a project file may set `scope.base`, `scope.project_roots`, `report.*`
///   and `run.*`, and `nurt-trash.*` and `nurt-log.*` only for a trusted project; other keys are
///   ignored.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::{ConfigLevel, ConfigNoteKind, KeyAccess, allowed_at};
///
/// assert_eq!(allowed_at(ConfigLevel::Project, "run.timeout"), KeyAccess::Allowed);
/// assert_eq!(
///     allowed_at(ConfigLevel::Project, "nurt-log.max_ops"),
///     KeyAccess::TrustedProjectOnly
/// );
/// assert_eq!(
///     allowed_at(ConfigLevel::Project, "scope.trusted_projects"),
///     KeyAccess::Ignored(ConfigNoteKind::TrustConfigIgnored)
/// );
/// assert_eq!(allowed_at(ConfigLevel::User, "scope.trusted_projects"), KeyAccess::Allowed);
/// ```
#[must_use]
pub fn allowed_at(level: ConfigLevel, key: &str) -> KeyAccess {
    let mut segments = key.split('.');
    let section = segments.next().unwrap_or_default();
    let field = segments.next().unwrap_or_default();
    access(level, section, field)
}

/// Access of the key `section.field` at `level`: trust keys are ignored at
/// the project and run-time levels, and a key of the project file is allowed,
/// ignored or limited to a trusted project according to its section.
pub(super) fn access(level: ConfigLevel, section: &str, field: &str) -> KeyAccess {
    let trust_key = section == "scope" && field.starts_with("trust");
    if trust_key && matches!(level, ConfigLevel::Project | ConfigLevel::Runtime) {
        return KeyAccess::Ignored(ConfigNoteKind::TrustConfigIgnored);
    }
    if level != ConfigLevel::Project {
        return KeyAccess::Allowed;
    }
    match section {
        "service" | "privilege" => KeyAccess::Ignored(ConfigNoteKind::TrustConfigIgnored),
        "report" | "run" => KeyAccess::Allowed,
        "scope" if matches!(field, "base" | "project_roots") => KeyAccess::Allowed,
        "nurt-trash" | "nurt-log" => KeyAccess::TrustedProjectOnly,
        _ => KeyAccess::Ignored(ConfigNoteKind::ProjectConfigIgnored),
    }
}

/// Values of one configuration source: a parsed file, the environment or
/// run-time settings. Values are the tables of the TOML file converted to
/// JSON (TOML tables become objects).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigLayer {
    /// Level of the source.
    pub level: ConfigLevel,
    /// Where the values come from: a file path, `environment` or `runtime`.
    pub origin: String,
    /// Tables and values of the source.
    pub values: Map<String, Json>,
}

impl ConfigLayer {
    /// Layer of the given level, origin and values.
    #[must_use]
    pub fn new(level: ConfigLevel, origin: impl Into<String>, values: Map<String, Json>) -> Self {
        Self {
            level,
            origin: origin.into(),
            values,
        }
    }
}

/// Key of a layer that was not applied.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ConfigNote {
    /// Why the key was not applied.
    pub kind: ConfigNoteKind,
    /// Dotted key, with quoted segments where needed.
    pub key: String,
    /// Level of the layer.
    pub level: ConfigLevel,
    /// Origin of the layer.
    pub origin: String,
}

/// Configuration error: a value that does not match its key, or a table where
/// a value is expected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigError {
    /// Dotted key, when the error concerns one key.
    pub key: Option<String>,
    /// Level of the layer, when known.
    pub level: Option<ConfigLevel>,
    /// Origin of the layer, when known.
    pub origin: Option<String>,
    /// Description of the problem.
    pub message: String,
}

impl ConfigError {
    pub(super) fn general(message: impl Into<String>) -> Self {
        Self {
            key: None,
            level: None,
            origin: None,
            message: message.into(),
        }
    }

    pub(super) fn at(layer: &ConfigLayer, key: &str, message: impl Into<String>) -> Self {
        Self {
            key: Some(key.to_owned()),
            level: Some(layer.level),
            origin: Some(layer.origin.clone()),
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(origin) = &self.origin {
            write!(f, "{origin}: ")?;
        }
        if let Some(key) = &self.key {
            write!(f, "{key}: ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

/// Result of merging configuration layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Resolved {
    /// Effective configuration.
    pub config: Config,
    /// Level that set each key, by dotted key; keys not listed keep the
    /// built-in default.
    pub sources: IndexMap<String, ConfigLevel>,
    /// Keys that were not applied, in the order of the layers.
    pub notes: Vec<ConfigNote>,
}

impl Resolved {
    /// Level that set the dotted `key`; [`ConfigLevel::Builtin`] when no
    /// layer set it.
    #[must_use]
    pub fn source(&self, key: &str) -> ConfigLevel {
        self.sources
            .get(key)
            .copied()
            .unwrap_or(ConfigLevel::Builtin)
    }
}

/// Merges configuration layers over the built-in defaults.
///
/// Layers are applied in increasing level; layers of the same level keep
/// their order (a later one wins). Every leaf key is first checked with
/// [`allowed_at`] (keys under `nurt-trash.*` and `nurt-log.*` of a project file need
/// `project_trusted`); keys that are not applied, and keys the format does
/// not define, are returned as notes. Tables merge key by key; scalars and
/// arrays replace the lower value, except that `nurt-log.floor.max_ops` and
/// `nurt-trash.floor.max_age` keep the highest value of all layers, because a
/// floor can only raise protection.
///
/// # Errors
///
/// Returns [`ConfigError`] with the key, level and origin when a value does
/// not match the type of its key.
pub fn resolve(layers: &[ConfigLayer], project_trusted: bool) -> Result<Resolved, ConfigError> {
    let defaults = default_values()?;
    let known = KnownKeys::new(&defaults);
    let mut merged = defaults.clone();
    let mut sources = IndexMap::new();
    let mut notes = Vec::new();
    let mut ordered: Vec<&ConfigLayer> = layers.iter().collect();
    ordered.sort_by_key(|layer| layer.level);
    for layer in ordered {
        for (segments, value) in leaves(&layer.values) {
            let key = display_key(&segments);
            match gate(&known, layer, &segments, &key, project_trusted)? {
                Some(kind) => notes.push(ConfigNote {
                    kind,
                    key,
                    level: layer.level,
                    origin: layer.origin.clone(),
                }),
                None => {
                    probe(&defaults, &segments, value.clone())
                        .map_err(|message| ConfigError::at(layer, &key, message))?;
                    if lowers_floor(&merged, &segments, &value) {
                        continue;
                    }
                    set_path(&mut merged, &segments, value);
                    sources.insert(key, layer.level);
                }
            }
        }
    }
    let config = serde_json::from_value(Json::Object(merged))
        .map_err(|error| ConfigError::general(error.to_string()))?;
    Ok(Resolved {
        config,
        sources,
        notes,
    })
}

/// Trusted projects declared by the layers that may declare trust.
///
/// The project file is excluded and trust keys at run time are ignored, so
/// the result can be used to decide whether the project file is trusted
/// before [`resolve`] is called.
///
/// # Errors
///
/// Returns [`ConfigError`] when a layer other than the project file has an
/// invalid value.
pub fn trusted_projects(layers: &[ConfigLayer]) -> Result<Vec<String>, ConfigError> {
    let without_project: Vec<ConfigLayer> = layers
        .iter()
        .filter(|layer| layer.level != ConfigLevel::Project)
        .cloned()
        .collect();
    resolve(&without_project, false).map(|resolved| resolved.config.scope.trusted_projects)
}

/// Every leaf key of the format, dotted, in the order of the sections.
///
/// Keys of open tables ([`OPEN_TABLES`]) are listed by the name of the table.
///
/// # Errors
///
/// Returns [`ConfigError`] when the defaults cannot be represented, which
/// does not happen for a correct build.
pub fn known_keys() -> Result<Vec<String>, ConfigError> {
    let defaults = default_values()?;
    let mut keys = Vec::new();
    for (segments, _) in leaves(&defaults) {
        let key = display_key(&segments);
        let open = OPEN_TABLES
            .iter()
            .find(|table| key.starts_with(&format!("{table}.")));
        match open {
            Some(table) if !keys.iter().any(|known: &String| known == table) => {
                keys.push((*table).to_owned());
            }
            Some(_) => {}
            None => keys.push(key),
        }
    }
    for table in OPEN_TABLES {
        if !keys.iter().any(|known| known == table) {
            keys.push((*table).to_owned());
        }
    }
    Ok(keys)
}

/// Section that release 0.1.9 and earlier used for the keys of
/// `[nurt-trash]` and `[nurt-log]`.
pub(super) const FORMER_SECTION: &str = "journal";

/// New name of a key of the former section: the step limit, its floor and the
/// session keys moved to `[nurt-log]`, every other key to `[nurt-trash]`.
pub(super) fn renamed_key(segments: &[String]) -> Option<String> {
    let (first, rest) = segments.split_first()?;
    if first != FORMER_SECTION {
        return None;
    }
    let fields: Vec<&str> = rest.iter().map(String::as_str).collect();
    let section = match fields.as_slice() {
        ["max_ops" | "session_idle" | "count_undo_as_op" | "history_keep", ..]
        | ["floor", "max_ops", ..] => "nurt-log",
        _ => "nurt-trash",
    };
    let mut renamed = vec![section.to_owned()];
    renamed.extend(rest.iter().cloned());
    Some(display_key(&renamed))
}

pub(super) fn default_values() -> Result<Map<String, Json>, ConfigError> {
    match serde_json::to_value(Config::default()) {
        Ok(Json::Object(map)) => Ok(map),
        Ok(_) => Err(ConfigError::general("defaults are not a table")),
        Err(error) => Err(ConfigError::general(error.to_string())),
    }
}

/// Decides whether `key` of `layer` is taken: an unknown key and a key that
/// the level may not set give a note, every other key gives `None`.
///
/// # Errors
///
/// Returns a [`ConfigError`] naming the key and the layer for a key of the
/// former section of release 0.1.9 and earlier and for a value given for a
/// table.
pub(super) fn gate(
    known: &KnownKeys,
    layer: &ConfigLayer,
    segments: &[String],
    key: &str,
    project_trusted: bool,
) -> Result<Option<ConfigNoteKind>, ConfigError> {
    if let Some(renamed) = renamed_key(segments) {
        return Err(ConfigError::at(
            layer,
            key,
            format!("the key is renamed to `{renamed}`"),
        ));
    }
    match known.classify(segments, key) {
        KeyKind::Unknown => return Ok(Some(ConfigNoteKind::UnknownKey)),
        KeyKind::Table => {
            return Err(ConfigError::at(
                layer,
                key,
                "expected a table, found a value",
            ));
        }
        KeyKind::Value => {}
    }
    let section = segments.first().map(String::as_str).unwrap_or_default();
    let field = segments.get(1).map(String::as_str).unwrap_or_default();
    Ok(access(layer.level, section, field)
        .permits(project_trusted)
        .err())
}

/// Whether `value` for a key of `nurt-log.floor.*`, `nurt-trash.floor.*` is lower than the floor
/// that a lower level already set: a floor can only raise protection, so the
/// higher floor stays.
pub(super) fn lowers_floor(merged: &Map<String, Json>, segments: &[String], value: &Json) -> bool {
    let [section, table, field] = segments else {
        return false;
    };
    if !matches!(section.as_str(), "nurt-trash" | "nurt-log") || table != "floor" {
        return false;
    }
    let Some(current) = merged
        .get(section)
        .and_then(|values| values.get(table))
        .and_then(|floor| floor.get(field))
    else {
        return false;
    };
    let parsed = |json: &Json| -> Option<(u8, u64)> {
        match field.as_str() {
            "max_ops" => serde_json::from_value::<StepLimit>(json.clone())
                .ok()
                .map(|limit| match limit {
                    StepLimit::Limited(steps) => (0, u64::from(steps)),
                    StepLimit::Unlimited => (1, 0),
                }),
            "max_age" => serde_json::from_value::<AgeLimit>(json.clone())
                .ok()
                .map(|limit| match limit {
                    AgeLimit::Limited(age) => (0, age.as_millis()),
                    AgeLimit::Unlimited => (1, 0),
                }),
            _ => None,
        }
    };
    matches!((parsed(value), parsed(current)), (Some(new), Some(old)) if new < old)
}

pub(super) fn probe(defaults: &Map<String, Json>, segments: &[String], value: Json) -> Result<(), String> {
    let mut candidate = defaults.clone();
    set_path(&mut candidate, segments, value);
    serde_json::from_value::<Config>(Json::Object(candidate))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub(super) enum KeyKind {
    Value,
    Table,
    Unknown,
}

pub(super) struct KnownKeys {
    pub(super) values: HashSet<String>,
    pub(super) tables: HashSet<String>,
    pub(super) volume_fields: HashSet<String>,
    pub(super) server_fields: HashSet<String>,
}

/// Names of the fields of a table entry, from its serialized default.
pub(super) fn field_names<T: Serialize + Default>() -> HashSet<String> {
    match serde_json::to_value(T::default()) {
        Ok(Json::Object(fields)) => fields.into_iter().map(|(name, _)| name).collect(),
        _ => HashSet::new(),
    }
}

impl KnownKeys {
    pub(super) fn new(defaults: &Map<String, Json>) -> Self {
        let mut known = Self {
            values: HashSet::new(),
            tables: HashSet::new(),
            volume_fields: field_names::<VolumeOverride>(),
            server_fields: field_names::<LanguageServerConfig>(),
        };
        known.walk(&mut Vec::new(), defaults);
        known
    }

    pub(super) fn walk(&mut self, prefix: &mut Vec<String>, map: &Map<String, Json>) {
        for (name, value) in map {
            prefix.push(name.clone());
            let key = display_key(prefix);
            if let Json::Object(inner) = value {
                self.tables.insert(key);
                self.walk(prefix, inner);
            } else {
                self.values.insert(key);
            }
            prefix.pop();
        }
    }

    /// Whether a key inside an open table names a field of its entry:
    /// `nurt-trash.volume."<mount>".<field>` and `code.servers."<language>".<field>`
    /// have fixed fields, `run.env_defaults` takes any name.
    pub(super) fn is_entry_field(&self, segments: &[String]) -> bool {
        let [section, table, _, field, ..] = segments else {
            return true;
        };
        match (section.as_str(), table.as_str()) {
            ("nurt-trash", "volume") => self.volume_fields.contains(field),
            ("code", "servers") => self.server_fields.contains(field),
            _ => true,
        }
    }

    pub(super) fn classify(&self, segments: &[String], key: &str) -> KeyKind {
        let open = OPEN_TABLES.iter().any(|table| {
            let table: Vec<&str> = table.split('.').collect();
            segments.len() >= table.len()
                && segments
                    .iter()
                    .zip(&table)
                    .all(|(segment, name)| segment == name)
        });
        if open {
            return if self.is_entry_field(segments) {
                KeyKind::Value
            } else {
                KeyKind::Unknown
            };
        }
        if self.values.contains(key) {
            KeyKind::Value
        } else if self.tables.contains(key) {
            KeyKind::Table
        } else {
            KeyKind::Unknown
        }
    }
}

pub(super) fn leaves(map: &Map<String, Json>) -> Vec<(Vec<String>, Json)> {
    fn walk(prefix: &mut Vec<String>, map: &Map<String, Json>, out: &mut Vec<(Vec<String>, Json)>) {
        for (name, value) in map {
            prefix.push(name.clone());
            match value {
                Json::Object(inner) => walk(prefix, inner, out),
                other => out.push((prefix.clone(), other.clone())),
            }
            prefix.pop();
        }
    }
    let mut out = Vec::new();
    walk(&mut Vec::new(), map, &mut out);
    out
}

pub(super) fn set_path(root: &mut Map<String, Json>, segments: &[String], value: Json) {
    let Some((last, parents)) = segments.split_last() else {
        return;
    };
    let mut current = root;
    for name in parents {
        let slot = current
            .entry(name.clone())
            .or_insert_with(|| Json::Object(Map::new()));
        if !slot.is_object() {
            *slot = Json::Object(Map::new());
        }
        let Json::Object(next) = slot else {
            return;
        };
        current = next;
    }
    current.insert(last.clone(), value);
}

/// Writes key segments as a dotted key, quoting segments that are not bare
/// keys of TOML (for example mount points).
///
/// Every component that names a configuration key in a message or a source
/// uses this form.
///
/// ```
/// use nurt_contracts::config::display_key;
///
/// let segments = ["journal", "volume", "/mnt/data", "max_size"].map(String::from);
/// assert_eq!(display_key(&segments), "nurt-trash.volume.\"/mnt/data\".max_size");
/// ```
#[must_use]
pub fn display_key(segments: &[String]) -> String {
    let bare = |segment: &str| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    segments
        .iter()
        .map(|segment| {
            if bare(segment) {
                segment.clone()
            } else {
                let escaped = segment.replace('\\', "\\\\").replace('"', "\\\"");
                format!("\"{escaped}\"")
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// Kind of value of an environment variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EnvKind {
    /// Text, passed as a string to the key.
    Text,
    /// `1`, `true`, `yes`, `on` or `0`, `false`, `no`, `off`
    /// (case-insensitive).
    Bool,
    /// Integer.
    Integer,
    /// List separated by [`ENV_LIST_SEPARATOR`]; empty items are skipped.
    List,
}

/// Environment variable that sets a configuration key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct EnvVar {
    /// Name of the variable.
    pub name: &'static str,
    /// Dotted key it sets.
    pub key: &'static str,
    /// Kind of value.
    pub kind: EnvKind,
}

pub(super) const fn env(name: &'static str, key: &'static str, kind: EnvKind) -> EnvVar {
    EnvVar { name, key, kind }
}

/// Environment variables of the configuration. `NURT_CONFIG` names a file and
/// is not listed.
pub const ENV_VARS: &[EnvVar] = &[
    env("NURT_SYNTAX", "syntax.variant", EnvKind::Text),
    env("NURT_SYNTAX_TOLERANT", "syntax.tolerant", EnvKind::Bool),
    env("NURT_CORRECTION", "correction.enabled", EnvKind::Bool),
    env("NURT_BASE", "scope.base", EnvKind::Text),
    env("NURT_PROJECT_ROOTS", "scope.project_roots", EnvKind::List),
    env(
        "NURT_TRUSTED_PROJECTS",
        "scope.trusted_projects",
        EnvKind::List,
    ),
    env("NURT_TRASH", "nurt-trash.enabled", EnvKind::Bool),
    env("NURT_LOG_MAX_OPS", "nurt-log.max_ops", EnvKind::Text),
    env("NURT_TRASH_MAX_AGE", "nurt-trash.max_age", EnvKind::Text),
    env("NURT_TRASH_MAX_SIZE", "nurt-trash.max_size", EnvKind::Text),
    env(
        "NURT_TRASH_MAX_OP_SIZE",
        "nurt-trash.max_op_size",
        EnvKind::Text,
    ),
    env("NURT_TRASH_OVERSIZE", "nurt-trash.oversize", EnvKind::Text),
    env("NURT_TRASH_OVERWRITE", "nurt-trash.overwrite", EnvKind::Text),
    env(
        "NURT_TRASH_NETWORK",
        "nurt-trash.volumes.network",
        EnvKind::Bool,
    ),
    env(
        "NURT_TRASH_REMOVABLE",
        "nurt-trash.volumes.removable",
        EnvKind::Bool,
    ),
    env("NURT_SPACE_RESERVE", "space.reserve", EnvKind::Text),
    env("NURT_SPACE_SOFT", "space.soft", EnvKind::Text),
    env("NURT_SPACE_POLL_MS", "space.poll_ms", EnvKind::Integer),
    env("NURT_RUN_TIMEOUT", "run.timeout", EnvKind::Text),
    env("NURT_RUN_WAIT", "run.wait", EnvKind::Text),
    env("NURT_LANGUAGE", "output.language", EnvKind::Text),
    env("NURT_COLOR", "output.color", EnvKind::Text),
    env("NURT_RESULTS_DIR", "output.results_dir", EnvKind::Text),
    env("NURT_MAX_RECORDS", "limits.max_records", EnvKind::Integer),
    env("NURT_THREADS", "limits.threads", EnvKind::Integer),
    env("NURT_PROGRAMS_CATALOGS", "programs.catalogs", EnvKind::List),
    env("NURT_HTTP_PROXY", "http.proxy", EnvKind::Text),
    env("NURT_EXT_DIR", "ext.dir", EnvKind::Text),
    env("NURT_STATE_DIR", "state.dir", EnvKind::Text),
    env("NURT_LOG", "log.level", EnvKind::Text),
    env("NURT_SESSION", "session.id", EnvKind::Text),
];

/// Builds the environment layer from process variables.
///
/// Only the variables of [`ENV_VARS`] are read; others are ignored. Lists
/// are split by `list_separator` (normally [`ENV_LIST_SEPARATOR`]).
///
/// # Errors
///
/// Returns [`ConfigError`] when a boolean variable has another value, and
/// for a variable of release 0.1.9 and earlier, naming its new name.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::{ConfigLevel, env_layer, resolve};
///
/// let layer = env_layer([("NURT_LOG_MAX_OPS", "50"), ("HOME", "/home/user")], ':').unwrap();
/// let resolved = resolve(&[layer], false).unwrap();
/// assert_eq!(resolved.config.nurt_log.max_ops.to_string(), "50");
/// assert_eq!(resolved.source("nurt-log.max_ops"), ConfigLevel::Environment);
/// ```
pub fn env_layer<I, K, V>(vars: I, list_separator: char) -> Result<ConfigLayer, ConfigError>
where
    I: IntoIterator<Item = (K, V)>,
    K: AsRef<str>,
    V: AsRef<str>,
{
    let mut layer = ConfigLayer::new(ConfigLevel::Environment, "environment", Map::new());
    for (name, value) in vars {
        if let Some(renamed) = renamed_variable(name.as_ref()) {
            return Err(ConfigError::at(
                &layer,
                name.as_ref(),
                format!("the variable is renamed to `{renamed}`"),
            ));
        }
        let Some(var) = ENV_VARS.iter().find(|var| var.name == name.as_ref()) else {
            continue;
        };
        let value = env_value(var, value.as_ref(), list_separator)
            .map_err(|message| ConfigError::at(&layer, var.key, message))?;
        let segments: Vec<String> = var.key.split('.').map(str::to_owned).collect();
        set_path(&mut layer.values, &segments, value);
    }
    Ok(layer)
}

/// Prefix of the variables that release 0.1.9 and earlier used for the keys
/// of `[nurt-trash]` and `[nurt-log]`.
pub(super) const FORMER_VARIABLE: &str = "NURT_JOURNAL";

/// New name of a variable of release 0.1.9 and earlier: the step limit moved
/// to `NURT_LOG_MAX_OPS`, the switch and every other limit to `NURT_TRASH*`.
pub(super) fn renamed_variable(name: &str) -> Option<String> {
    let rest = name.strip_prefix(FORMER_VARIABLE)?;
    if rest == "_MAX_OPS" {
        return Some("NURT_LOG_MAX_OPS".to_owned());
    }
    (rest.is_empty() || rest.starts_with('_')).then(|| format!("NURT_TRASH{rest}"))
}

pub(super) fn env_value(var: &EnvVar, text: &str, list_separator: char) -> Result<Json, String> {
    match var.kind {
        EnvKind::Text => Ok(Json::from(text)),
        EnvKind::Integer => {
            let trimmed = text.trim();
            Ok(trimmed.parse::<i64>().map_or_else(
                |_| {
                    trimmed
                        .parse::<u64>()
                        .map_or_else(|_| Json::from(text), Json::from)
                },
                Json::from,
            ))
        }
        EnvKind::List => Ok(Json::from(
            text.split(list_separator)
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(Json::from)
                .collect::<Vec<_>>(),
        )),
        EnvKind::Bool => match text.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(Json::Bool(true)),
            "0" | "false" | "no" | "off" => Ok(Json::Bool(false)),
            _ => Err(format!(
                "{} must be 1, true, yes, on, 0, false, no or off, found \"{text}\"",
                var.name
            )),
        },
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
