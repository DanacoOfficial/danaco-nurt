// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::management::common
// Responsibility:   Resolution of the path parameters of the provider cmdlets.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Resolution of the `-Path` and `-LiteralPath` parameters of the provider
//! cmdlets into targets: a file system path is made absolute and its
//! wildcards are expanded through the engine; a path of another provider
//! keeps its drive and the path inside the drive.

use nurt_ps_runtime::{CmdletContext, Platform, RuntimeError};

use crate::paths::{entry_info, expand_one};
use crate::providers::{ProviderKind, PsPath, parse_path};
use crate::support::{Args, not_found, unsupported};
use crate::values::{has_wildcard, unescape_wildcard, wildcard_match};

/// One target of a provider cmdlet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    /// The provider of the path.
    pub(crate) provider: ProviderKind,
    /// The drive name of a path outside the file system.
    pub(crate) drive: String,
    /// The absolute file system path, or the path inside the drive.
    pub(crate) path: String,
    /// The text as the script wrote it.
    pub(crate) original: String,
    /// Whether the text had wildcards that were expanded.
    pub(crate) wildcard: bool,
}

impl Target {
    /// The path as the script sees it: native separators for the file
    /// system.
    pub(crate) fn native(&self, platform: Platform) -> String {
        match self.provider {
            ProviderKind::FileSystem => crate::objects::native_path(platform, &self.path),
            _ => self.path.clone(),
        }
    }
}

/// The error of an operation on a provider that is not available.
pub(crate) fn provider_available(
    cx: &mut dyn CmdletContext,
    provider: ProviderKind,
) -> Result<(), RuntimeError> {
    match provider {
        ProviderKind::Registry if cx.platform() != Platform::Windows => {
            Err(RuntimeError::platform("The Registry provider", "Windows"))
        }
        ProviderKind::Certificate => Err(unsupported("The Certificate provider")),
        _ => Ok(()),
    }
}

/// Whether a path text names the drive `IIS:` of the administration
/// providers.
pub(crate) fn is_iis_path(text: &str) -> bool {
    text.get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("iis:"))
}

/// The path texts of `Path` and `LiteralPath` that name the drive `IIS:`.
/// The drive is served by `admin::iis`, which reads the configuration of the
/// web server through the engine.
pub(crate) fn iis_paths(cx: &mut dyn CmdletContext, args: &Args) -> Vec<String> {
    let (texts, _) = path_texts(cx, args);
    texts.into_iter().filter(|text| is_iis_path(text)).collect()
}

/// The path texts of the parameters `Path` and `LiteralPath`; the second
/// value tells that they are literal.
pub(crate) fn path_texts(cx: &mut dyn CmdletContext, args: &Args) -> (Vec<String>, bool) {
    let literal = args.texts(cx, "LiteralPath");
    if literal.is_empty() {
        (args.texts(cx, "Path"), false)
    } else {
        (literal, true)
    }
}

/// Resolves the path parameters into targets.
///
/// `default_here` makes a missing path mean the current location.
/// `must_exist` checks the existence of file system targets without
/// wildcards (wildcards always need matches).
///
/// # Errors
///
/// An error of a provider that is not available, or of the engine.
pub(crate) fn resolve_targets(
    cx: &mut dyn CmdletContext,
    args: &Args,
    default_here: bool,
    must_exist: bool,
) -> Result<Vec<Target>, RuntimeError> {
    let (mut texts, literal) = path_texts(cx, args);
    if texts.is_empty() && default_here {
        texts.push(".".to_owned());
    }
    resolve_texts(cx, &texts, literal, must_exist)
}

/// Resolves path texts into targets.
///
/// # Errors
///
/// As [`resolve_targets`].
pub(crate) fn resolve_texts(
    cx: &mut dyn CmdletContext,
    texts: &[String],
    literal: bool,
    must_exist: bool,
) -> Result<Vec<Target>, RuntimeError> {
    let mut targets = Vec::new();
    for text in texts {
        let parsed: PsPath = parse_path(cx, text);
        provider_available(cx, parsed.provider)?;
        match parsed.provider {
            ProviderKind::FileSystem => {
                let expanded = expand_one(cx, &parsed.path, literal)?;
                if expanded.wildcard && expanded.paths.is_empty() {
                    cx.write_error(not_found(&expanded.pattern))?;
                    continue;
                }
                for path in expanded.paths {
                    if must_exist && !expanded.wildcard && entry_info(cx, &path)?.is_none() {
                        cx.write_error(not_found(&path))?;
                        continue;
                    }
                    targets.push(Target {
                        provider: ProviderKind::FileSystem,
                        drive: String::new(),
                        path,
                        original: text.clone(),
                        wildcard: expanded.wildcard,
                    });
                }
            }
            other => {
                let wildcard = !literal && has_wildcard(&parsed.path);
                let path = if literal || !wildcard {
                    if literal {
                        parsed.path.clone()
                    } else {
                        unescape_wildcard(&parsed.path)
                    }
                } else {
                    parsed.path.clone()
                };
                targets.push(Target {
                    provider: other,
                    drive: parsed.drive.clone(),
                    path,
                    original: text.clone(),
                    wildcard,
                });
            }
        }
    }
    Ok(targets)
}

/// Whether a name passes the `-Include` and `-Exclude` patterns.
pub(crate) fn passes(name: &str, include: &[String], exclude: &[String]) -> bool {
    if !include.is_empty() && !include.iter().any(|pattern| wildcard_match(pattern, name)) {
        return false;
    }
    !exclude.iter().any(|pattern| wildcard_match(pattern, name))
}

/// The separator the platform writes between the parts of a path.
pub(crate) fn separator(platform: Platform) -> char {
    if platform == Platform::Windows {
        '\\'
    } else {
        '/'
    }
}

#[cfg(test)]
mod iis_tests {
    use super::is_iis_path;

    /// Covers the case: the drive iis is recognized without regard to case.
    #[test]
    fn the_drive_iis_is_recognized_without_regard_to_case() {
        assert!(is_iis_path("IIS:\\Sites\\Default"));
        assert!(is_iis_path("iis:/AppPools"));
        assert!(!is_iis_path("C:\\iis"));
        assert!(!is_iis_path("II"));
        assert!(!is_iis_path(""));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
