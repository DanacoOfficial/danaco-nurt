// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::archive
// Responsibility:   The cmdlets of Microsoft.PowerShell.Archive on the archive.* commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of `Microsoft.PowerShell.Archive`.
//!
//! `Compress-Archive` runs `find <path> |> archive.create <destination>
//! base: <parent of path>`, so the first member of the archive is the name of
//! the path, as it is for the cmdlet of PowerShell. `-Force` removes an
//! existing destination first, in the same program. `-Update` needs a
//! command that adds to an archive; it reports `archive.update` as not
//! implemented. `Expand-Archive` runs `archive.extract`.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CallContext, CmdletContext, CommandRegistry, Platform, RuntimeError};

use super::support::{
    Def, Prog, add_all, change, flag, invalid_parameters, list, not_implemented, p, sw, text,
};

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "Microsoft.PowerShell.Archive";
    let defs = vec![
        Def::new(
            "Compress-Archive",
            MODULE,
            "Creates an archive, or zipped file, from specified files and directories.",
            compress_archive,
        )
        .params(vec![
            p("Path", "string[]")
                .position(0)
                .mandatory()
                .from_pipeline()
                .from_property(),
            p("LiteralPath", "string[]").aliases(&["PSPath"]),
            p("DestinationPath", "string").position(1).mandatory(),
            p("CompressionLevel", "string").one_of(&[
                "Optimal",
                "NoCompression",
                "Fastest",
                "Smallest",
            ]),
            sw("Update"),
            sw("Force"),
            sw("PassThru"),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Expand-Archive",
            MODULE,
            "Extracts files from a specified archive (zipped) file.",
            expand_archive,
        )
        .params(vec![
            p("Path", "string")
                .position(0)
                .mandatory()
                .from_pipeline()
                .from_property(),
            p("LiteralPath", "string").aliases(&["PSPath"]),
            p("DestinationPath", "string").position(1),
            sw("Force"),
            sw("PassThru"),
        ])
        .changes(ConfirmImpact::Medium),
    ];
    add_all(registry, platform, defs);
}

/// Returns whether the path has a file extension.
fn has_extension(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.contains('.')
}

/// Parent directory of a path, written as the path is written.
fn parent_of(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(0) => trimmed[..1].to_owned(),
        Some(position) => trimmed[..position].to_owned(),
        None => ".".to_owned(),
    }
}

/// Implements the Compress-Archive cmdlet.
fn compress_archive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let mut paths = list(cx, "Path");
    paths.extend(list(cx, "LiteralPath"));
    let destination = text(cx, "DestinationPath")
        .ok_or_else(|| invalid_parameters("-DestinationPath is required."))?;
    if flag(cx, "Update") {
        return Err(not_implemented("archive.update"));
    }
    let [path] = paths.as_slice() else {
        return Err(invalid_parameters(
            "Exactly one -Path is supported: archive.create takes the entries of one find or list.",
        ));
    };
    let destination = if has_extension(&destination) {
        destination
    } else {
        format!("{destination}.zip")
    };
    let resolved_path = cx.resolve_path(path).to_string_lossy().into_owned();
    let resolved_destination = cx.resolve_path(&destination).to_string_lossy().into_owned();
    let base = parent_of(&resolved_path);
    let level = match text(cx, "CompressionLevel").as_deref() {
        Some("NoCompression") => Some(0),
        Some("Fastest") => Some(1),
        Some("Smallest") => Some(9),
        _ => None,
    };
    let mut create = Prog::new("archive.create")
        .pos(&resolved_destination)
        .str("base", &base);
    if let Some(level) = level {
        create = create.int("level", level);
    }
    let mut program = Prog::new("find").pos(&resolved_path).pipe(&create.build());
    if flag(cx, "Force") {
        let remove = Prog::new("remove").pos(&resolved_destination);
        program = remove.then(&program);
    }
    let built = program.build();
    change(
        cx,
        &resolved_destination,
        "Compress-Archive",
        "archive.create",
        &built,
    )?;
    Ok(())
}

/// Implements the Expand-Archive cmdlet.
fn expand_archive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let path = text(cx, "Path")
        .or_else(|| text(cx, "LiteralPath"))
        .ok_or_else(|| invalid_parameters("-Path or -LiteralPath is required."))?;
    let destination =
        text(cx, "DestinationPath").unwrap_or_else(|| cx.location().to_string_lossy().into_owned());
    let resolved_path = cx.resolve_path(&path).to_string_lossy().into_owned();
    let resolved_destination = cx.resolve_path(&destination).to_string_lossy().into_owned();
    let conflict = if flag(cx, "Force") {
        "overwrite"
    } else {
        "error"
    };
    let program = Prog::new("archive.extract")
        .pos(&resolved_path)
        .str("into", &resolved_destination)
        .word("on_conflict", conflict)
        .build();
    change(
        cx,
        &resolved_destination,
        "Expand-Archive",
        "archive.extract",
        &program,
    )?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
