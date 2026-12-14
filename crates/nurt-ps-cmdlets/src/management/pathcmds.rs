// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::management::pathcmds
// Responsibility:   Resolve-Path, Convert-Path, Split-Path, Join-Path and Get-PSProvider.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Resolve-Path`, `Convert-Path`, `Split-Path`, `Join-Path` and
//! `Get-PSProvider`.

use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, RuntimeError, Value,
};

use crate::management::common::{resolve_targets, separator};
use crate::management::items::path_info;
use crate::objects::{native_path, path_root};
use crate::paths::entry_info;
use crate::providers::ProviderKind;
use crate::support::{
    Args, Flow, Run, Spec, literal_path_param, not_found, nothing, p, path_param, sw,
};
use crate::values::custom_typed;

const MODULE: &str = "Microsoft.PowerShell.Management";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_resolve_path(registry, platform);
    register_split_path(registry, platform);
    register_join_path(registry, platform);
}

/// Performs the step of `register` that covers `Resolve-Path`.
fn register_resolve_path(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Resolve-Path",
        MODULE,
        "Resolves the wildcard characters in a path, and displays the path contents.",
    )
    .aliases(&["rvpa"])
    .params(vec![
        path_param(),
        literal_path_param(),
        sw("Relative"),
        p("RelativeBasePath", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), resolve_path_step, nothing)
    });

    Spec::new(
        "Convert-Path",
        MODULE,
        "Converts a path from a PowerShell path to a PowerShell provider path.",
    )
    .aliases(&["cvpa"])
    .params(vec![path_param(), literal_path_param()])
    .add(registry, platform, || {
        Flow::boxed((), convert_path_step, nothing)
    });
}

/// Performs the step of `register` that covers `Split-Path`.
fn register_split_path(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Split-Path",
        MODULE,
        "Returns the specified part of a path.",
    )
    .params(vec![
        p("Path", "string[]")
            .position(0)
            .from_pipeline()
            .from_property()
            .sets(&[
                "ParentSet",
                "LeafSet",
                "LeafBaseSet",
                "ExtensionSet",
                "QualifierSet",
                "NoQualifierSet",
                "IsAbsoluteSet",
            ]),
        literal_path_param(),
        sw("Qualifier").sets(&["QualifierSet"]),
        sw("NoQualifier").sets(&["NoQualifierSet"]),
        sw("Parent").sets(&["ParentSet"]),
        sw("Leaf").sets(&["LeafSet"]),
        sw("LeafBase").sets(&["LeafBaseSet"]),
        sw("Extension").sets(&["ExtensionSet"]),
        sw("IsAbsolute").sets(&["IsAbsoluteSet"]),
        sw("Resolve"),
    ])
    .default_set("ParentSet")
    .add(registry, platform, || {
        Flow::boxed((), split_path_step, nothing)
    });
}

/// Performs the step of `register` that covers `Join-Path`.
fn register_join_path(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Join-Path",
        MODULE,
        "Combines a path and a child path into a single path.",
    )
    .params(vec![
        p("Path", "string[]")
            .position(0)
            .mandatory()
            .from_pipeline()
            .from_property(),
        p("ChildPath", "string").position(1).mandatory(),
        p("AdditionalChildPath", "string[]").position(2).remaining(),
        sw("Resolve"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), join_path_step, nothing)
    });

    Spec::new(
        "Get-PSProvider",
        MODULE,
        "Gets information about the specified PowerShell provider.",
    )
    .params(vec![p("PSProvider", "string[]").position(0)])
    .add(registry, platform, || {
        Flow::boxed((), get_provider_step, nothing)
    });
}

/// Splits a path into the qualifier (`C:`), the rest and whether the path is
/// absolute.
pub(crate) fn qualifier_of(path: &str) -> (String, &str) {
    let bytes = path.as_bytes();
    if matches!(bytes, [letter, b':', ..] if letter.is_ascii_alphabetic()) {
        return (path[..2].to_owned(), &path[2..]);
    }
    if let Some(index) = path.find(':') {
        let name = &path[..index];
        if !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !path[index + 1..].starts_with(':')
            && !path[..index].contains(['/', '\\'])
        {
            return (path[..=index].to_owned(), &path[index + 1..]);
        }
    }
    (String::new(), path)
}

/// The parent of a path as `Split-Path -Parent` prints it.
pub(crate) fn parent_text(path: &str) -> String {
    let (qualifier, rest) = qualifier_of(path);
    let trimmed = rest.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    match trimmed.rfind(['/', '\\']) {
        Some(0) => {
            if qualifier.is_empty() {
                "/".to_owned()
            } else {
                format!("{qualifier}{}", &trimmed[..1])
            }
        }
        Some(cut) => format!("{qualifier}{}", &trimmed[..cut]),
        None => {
            if qualifier.is_empty() {
                String::new()
            } else {
                format!("{qualifier}\\")
            }
        }
    }
}

/// The last component of a path as `Split-Path -Leaf` prints it.
pub(crate) fn leaf_text(path: &str) -> String {
    let (_, rest) = qualifier_of(path);
    let trimmed = rest.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(cut) => trimmed[cut + 1..].to_owned(),
        None => trimmed.to_owned(),
    }
}

/// The extension of a leaf with its dot, or an empty text.
pub(crate) fn extension_of(leaf: &str) -> String {
    match leaf.rfind('.') {
        Some(0) | None => String::new(),
        Some(cut) => leaf[cut..].to_owned(),
    }
}

/// Whether a path is absolute on `platform`.
pub(crate) fn is_absolute_path(platform: Platform, path: &str) -> bool {
    let (qualifier, rest) = qualifier_of(path);
    if platform == Platform::Windows {
        return !qualifier.is_empty() && rest.starts_with(['/', '\\']) || path.starts_with("\\\\");
    }
    path.starts_with('/') || (!qualifier.is_empty() && qualifier.len() > 2)
}

/// Joins path parts with the separator of the platform, without doubled
/// separators.
pub(crate) fn join_parts(platform: Platform, base: &str, child: &str) -> String {
    let sep = separator(platform);
    let child = child.trim_start_matches(['/', '\\']);
    if base.is_empty() {
        return child.to_owned();
    }
    if child.is_empty() {
        return if base.ends_with(['/', '\\']) {
            base.to_owned()
        } else {
            format!("{base}{sep}")
        };
    }
    let trimmed = base.trim_end_matches(['/', '\\']);
    let head = if trimmed.is_empty() { base } else { trimmed };
    let joined = if head.ends_with(['/', '\\']) {
        format!("{head}{child}")
    } else {
        format!("{head}{sep}{child}")
    };
    if platform == Platform::Windows {
        joined.replace('/', "\\")
    } else {
        joined
    }
}

/// `./a/b` for `path` below `base`, or `../x` above it.
pub(crate) fn relative_to(platform: Platform, base: &str, path: &str) -> String {
    let sep = separator(platform);
    let split = |text: &str| -> Vec<String> {
        text.split(['/', '\\'])
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let from = split(base);
    let to = split(path);
    let same = |a: &String, b: &String| {
        if platform == Platform::Windows {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    let mut common = 0;
    while let (Some(left), Some(right)) = (from.get(common), to.get(common))
        && same(left, right)
    {
        common += 1;
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..from.len() {
        parts.push("..".to_owned());
    }
    for part in to.iter().skip(common) {
        parts.push(part.clone());
    }
    if parts.is_empty() {
        return format!(".{sep}");
    }
    let joined = parts.join(&sep.to_string());
    if parts.first().is_some_and(|part| part == "..") {
        joined
    } else {
        format!(".{sep}{joined}")
    }
}

/// Returns the provider drive of the path.
fn provider_drive(platform: Platform, path: &str) -> String {
    if platform == Platform::Windows {
        let root = path_root(path);
        root.trim_end_matches(['\\', '/'])
            .trim_end_matches(':')
            .to_owned()
    } else {
        "/".to_owned()
    }
}

/// Implements the Resolve-Path cmdlet.
fn resolve_path_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let platform = cx.platform();
    let base = match args.text(cx, "RelativeBasePath") {
        Some(text) => cx.resolve_path(&text).to_string_lossy().into_owned(),
        None => cx.location().to_string_lossy().into_owned(),
    };
    let targets = resolve_targets(cx, args, false, true)?;
    for target in targets {
        match target.provider {
            ProviderKind::FileSystem => {
                let native = native_path(platform, &target.path);
                if args.flag("Relative") {
                    cx.write_object(Value::from(relative_to(platform, &base, &target.path)))?;
                } else {
                    let drive = provider_drive(platform, &target.path);
                    cx.write_object(path_info(
                        &native,
                        &native,
                        &ProviderKind::FileSystem.qualified_name(),
                        &drive,
                    ))?;
                }
            }
            other => {
                let shown = format!("{}:{}", target.drive, target.path);
                if args.flag("Relative") {
                    cx.write_object(Value::from(shown))?;
                } else {
                    cx.write_object(path_info(
                        &shown,
                        &target.path,
                        &other.qualified_name(),
                        &target.drive,
                    ))?;
                }
            }
        }
    }
    Ok(())
}

/// Implements the Convert-Path cmdlet.
fn convert_path_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let platform = cx.platform();
    for target in resolve_targets(cx, args, false, true)? {
        cx.write_object(Value::from(target.native(platform)))?;
    }
    Ok(())
}

/// Implements the Split-Path cmdlet.
fn split_path_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let platform = cx.platform();
    let literal = args.texts(cx, "LiteralPath");
    let texts = if literal.is_empty() {
        args.texts(cx, "Path")
    } else {
        literal
    };
    for text in texts {
        if args.flag("Resolve") {
            let found = crate::management::common::resolve_texts(
                cx,
                std::slice::from_ref(&text),
                false,
                true,
            )?;
            for target in found {
                let native = target.native(platform);
                let part = split_part(cx, args, platform, &native)?;
                if let Some(part) = part {
                    cx.write_object(part)?;
                }
            }
            continue;
        }
        if let Some(part) = split_part(cx, args, platform, &text)? {
            cx.write_object(part)?;
        }
    }
    Ok(())
}

/// Returns the requested part of the path.
fn split_part(
    cx: &mut dyn CmdletContext,
    args: &Args,
    platform: Platform,
    text: &str,
) -> Result<Option<Value>, RuntimeError> {
    if args.flag("IsAbsolute") {
        return Ok(Some(Value::Bool(is_absolute_path(platform, text))));
    }
    if args.flag("Qualifier") {
        let (qualifier, _) = qualifier_of(text);
        if qualifier.is_empty() {
            cx.write_error(
                RuntimeError::argument(format!(
                    "Cannot parse path '{text}' because it does not have a qualifier."
                ))
                .with_id("ParsePathFormatError")
                .with_category(ErrorCategory::InvalidArgument),
            )?;
            return Ok(None);
        }
        return Ok(Some(Value::from(qualifier)));
    }
    if args.flag("NoQualifier") {
        let (_, rest) = qualifier_of(text);
        return Ok(Some(Value::from(rest)));
    }
    if args.flag("Leaf") {
        return Ok(Some(Value::from(leaf_text(text))));
    }
    if args.flag("LeafBase") {
        let leaf = leaf_text(text);
        let extension = extension_of(&leaf);
        return Ok(Some(Value::from(
            leaf[..leaf.len() - extension.len()].to_owned(),
        )));
    }
    if args.flag("Extension") {
        return Ok(Some(Value::from(extension_of(&leaf_text(text)))));
    }
    Ok(Some(Value::from(parent_text(text))))
}

/// Implements the Join-Path cmdlet.
fn join_path_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let platform = cx.platform();
    let child = args.text(cx, "ChildPath").unwrap_or_default();
    let more = args.texts(cx, "AdditionalChildPath");
    for base in args.texts(cx, "Path") {
        let mut joined = join_parts(platform, &base, &child);
        for part in &more {
            joined = join_parts(platform, &joined, part);
        }
        if args.flag("Resolve") {
            let found =
                crate::management::common::resolve_texts(cx, &[joined.clone()], false, false)?;
            if found.is_empty() {
                continue;
            }
            for target in found {
                if target.provider == ProviderKind::FileSystem
                    && entry_info(cx, &target.path)?.is_none()
                {
                    cx.write_error(not_found(&target.path))?;
                    continue;
                }
                cx.write_object(Value::from(joined.clone()))?;
            }
            continue;
        }
        cx.write_object(Value::from(joined))?;
    }
    Ok(())
}

/// Implements the Get-PSProvider cmdlet.
fn get_provider_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let wanted = args.texts(cx, "PSProvider");
    let platform = cx.platform();
    let drives = cx.session().drives();
    let mut kinds = vec![
        ProviderKind::Alias,
        ProviderKind::Environment,
        ProviderKind::FileSystem,
        ProviderKind::Function,
        ProviderKind::Variable,
    ];
    if platform == Platform::Windows {
        kinds.insert(3, ProviderKind::Registry);
    }
    for kind in kinds {
        if !wanted.is_empty()
            && !wanted
                .iter()
                .any(|pattern| crate::values::wildcard_match(pattern, kind.name()))
        {
            continue;
        }
        let mine: Vec<Value> = drives
            .iter()
            .filter(|drive| drive.provider.eq_ignore_ascii_case(kind.name()))
            .map(|drive| {
                custom_typed(
                    &["System.Management.Automation.PSDriveInfo", "System.Object"],
                    vec![
                        ("Name", Value::from(drive.name.as_str())),
                        ("Provider", Value::from(kind.qualified_name())),
                        ("Root", Value::from(drive.root.as_str())),
                        ("Description", Value::from(drive.description.as_str())),
                    ],
                )
            })
            .collect();
        let capabilities = match kind {
            ProviderKind::FileSystem => "Filter, ShouldProcess, Credentials",
            ProviderKind::Registry => "ShouldProcess, Transactions",
            _ => "ShouldProcess",
        };
        let module = "Microsoft.PowerShell.Core";
        cx.write_object(custom_typed(
            &["System.Management.Automation.ProviderInfo", "System.Object"],
            vec![
                ("Name", Value::from(kind.name())),
                ("PSSnapIn", Value::from(module)),
                ("ModuleName", Value::from(module)),
                ("Module", Value::Null),
                ("Description", Value::from("")),
                ("Capabilities", Value::from(capabilities)),
                ("Home", Value::from(cx.env_var("HOME").unwrap_or_default())),
                ("Drives", Value::array(mine)),
            ],
        ))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use nurt_ps_runtime::Platform;

    use super::{
        extension_of, is_absolute_path, join_parts, leaf_text, parent_text, qualifier_of,
        relative_to,
    };

    /// Covers the case: parents.
    #[test]
    fn parents() {
        assert_eq!(parent_text("/tmp/a.txt"), "/tmp");
        assert_eq!(parent_text("/tmp"), "/");
        assert_eq!(parent_text("a"), "");
        assert_eq!(parent_text("a/b"), "a");
        assert_eq!(parent_text("C:\\a\\b"), "C:\\a");
        assert_eq!(parent_text("C:\\a"), "C:\\");
        assert_eq!(parent_text("/tmp/"), "/");
    }

    /// Covers the case: leaves and extensions.
    #[test]
    fn leaves_and_extensions() {
        assert_eq!(leaf_text("/tmp/a.tar.gz"), "a.tar.gz");
        assert_eq!(leaf_text("C:\\x\\y.txt"), "y.txt");
        assert_eq!(leaf_text("/tmp/dir/"), "dir");
        assert_eq!(extension_of("a.tar.gz"), ".gz");
        assert_eq!(extension_of(".bashrc"), "");
        assert_eq!(extension_of("noext"), "");
    }

    /// Covers the case: qualifiers.
    #[test]
    fn qualifiers() {
        assert_eq!(qualifier_of("C:\\a"), ("C:".to_owned(), "\\a"));
        assert_eq!(qualifier_of("/tmp").0, "");
        assert_eq!(qualifier_of("Env:PATH"), ("Env:".to_owned(), "PATH"));
    }

    /// Covers the case: absolute paths.
    #[test]
    fn absolute_paths() {
        assert!(is_absolute_path(Platform::Linux, "/tmp"));
        assert!(!is_absolute_path(Platform::Linux, "tmp"));
        assert!(is_absolute_path(Platform::Windows, "C:\\tmp"));
        assert!(!is_absolute_path(Platform::Windows, "C:tmp"));
        assert!(!is_absolute_path(Platform::Windows, "tmp"));
    }

    /// Covers the case: joins.
    #[test]
    fn joins() {
        assert_eq!(join_parts(Platform::Linux, "/tmp", "a"), "/tmp/a");
        assert_eq!(join_parts(Platform::Linux, "/tmp/", "/a"), "/tmp/a");
        assert_eq!(join_parts(Platform::Linux, "/", "a"), "/a");
        assert_eq!(join_parts(Platform::Linux, "", "a"), "a");
        assert_eq!(join_parts(Platform::Windows, "C:\\t", "a"), "C:\\t\\a");
        assert_eq!(join_parts(Platform::Windows, "C:/t", "a/b"), "C:\\t\\a\\b");
    }

    /// Covers the case: relative paths.
    #[test]
    fn relative_paths() {
        assert_eq!(relative_to(Platform::Linux, "/work", "/work/a/b"), "./a/b");
        assert_eq!(relative_to(Platform::Linux, "/work/x", "/work/a"), "../a");
        assert_eq!(relative_to(Platform::Linux, "/work", "/work"), "./");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
