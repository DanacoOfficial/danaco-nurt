// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ext::manifest
// Responsibility:   Extension manifest `nurt-ext.toml`.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Extension manifest `nurt-ext.toml`.
//!
//! ```toml
//! [ext]
//! name = "acme"
//! version = "1.2.0"
//! api = "nurt:ext@1.0"
//! kind = "wasm"
//! wasm = "acme.wasm"
//!
//! [[stage]]
//! name = "lint"
//! input = ["entry"]
//! writes = false
//!
//! [[format]]
//! id = "acme-conf"
//! extensions = ["acmeconf"]
//!
//! [[grammar]]
//! language = "acme"
//! extensions = ["acme"]
//! wasm = "grammar/acme.wasm"
//!
//! [permissions]
//! read = ["${project}"]
//! write = []
//! ```
//!
//! [`Manifest::parse`] reads the text; [`Manifest::validate`] checks it
//! against the host: the API version (`nurt:ext@MAJOR.MINOR`, a different
//! major version or a newer minor version is rejected), the names (the
//! extension name is the prefix of its commands and must not be a name of
//! the core), the files named by the manifest (relative, inside the
//! extension directory) and the permissions needed by the declared stages.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Component, Path};
use std::str::FromStr;

use nurt_contracts::spec::{ParamSpec, is_identifier};
use nurt_contracts::value::RecordKind;
use serde::{Deserialize, Serialize};

/// Name of the input or output kind that stands for every record kind.
const ANY_KIND: &str = "any";

/// File name of the manifest in an extension directory.
pub const MANIFEST_FILE: &str = "nurt-ext.toml";

/// Interface name of the extension API.
pub const API_NAME: &str = "nurt:ext";

/// Version of the extension API implemented by this host.
pub const HOST_API: ApiVersion = ApiVersion { major: 1, minor: 0 };

/// Longest extension, stage or format name, in bytes.
pub const MAX_NAME_LEN: usize = 64;

/// Version `MAJOR.MINOR` of the extension API.
///
/// ```
/// use nurt_ext::manifest::{ApiVersion, HOST_API};
///
/// let version = ApiVersion::parse("nurt:ext@1.0").unwrap();
/// assert_eq!(version, HOST_API);
/// assert!(HOST_API.accepts(version));
/// assert!(!HOST_API.accepts(ApiVersion::parse("nurt:ext@2.0").unwrap()));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ApiVersion {
    /// Incompatible revisions.
    pub major: u32,
    /// Compatible additions.
    pub minor: u32,
}

impl ApiVersion {
    /// Parses `nurt:ext@MAJOR.MINOR`; a patch number (`@1.0.0`) is accepted
    /// and ignored.
    ///
    /// # Errors
    ///
    /// Fails with [`ManifestError::InvalidField`] for another interface name
    /// or a malformed version.
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let invalid = || ManifestError::InvalidField {
            field: "ext.api",
            message: format!("`{text}` is not of the form `{API_NAME}@MAJOR.MINOR`"),
        };
        let version = text
            .strip_prefix(API_NAME)
            .and_then(|rest| rest.strip_prefix('@'))
            .ok_or_else(invalid)?;
        let mut parts = version.split('.');
        let mut number = || -> Result<u32, ManifestError> {
            parts
                .next()
                .filter(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|part| part.parse().ok())
                .ok_or_else(invalid)
        };
        let major = number()?;
        let minor = number()?;
        match parts.next() {
            None => {}
            Some(patch) if !patch.is_empty() && patch.bytes().all(|b| b.is_ascii_digit()) => {}
            Some(_) => return Err(invalid()),
        }
        if parts.next().is_some() {
            return Err(invalid());
        }
        Ok(Self { major, minor })
    }

    /// Returns `true` when a host implementing `self` can load an extension
    /// built for `required`: the same major version and a minor version not
    /// newer than the host.
    #[must_use]
    pub fn accepts(self, required: Self) -> bool {
        self.major == required.major && required.minor <= self.minor
    }
}

impl fmt::Display for ApiVersion {
    /// Writes the name and version of the extension interface.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{API_NAME}@{}.{}", self.major, self.minor)
    }
}

/// Distribution form of an extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExtKind {
    /// WebAssembly component (`wasm` names the component file).
    Wasm,
    /// Native library (`library` names the file); needs the `native`
    /// feature and `ext.native = true` in the configuration.
    Native,
}

/// Section `[ext]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtSection {
    /// Extension name, the prefix of its commands.
    pub name: String,
    /// Version of the extension (SemVer).
    pub version: String,
    /// Required API version (`nurt:ext@MAJOR.MINOR`).
    pub api: String,
    /// Distribution form.
    pub kind: ExtKind,
    /// Component file, relative to the extension directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wasm: Option<String>,
    /// Native library file, relative to the extension directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// File name of a library that the loader of the system resolves, for an
    /// extension whose commands are bound to functions (`[stage.call]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_library: Option<String>,
    /// One-line description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Entry `[[stage]]`: a command `<extension>.<name>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageEntry {
    /// Command name without the extension prefix.
    pub name: String,
    /// One-line description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Record kinds accepted as input (`any` for every kind); empty for a
    /// source only.
    #[serde(default)]
    pub input: Vec<String>,
    /// Record kinds produced; empty for any kind.
    #[serde(default)]
    pub output: Vec<String>,
    /// Parameters, with the keys of a parameter of the command catalog.
    #[serde(rename = "param", default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ParamSpec>,
    /// The command can start a pipeline.
    #[serde(default)]
    pub source: bool,
    /// The command changes files; needs `permissions.write`.
    #[serde(default)]
    pub writes: bool,
    /// The command contacts the network; needs `permissions.network`.
    #[serde(default)]
    pub network: bool,
    /// The command calls a function of a native library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<CallEntry>,
}

/// C type of a parameter of a function bound with `[stage.call]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CParam {
    /// Signed 32-bit integer.
    I32,
    /// Signed 64-bit integer.
    I64,
    /// Unsigned 32-bit integer.
    U32,
    /// Unsigned 64-bit integer.
    U64,
    /// `bool`, passed as 0 or 1.
    Bool,
    /// 64-bit floating point number.
    F64,
    /// Text passed as a `const char *` that ends with a NUL.
    Text,
    /// Text passed as a pointer to its bytes and their number.
    Buffer,
}

impl CParam {
    /// Number of machine words the parameter takes in a call.
    #[must_use]
    pub fn words(self) -> usize {
        match self {
            Self::Buffer => 2,
            _ => 1,
        }
    }
}

/// C type of the result of a function bound with `[stage.call]`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CReturn {
    /// No result.
    #[default]
    Void,
    /// Signed 32-bit integer.
    I32,
    /// Signed 64-bit integer.
    I64,
    /// Unsigned 32-bit integer.
    U32,
    /// Unsigned 64-bit integer.
    U64,
    /// `bool`.
    Bool,
    /// 64-bit floating point number.
    F64,
    /// A `const char *` that the library owns.
    Text,
}

/// Class of a signature: how the arguments are passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallClass {
    /// Every argument is passed in one machine word.
    Integer,
    /// Every argument is a `f64`.
    Float,
}

/// Most machine words of the arguments of an integer call.
pub const MAX_CALL_WORDS: usize = 6;

/// Most arguments of a floating point call.
pub const MAX_CALL_FLOATS: usize = 4;

/// Table `[stage.call]`: the function that a command calls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallEntry {
    /// Name of the function in the library.
    pub symbol: String,
    /// C type of each parameter, in the order of the parameters of the
    /// command.
    #[serde(default)]
    pub args: Vec<CParam>,
    /// C type of the result.
    #[serde(default)]
    pub returns: CReturn,
}

impl CallEntry {
    /// The class of the signature.
    ///
    /// # Errors
    ///
    /// Fails with a description when the signature mixes `f64` with other
    /// types, has more arguments than its class allows, or has `f64`
    /// arguments and another result.
    pub fn class(&self) -> Result<CallClass, String> {
        let floats = self.args.iter().filter(|arg| **arg == CParam::F64).count();
        if floats == 0 {
            let words: usize = self.args.iter().map(|arg| arg.words()).sum();
            if words > MAX_CALL_WORDS {
                return Err(format!(
                    "the arguments take {words} machine words, at most {MAX_CALL_WORDS} are supported"
                ));
            }
            return Ok(CallClass::Integer);
        }
        if floats != self.args.len() {
            return Err("`f64` arguments cannot be mixed with other types".to_owned());
        }
        if self.args.len() > MAX_CALL_FLOATS {
            return Err(format!(
                "{} `f64` arguments are declared, at most {MAX_CALL_FLOATS} are supported",
                self.args.len()
            ));
        }
        if self.returns != CReturn::F64 {
            return Err("a signature of `f64` arguments returns `f64`".to_owned());
        }
        Ok(CallClass::Float)
    }
}

/// Entry `[[format]]`: a structured document format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormatEntry {
    /// Format identifier.
    pub id: String,
    /// File name extensions without the leading period.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Keys can be changed with the layout preserved.
    #[serde(default)]
    pub editable: bool,
}

/// Entry `[[grammar]]`: a tree-sitter grammar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrammarEntry {
    /// Language identifier.
    pub language: String,
    /// File name extensions without the leading period.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Grammar component, relative to the extension directory.
    pub wasm: String,
    /// Tag queries, relative to the extension directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<String>,
    /// Local scope queries, relative to the extension directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locals: Option<String>,
}

/// Section `[permissions]`.
///
/// Paths are absolute or start with a placeholder expanded by the host
/// (`${project}`, `${home}`, `${temp}`, `${ext}`); the extension reaches
/// files only below them, through calls of the host.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    /// Directories the extension may read.
    #[serde(default)]
    pub read: Vec<String>,
    /// Directories the extension may change.
    #[serde(default)]
    pub write: Vec<String>,
    /// Hosts the extension may contact.
    #[serde(default)]
    pub network: Vec<String>,
}

/// Placeholders accepted at the start of a permission path.
pub const PATH_PLACEHOLDERS: [&str; 4] = ["${project}", "${home}", "${temp}", "${ext}"];

/// Parsed manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Section `[ext]`.
    pub ext: ExtSection,
    /// Commands.
    #[serde(default)]
    pub stage: Vec<StageEntry>,
    /// Document formats.
    #[serde(default)]
    pub format: Vec<FormatEntry>,
    /// Grammars.
    #[serde(default)]
    pub grammar: Vec<GrammarEntry>,
    /// Permissions.
    #[serde(default)]
    pub permissions: Permissions,
}

/// Rejected manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ManifestError {
    /// The text is not valid TOML or does not have the manifest structure.
    Syntax {
        /// Parser message.
        message: String,
    },
    /// A field has an invalid value.
    InvalidField {
        /// Field, for example `ext.version`.
        field: &'static str,
        /// Description of the problem.
        message: String,
    },
    /// The required API version is not implemented by the host.
    ApiMismatch {
        /// Version required by the extension.
        required: ApiVersion,
        /// Version of the host.
        host: ApiVersion,
    },
    /// A name belongs to the core.
    CoreName {
        /// The name.
        name: String,
    },
    /// A stage needs a permission that the manifest does not grant.
    MissingPermission {
        /// Command name with the extension prefix.
        stage: String,
        /// Permission section (`write`, `network`).
        permission: &'static str,
    },
    /// Two entries have the same name.
    Duplicate {
        /// The name.
        name: String,
    },
}

impl fmt::Display for ManifestError {
    /// Writes the name of the extension kind.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { message } => write!(f, "invalid {MANIFEST_FILE}: {message}"),
            Self::InvalidField { field, message } => write!(f, "invalid `{field}`: {message}"),
            Self::ApiMismatch { required, host } => write!(
                f,
                "the extension requires {required}, the host implements {host}; install a matching version"
            ),
            Self::CoreName { name } => {
                write!(
                    f,
                    "`{name}` is a name of the core; choose another extension name"
                )
            }
            Self::MissingPermission { stage, permission } => write!(
                f,
                "`{stage}` needs `permissions.{permission}`; declare the paths or hosts it uses"
            ),
            Self::Duplicate { name } => write!(f, "`{name}` is declared twice"),
        }
    }
}

impl std::error::Error for ManifestError {}

/// Reports whether the text is a valid extension name.
fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= MAX_NAME_LEN
        && bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}

/// Checks that the field holds a valid extension name.
fn check_name(field: &'static str, name: &str) -> Result<(), ManifestError> {
    if valid_name(name) {
        Ok(())
    } else {
        Err(ManifestError::InvalidField {
            field,
            message: format!(
                "`{name}` must start with a lowercase letter and hold only lowercase letters, digits, `_` or `-`"
            ),
        })
    }
}

/// Checks that the field holds a valid identifier.
fn check_identifier(field: &'static str, name: &str) -> Result<(), ManifestError> {
    if name.len() <= MAX_NAME_LEN && is_identifier(name) {
        Ok(())
    } else {
        Err(ManifestError::InvalidField {
            field,
            message: format!(
                "`{name}` must start with a lowercase letter and hold only lowercase letters, digits or `_`"
            ),
        })
    }
}

/// Checks that every entry of the field is a known kind.
fn check_kinds(field: &'static str, kinds: &[String]) -> Result<(), ManifestError> {
    match kinds
        .iter()
        .find(|kind| *kind != ANY_KIND && RecordKind::from_str(kind).is_err())
    {
        None => Ok(()),
        Some(kind) => Err(ManifestError::InvalidField {
            field,
            message: format!(
                "`{kind}` is not a record kind; use a kind of the catalog or `{ANY_KIND}`"
            ),
        }),
    }
}

/// Checks that the field holds a plain relative file name.
fn check_file(field: &'static str, file: &str) -> Result<(), ManifestError> {
    let path = Path::new(file);
    let inside = !file.is_empty()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir));
    if inside {
        Ok(())
    } else {
        Err(ManifestError::InvalidField {
            field,
            message: format!("`{file}` must be a relative path inside the extension directory"),
        })
    }
}

/// Longest symbol of a bound function, in bytes.
const MAX_SYMBOL_LEN: usize = 128;

/// Checks that the text is a valid symbol of a native call.
fn check_call_symbol(symbol: &str) -> Result<(), ManifestError> {
    let bytes = symbol.as_bytes();
    let valid = !bytes.is_empty()
        && bytes.len() <= MAX_SYMBOL_LEN
        && bytes
            .first()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    if valid {
        Ok(())
    } else {
        Err(ManifestError::InvalidField {
            field: "stage.call.symbol",
            message: format!(
                "`{symbol}` is not a C identifier of at most {MAX_SYMBOL_LEN} characters"
            ),
        })
    }
}

/// Checks that the text is a valid name of a system library.
fn check_system_library(name: &str) -> Result<(), ManifestError> {
    let valid = !name.is_empty()
        && name.len() <= MAX_SYMBOL_LEN
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'));
    if valid {
        Ok(())
    } else {
        Err(ManifestError::InvalidField {
            field: "ext.system_library",
            message: format!(
                "`{name}` must be a file name of letters, digits and `.`, `_`, `-`, `+`, without a path"
            ),
        })
    }
}

/// Checks that the field holds a valid permission path.
fn check_permission_path(field: &'static str, path: &str) -> Result<(), ManifestError> {
    let rest = PATH_PLACEHOLDERS
        .iter()
        .find_map(|placeholder| path.strip_prefix(placeholder));
    let valid = match rest {
        Some(rest) => rest.is_empty() || rest.starts_with('/'),
        None => Path::new(path).is_absolute() || path.starts_with('/'),
    };
    if valid && !path.split(['/', '\\']).any(|segment| segment == "..") {
        Ok(())
    } else {
        Err(ManifestError::InvalidField {
            field,
            message: format!(
                "`{path}` must be absolute or start with one of {}",
                PATH_PLACEHOLDERS.join(", ")
            ),
        })
    }
}

impl Manifest {
    /// Parses the text of a manifest without checking it against the host.
    ///
    /// # Errors
    ///
    /// Fails with [`ManifestError::Syntax`] for invalid TOML, unknown keys
    /// and missing required keys.
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        toml::from_str(text).map_err(|error| ManifestError::Syntax {
            message: error.to_string(),
        })
    }

    /// Required API version.
    ///
    /// # Errors
    ///
    /// Fails as [`ApiVersion::parse`].
    pub fn api(&self) -> Result<ApiVersion, ManifestError> {
        ApiVersion::parse(&self.ext.api)
    }

    /// Full command names of the declared stages (`<extension>.<name>`).
    #[must_use]
    pub fn commands(&self) -> Vec<String> {
        self.stage
            .iter()
            .map(|stage| format!("{}.{}", self.ext.name, stage.name))
            .collect()
    }

    /// Checks the manifest against a host implementing `host` whose core
    /// uses the command and group names in `core_names`.
    ///
    /// # Errors
    ///
    /// Fails with the first problem found: [`ManifestError::ApiMismatch`],
    /// [`ManifestError::CoreName`], [`ManifestError::InvalidField`] for a
    /// malformed name, version or file, [`ManifestError::Duplicate`] and
    /// [`ManifestError::MissingPermission`].
    pub fn validate(
        &self,
        host: ApiVersion,
        core_names: &BTreeSet<String>,
    ) -> Result<(), ManifestError> {
        let required = self.api()?;
        if !host.accepts(required) {
            return Err(ManifestError::ApiMismatch { required, host });
        }
        check_identifier("ext.name", &self.ext.name)?;
        if core_names.contains(&self.ext.name) {
            return Err(ManifestError::CoreName {
                name: self.ext.name.clone(),
            });
        }
        semver::Version::parse(&self.ext.version).map_err(|error| ManifestError::InvalidField {
            field: "ext.version",
            message: error.to_string(),
        })?;
        self.check_artifact()?;
        self.check_entries()?;
        self.check_calls()?;
        self.check_permissions()
    }

    /// Checks that the artifact matches the kind of the extension.
    fn check_artifact(&self) -> Result<(), ManifestError> {
        if self.ext.kind == ExtKind::Wasm && self.ext.system_library.is_some() {
            return Err(ManifestError::InvalidField {
                field: "ext.system_library",
                message: "only a native extension names a library of the system".to_owned(),
            });
        }
        let (field, file) = match self.ext.kind {
            ExtKind::Wasm => ("ext.wasm", self.ext.wasm.as_deref()),
            ExtKind::Native => {
                match (
                    self.ext.library.as_deref(),
                    self.ext.system_library.as_deref(),
                ) {
                    (Some(_), Some(_)) => {
                        return Err(ManifestError::InvalidField {
                            field: "ext.system_library",
                            message: "give `library` or `system_library`, not both".to_owned(),
                        });
                    }
                    (None, Some(name)) => return check_system_library(name),
                    (library, None) => ("ext.library", library),
                }
            }
        };
        let file = file.ok_or_else(|| ManifestError::InvalidField {
            field,
            message: "the file of the extension is not named".to_owned(),
        })?;
        check_file(field, file)
    }

    /// Checks the commands bound to functions: the extension holds only such
    /// commands, and each is a source with a supported signature.
    fn check_calls(&self) -> Result<(), ManifestError> {
        let bound = self
            .stage
            .iter()
            .filter(|stage| stage.call.is_some())
            .count();
        if bound == 0 {
            return Ok(());
        }
        if self.ext.kind != ExtKind::Native {
            return Err(ManifestError::InvalidField {
                field: "stage.call",
                message: "a command is bound to a function only in a native extension".to_owned(),
            });
        }
        if bound != self.stage.len() {
            return Err(ManifestError::InvalidField {
                field: "stage.call",
                message: "an extension whose commands call functions has only such commands"
                    .to_owned(),
            });
        }
        for stage in &self.stage {
            let Some(call) = &stage.call else { continue };
            check_call_symbol(&call.symbol)?;
            if !stage.source || !stage.input.is_empty() || stage.writes || stage.network {
                return Err(ManifestError::InvalidField {
                    field: "stage.call",
                    message: format!(
                        "`{}` is bound to a function, so it is a source with no input kinds, `writes` or `network`",
                        stage.name
                    ),
                });
            }
            if call.args.len() != stage.params.len() {
                return Err(ManifestError::InvalidField {
                    field: "stage.call.args",
                    message: format!(
                        "`{}` declares {} parameters and {} C types",
                        stage.name,
                        stage.params.len(),
                        call.args.len()
                    ),
                });
            }
            call.class()
                .map_err(|message| ManifestError::InvalidField {
                    field: "stage.call",
                    message: format!("`{}`: {message}", stage.name),
                })?;
        }
        Ok(())
    }

    /// Checks that the entries are valid and their names are unique.
    fn check_entries(&self) -> Result<(), ManifestError> {
        let mut seen = BTreeSet::new();
        for stage in &self.stage {
            check_identifier("stage.name", &stage.name)?;
            check_kinds("stage.input", &stage.input)?;
            check_kinds("stage.output", &stage.output)?;
            if !seen.insert(format!("stage:{}", stage.name)) {
                return Err(ManifestError::Duplicate {
                    name: format!("{}.{}", self.ext.name, stage.name),
                });
            }
            if stage.input.is_empty() && !stage.source {
                return Err(ManifestError::InvalidField {
                    field: "stage.input",
                    message: format!(
                        "`{}` accepts no input and is not a source; list input kinds or set `source = true`",
                        stage.name
                    ),
                });
            }
        }
        for format in &self.format {
            check_name("format.id", &format.id)?;
            if !seen.insert(format!("format:{}", format.id)) {
                return Err(ManifestError::Duplicate {
                    name: format.id.clone(),
                });
            }
        }
        for grammar in &self.grammar {
            check_name("grammar.language", &grammar.language)?;
            check_file("grammar.wasm", &grammar.wasm)?;
            for file in grammar.tags.iter().chain(&grammar.locals) {
                check_file("grammar.tags", file)?;
            }
            if !seen.insert(format!("grammar:{}", grammar.language)) {
                return Err(ManifestError::Duplicate {
                    name: grammar.language.clone(),
                });
            }
        }
        Ok(())
    }

    /// Checks that every permission path of the manifest is valid.
    fn check_permissions(&self) -> Result<(), ManifestError> {
        for path in &self.permissions.read {
            check_permission_path("permissions.read", path)?;
        }
        for path in &self.permissions.write {
            check_permission_path("permissions.write", path)?;
        }
        for stage in &self.stage {
            let missing = if stage.writes && self.permissions.write.is_empty() {
                Some("write")
            } else if stage.network && self.permissions.network.is_empty() {
                Some("network")
            } else {
                None
            };
            if let Some(permission) = missing {
                return Err(ManifestError::MissingPermission {
                    stage: format!("{}.{}", self.ext.name, stage.name),
                    permission,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        ApiVersion, CParam, CReturn, CallClass, CallEntry, HOST_API, Manifest, ManifestError,
    };

    const VALID: &str = r#"
[ext]
name = "acme"
version = "1.2.0"
api = "nurt:ext@1.0"
kind = "wasm"
wasm = "acme.wasm"

[[stage]]
name = "lint"
input = ["entry"]

[[stage]]
name = "fix"
input = ["entry"]
writes = true

[[format]]
id = "acme-conf"
extensions = ["acmeconf"]

[[grammar]]
language = "acme"
wasm = "grammar/acme.wasm"
tags = "grammar/tags.scm"

[permissions]
read = ["${project}"]
write = ["${project}/out", "/var/acme"]
"#;

    /// Returns the names of the core commands used by the tests.
    fn core() -> BTreeSet<String> {
        ["git", "code", "find"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// Returns the error of parsing the text, failing the test when it is accepted.
    fn rejected(text: &str) -> ManifestError {
        Manifest::parse(text)
            .and_then(|manifest| manifest.validate(HOST_API, &core()))
            .unwrap_err()
    }

    /// Covers the case: valid manifest is accepted.
    #[test]
    fn valid_manifest_is_accepted() {
        let manifest = Manifest::parse(VALID).unwrap();
        manifest.validate(HOST_API, &core()).unwrap();
        assert_eq!(manifest.commands(), ["acme.lint", "acme.fix"]);
        assert_eq!(manifest.api().unwrap().to_string(), "nurt:ext@1.0");
    }

    /// Covers the case: api versions follow major and minor rules.
    #[test]
    fn api_versions_follow_major_and_minor_rules() {
        assert_eq!(
            ApiVersion::parse("nurt:ext@1.0.3").unwrap(),
            ApiVersion { major: 1, minor: 0 }
        );
        for text in [
            "nurt:ext@1",
            "nurt:ext@1.x",
            "other@1.0",
            "nurt:ext@1.0.0.0",
            "nurt:ext@1.0.",
        ] {
            assert!(ApiVersion::parse(text).is_err(), "{text}");
        }
        let host = ApiVersion { major: 1, minor: 2 };
        assert!(host.accepts(ApiVersion { major: 1, minor: 1 }));
        assert!(!host.accepts(ApiVersion { major: 1, minor: 3 }));
        assert!(!host.accepts(ApiVersion { major: 0, minor: 9 }));
    }

    /// Covers the case: another major version is rejected.
    #[test]
    fn another_major_version_is_rejected() {
        let error = rejected(&VALID.replace("nurt:ext@1.0", "nurt:ext@2.0"));
        assert!(matches!(error, ManifestError::ApiMismatch { .. }));
        assert!(error.to_string().contains("nurt:ext@2.0"));
    }

    /// Covers the case: core names are rejected.
    #[test]
    fn core_names_are_rejected() {
        let error = rejected(&VALID.replace("name = \"acme\"", "name = \"git\""));
        assert_eq!(
            error,
            ManifestError::CoreName {
                name: "git".to_owned()
            }
        );
    }

    /// Covers the case: stages without permissions are rejected.
    #[test]
    fn stages_without_permissions_are_rejected() {
        let error = rejected(&VALID.replace("write = [\"${project}/out\", \"/var/acme\"]", ""));
        assert_eq!(
            error,
            ManifestError::MissingPermission {
                stage: "acme.fix".to_owned(),
                permission: "write"
            }
        );
        let network = VALID.replace("name = \"lint\"", "name = \"lint\"\nnetwork = true");
        assert!(matches!(
            rejected(&network),
            ManifestError::MissingPermission {
                permission: "network",
                ..
            }
        ));
    }

    /// Covers the case: permission paths with backslash parent components are rejected.
    #[test]
    fn permission_paths_with_backslash_parent_components_are_rejected() {
        let text = VALID.replace(
            "write = [\"${project}/out\", \"/var/acme\"]",
            "write = [\"/srv/a\\\\..\\\\b\"]",
        );
        assert!(matches!(
            rejected(&text),
            ManifestError::InvalidField {
                field: "permissions.write",
                ..
            }
        ));
        let fine = VALID.replace(
            "write = [\"${project}/out\", \"/var/acme\"]",
            "write = [\"/srv/a..b\"]",
        );
        Manifest::parse(&fine)
            .unwrap()
            .validate(HOST_API, &core())
            .unwrap();
    }

    /// Covers the case: names of extensions and files use ascii and multibyte text is refused.
    #[test]
    fn names_of_extensions_and_files_use_ascii_and_multibyte_text_is_refused() {
        for text in [
            VALID.replace(
                "name = \"acme\"",
                "name = \"za\u{17c}\u{f3}\u{142}\u{107}\"",
            ),
            VALID.replace("acme.wasm", "\u{17c}\u{f3}\u{142}w.wasm\u{0}x"),
            VALID.replace("name = \"lint\"", "name = \"lint\u{0}\""),
            VALID.replace("version = \"1.2.0\"", "version = \"1.2.0\\r\\n\""),
        ] {
            assert!(
                Manifest::parse(&text)
                    .and_then(|manifest| manifest.validate(HOST_API, &core()))
                    .is_err(),
                "{text}"
            );
        }
        assert!(Manifest::parse("").is_err());
    }

    /// Covers the case: malformed fields are rejected.
    #[test]
    fn malformed_fields_are_rejected() {
        let cases = [
            VALID.replace("version = \"1.2.0\"", "version = \"one\""),
            VALID.replace("name = \"lint\"", "name = \"Lint\""),
            VALID.replace("wasm = \"acme.wasm\"", "wasm = \"../acme.wasm\""),
            VALID.replace("wasm = \"acme.wasm\"", ""),
            VALID.replace("read = [\"${project}\"]", "read = [\"relative/dir\"]"),
            VALID.replace("read = [\"${project}\"]", "read = [\"${project}/../up\"]"),
            VALID.replace("read = [\"${project}\"]", "read = [\"/srv\\\\..\\\\etc\"]"),
            VALID.replace("wasm = \"acme.wasm\"", "wasm = \"/etc/passwd\""),
            VALID.replace("wasm = \"acme.wasm\"", "wasm = \"\""),
            VALID.replace("wasm = \"acme.wasm\"", "wasm = \"sub/../../acme.wasm\""),
            VALID.replace("tags = \"grammar/tags.scm\"", "tags = \"/abs/tags.scm\""),
            VALID.replace("input = [\"entry\"]\n\n[[stage]]", "\n[[stage]]"),
        ];
        for text in &cases {
            assert!(
                matches!(rejected(text), ManifestError::InvalidField { .. }),
                "{text}"
            );
        }
        let twice = VALID.replace("name = \"fix\"", "name = \"lint\"");
        assert!(matches!(rejected(&twice), ManifestError::Duplicate { .. }));
        assert!(matches!(
            rejected("[ext]\nname = 1\n"),
            ManifestError::Syntax { .. }
        ));
        assert!(matches!(
            rejected(&format!("{VALID}\nunknown = 1\n")),
            ManifestError::Syntax { .. }
        ));
    }

    const CALLS: &str = r#"
[ext]
name = "mathlib"
version = "1.0.0"
api = "nurt:ext@1.0"
kind = "native"
system_library = "libm.so.6"

[[stage]]
name = "hypot"
summary = "Length of the hypotenuse."
source = true

[[stage.param]]
name = "x"
type = "number"
summary = "First side."
required = true
position = 1

[[stage.param]]
name = "y"
type = "number"
summary = "Second side."
required = true
position = 2

[stage.call]
symbol = "hypot"
args = ["f64", "f64"]
returns = "f64"
"#;

    /// Returns the name of the field that the error refers to.
    fn field_of(error: &ManifestError) -> &'static str {
        match error {
            ManifestError::InvalidField { field, .. } => field,
            other => panic!("not an invalid field: {other:?}"),
        }
    }

    /// Covers the case: a manifest that binds commands to functions is accepted.
    #[test]
    fn a_manifest_that_binds_commands_to_functions_is_accepted() {
        let manifest = Manifest::parse(CALLS).unwrap();
        manifest.validate(HOST_API, &core()).unwrap();
        let call = manifest.stage[0].call.as_ref().unwrap();
        assert_eq!(call.args, [CParam::F64, CParam::F64]);
        assert_eq!(call.returns, CReturn::F64);
        assert_eq!(call.class(), Ok(CallClass::Float));
    }

    /// Covers the case: a call needs a native extension with only bound commands.
    #[test]
    fn a_call_needs_a_native_extension_with_only_bound_commands() {
        let wasm = CALLS
            .replace("kind = \"native\"", "kind = \"wasm\"")
            .replace("system_library = \"libm.so.6\"", "wasm = \"a.wasm\"");
        assert_eq!(field_of(&rejected(&wasm)), "stage.call");
        let unbound = format!("{CALLS}\n[[stage]]\nname = \"plain\"\nsource = true\n");
        assert_eq!(field_of(&rejected(&unbound)), "stage.call");
    }

    /// Covers the case: the library is given once and without a path.
    #[test]
    fn the_library_is_given_once_and_without_a_path() {
        let both = CALLS.replace(
            "system_library = \"libm.so.6\"",
            "system_library = \"libm.so.6\"\nlibrary = \"libm.so\"",
        );
        assert_eq!(field_of(&rejected(&both)), "ext.system_library");
        for bad in ["/lib/libm.so.6", "..\\\\libm.dll", "lib m.so", ""] {
            let text = CALLS.replace("libm.so.6", bad);
            assert_eq!(field_of(&rejected(&text)), "ext.system_library", "{bad}");
        }
        let wasm = VALID.replace("[ext]", "[ext]\nsystem_library = \"libm.so.6\"");
        assert_eq!(field_of(&rejected(&wasm)), "ext.system_library");
    }

    /// Covers the case: a signature that cannot be called is rejected.
    #[test]
    fn a_signature_that_cannot_be_called_is_rejected() {
        let mixed = CALLS.replace("args = [\"f64\", \"f64\"]", "args = [\"f64\", \"i32\"]");
        assert_eq!(field_of(&rejected(&mixed)), "stage.call");
        let wrong_result = CALLS.replace("returns = \"f64\"", "returns = \"i32\"");
        assert_eq!(field_of(&rejected(&wrong_result)), "stage.call");
        let count = CALLS.replace("args = [\"f64\", \"f64\"]", "args = [\"f64\"]");
        assert_eq!(field_of(&rejected(&count)), "stage.call.args");
        let symbol = CALLS.replace("symbol = \"hypot\"", "symbol = \"1hypot\"");
        assert_eq!(field_of(&rejected(&symbol)), "stage.call.symbol");
        let not_source = CALLS.replace("source = true", "source = false");
        assert_eq!(field_of(&rejected(&not_source)), "stage.input");
        let unknown = CALLS.replace("args = [\"f64\", \"f64\"]", "args = [\"f64\", \"float\"]");
        assert!(matches!(rejected(&unknown), ManifestError::Syntax { .. }));
    }

    /// Covers the case: the classes of signatures count machine words.
    #[test]
    fn the_classes_of_signatures_count_machine_words() {
        let call = |args: &[CParam], returns| CallEntry {
            symbol: "f".to_owned(),
            args: args.to_vec(),
            returns,
        };
        assert_eq!(call(&[], CReturn::Void).class(), Ok(CallClass::Integer));
        assert_eq!(
            call(&[CParam::Text; 6], CReturn::I32).class(),
            Ok(CallClass::Integer)
        );
        assert!(call(&[CParam::Text; 7], CReturn::I32).class().is_err());
        assert!(
            call(&[CParam::Buffer; 4], CReturn::I32).class().is_err(),
            "four buffers are eight words"
        );
        assert_eq!(
            call(&[CParam::Buffer; 3], CReturn::U64).class(),
            Ok(CallClass::Integer)
        );
        assert_eq!(
            call(&[CParam::F64; 4], CReturn::F64).class(),
            Ok(CallClass::Float)
        );
        assert!(call(&[CParam::F64; 5], CReturn::F64).class().is_err());
        assert_eq!(
            call(&[], CReturn::F64).class(),
            Ok(CallClass::Integer),
            "no arguments is an integer call that returns a number"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
