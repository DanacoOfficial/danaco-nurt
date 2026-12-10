// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::storage
// Responsibility:   The cmdlets of the Storage module on the disks, disks.* and windows.cim commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of the `Storage` module.
//!
//! On Windows the readers query the storage provider
//! (`root/Microsoft/Windows/Storage`) through `windows.cim`, so the objects
//! carry the properties of the CIM classes `MSFT_Disk` and `MSFT_Partition`.
//! `disks` lists mounted volumes on every system; `Get-Volume` is built on it,
//! and on systems other than Windows `Get-Disk` and `Get-Partition` describe
//! the mounted volumes. `Initialize-Disk` needs a `disks.initialize` command
//! that the engine does not have yet.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, Platforms, RuntimeError};

use super::support::{
    Def, Field, Kind, Prog, add_all, as_i64, change, emit, emit_matching, execute, f, flat, int,
    invalid_parameters, list, p, raw, record_text, records, shape_cim, size_literal, text,
};

const NAMESPACE: &str = "root/Microsoft/Windows/Storage";
const STORAGE_NAMESPACE_ARGUMENT: &str = "root/Microsoft/Windows/Storage";

const PARTITION_STYLES: &[(&str, &str)] = &[
    ("0", "RAW"),
    ("1", "MBR"),
    ("2", "GPT"),
    ("raw", "RAW"),
    ("mbr", "MBR"),
    ("gpt", "GPT"),
];

const DISK_FIELDS: &[Field] = &[
    f("Number", &["Number", "index"], Kind::Int),
    f(
        "FriendlyName",
        &["FriendlyName", "label", "device", "mount"],
        Kind::Text,
    ),
    f("SerialNumber", &["SerialNumber"], Kind::Text),
    f("HealthStatus", &["HealthStatus"], Kind::Raw),
    f("OperationalStatus", &["OperationalStatus"], Kind::Raw),
    f("Size", &["Size", "total"], Kind::Int),
    f(
        "PartitionStyle",
        &["PartitionStyle"],
        Kind::Map(PARTITION_STYLES),
    ),
    f("IsOffline", &["IsOffline"], Kind::Bool),
    f("Location", &["Location", "mount"], Kind::Text),
];

const PARTITION_FIELDS: &[Field] = &[
    f("DiskNumber", &["DiskNumber", "disk"], Kind::Int),
    f(
        "PartitionNumber",
        &["PartitionNumber", "number", "index"],
        Kind::Int,
    ),
    f("DriveLetter", &["DriveLetter", "drive_letter"], Kind::Text),
    f("Size", &["Size", "total"], Kind::Int),
    f("Type", &["Type", "kind"], Kind::Text),
    f("IsActive", &["IsActive"], Kind::Bool),
    f("AccessPaths", &["AccessPaths", "mount"], Kind::Raw),
];

const VOLUME_FIELDS: &[Field] = &[
    f("DriveLetter", &["drive_letter"], Kind::Text),
    f("FileSystemLabel", &["label", "FileSystemLabel"], Kind::Text),
    f(
        "FileSystem",
        &["fs", "filesystem", "fstype", "FileSystem"],
        Kind::Text,
    ),
    f("DriveType", &["type", "kind"], Kind::Title),
    f("HealthStatus", &[], Kind::Const("Healthy")),
    f("Size", &["total", "Size"], Kind::Int),
    f("SizeRemaining", &["free", "SizeRemaining"], Kind::Int),
    f("Path", &["mount", "Path"], Kind::Text),
];

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "Storage";
    let storage = Platforms {
        windows: true,
        linux: true,
        macos: false,
    };
    let defs = vec![
        Def::new("Get-Disk", MODULE, "Gets one or more disks visible to the operating system.", get_disk)
            .params(vec![
                p("Number", "int[]").position(0).from_property(),
                p("FriendlyName", "string[]"),
            ]),
        Def::new("Get-Partition", MODULE, "Returns a list of all partition objects visible on all disks.", get_partition)
            .params(vec![
                p("DiskNumber", "int[]").from_property(),
                p("DriveLetter", "string[]"),
                p("PartitionNumber", "int[]"),
            ]),
        Def::new("Get-Volume", MODULE, "Gets the specified Volume object, or all Volume objects if no filter is provided.", get_volume)
            .params(vec![
                p("DriveLetter", "string[]").position(0),
                p("FileSystemLabel", "string[]"),
                p("Path", "string[]"),
            ]),
        Def::new("Initialize-Disk", MODULE, "Initializes a RAW disk for first-time use, enabling the disk to be formatted and used to store data.", initialize_disk)
            .params(vec![
                p("Number", "int[]").position(0).from_property(),
                p("PartitionStyle", "string").one_of(&["MBR", "GPT"]),
            ])
            .changes(ConfirmImpact::Medium),
        Def::new("New-Partition", MODULE, "Creates a new partition on an existing Disk object.", new_partition)
            .params(vec![
                p("DiskNumber", "int").position(0).from_property(),
                p("Size", "long").position(1),
                p("DriveLetter", "string"),
                super::support::sw("UseMaximumSize"),
            ])
            .changes(ConfirmImpact::Medium),
        Def::new("Remove-Partition", MODULE, "Deletes the specified partition from the disk.", remove_partition)
            .params(vec![
                p("DiskNumber", "int").position(0).from_property(),
                p("PartitionNumber", "int").position(1).from_property(),
            ])
            .changes(ConfirmImpact::High),
        Def::new("Resize-Partition", MODULE, "Resizes a partition and the underlying file system.", resize_partition)
            .params(vec![
                p("DiskNumber", "int").position(0).from_property(),
                p("PartitionNumber", "int").position(1).from_property(),
                p("Size", "long").position(2).mandatory(),
            ])
            .changes(ConfirmImpact::Medium),
        Def::new("Format-Volume", MODULE, "Formats one or more existing volumes, or a new volume on an existing partition.", format_volume)
            .params(vec![
                p("DriveLetter", "string").position(0).from_property(),
                p("Path", "string"),
                p("FileSystem", "string").one_of(&["ext4", "xfs", "btrfs", "vfat", "ntfs", "exfat", "NTFS", "FAT32", "exFAT", "ReFS"]),
                p("NewFileSystemLabel", "string"),
            ])
            .changes(ConfirmImpact::High),
    ];
    let restricted: Vec<Def> = defs.into_iter().map(|def| def.platforms(storage)).collect();
    add_all(registry, platform, restricted);
}

/// Returns whether the context runs on Windows.
fn is_windows(cx: &dyn CmdletContext) -> bool {
    use nurt_ps_runtime::CallContext;
    cx.platform() == Platform::Windows
}

/// Builds the program that queries the class of the storage namespace.
fn cim_program(class: &str) -> String {
    Prog::new("windows.cim")
        .pos(class)
        .str("namespace", STORAGE_NAMESPACE_ARGUMENT)
        .build()
}

/// Returns the numbers of the parameter.
fn numbers(cx: &mut dyn CmdletContext, name: &str) -> Vec<i64> {
    list(cx, name)
        .iter()
        .filter_map(|item| item.trim().parse::<i64>().ok())
        .collect()
}

/// Implements the Get-Disk cmdlet.
fn get_disk(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let wanted = numbers(cx, "Number");
    let friendly = list(cx, "FriendlyName");
    let result = if is_windows(cx) {
        execute(cx, "windows.cim", &cim_program("MSFT_Disk"), false)?
    } else {
        execute(cx, "disks", &Prog::new("disks").build(), false)?
    };
    let mut items = Vec::new();
    for (index, record) in records(&result).iter().enumerate() {
        let mut shaped = flat(record);
        if let Some(object) = shaped.as_object_mut() {
            object
                .entry("index")
                .or_insert_with(|| serde_json::Value::from(i64::try_from(index).unwrap_or(0)));
        }
        let number = as_i64(&super::support::json_to_value(
            super::support::field_of(&shaped, &["Number", "index"])
                .unwrap_or(&serde_json::Value::Null),
        ));
        if !wanted.is_empty() && !number.is_some_and(|value| wanted.contains(&value)) {
            continue;
        }
        let name = record_text(&shaped, &["FriendlyName", "label", "device", "mount"]);
        items.push((
            name,
            shape_cim(&shaped, DISK_FIELDS, NAMESPACE, "MSFT_Disk"),
        ));
    }
    emit_matching(cx, &friendly, "FriendlyName", "MSFT_Disk", items)
}

/// Implements the Get-Partition cmdlet.
fn get_partition(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let disks = numbers(cx, "DiskNumber");
    let parts = numbers(cx, "PartitionNumber");
    let letters: Vec<String> = list(cx, "DriveLetter")
        .iter()
        .map(|letter| letter.trim_end_matches(':').to_ascii_uppercase())
        .collect();
    let result = if is_windows(cx) {
        execute(cx, "windows.cim", &cim_program("MSFT_Partition"), false)?
    } else {
        execute(cx, "disks", &Prog::new("disks").build(), false)?
    };
    let mut out = Vec::new();
    for (index, record) in records(&result).iter().enumerate() {
        let mut shaped = flat(record);
        if let Some(object) = shaped.as_object_mut() {
            object
                .entry("index")
                .or_insert_with(|| serde_json::Value::from(i64::try_from(index).unwrap_or(0) + 1));
            if let Some(letter) = drive_letter(&record_text(record, &["DriveLetter", "mount"])) {
                object.insert("drive_letter".to_owned(), serde_json::Value::from(letter));
            }
        }
        let disk = super::support::field_of(&shaped, &["DiskNumber", "disk"])
            .and_then(|value| as_i64(&super::support::json_to_value(value)));
        let part = super::support::field_of(&shaped, &["PartitionNumber", "number", "index"])
            .and_then(|value| as_i64(&super::support::json_to_value(value)));
        if !disks.is_empty() && !disk.is_some_and(|value| disks.contains(&value)) {
            continue;
        }
        if !parts.is_empty() && !part.is_some_and(|value| parts.contains(&value)) {
            continue;
        }
        let letter = record_text(&shaped, &["DriveLetter", "drive_letter"]).to_ascii_uppercase();
        if !letters.is_empty() && !letters.contains(&letter) {
            continue;
        }
        out.push(shape_cim(
            &shaped,
            PARTITION_FIELDS,
            NAMESPACE,
            "MSFT_Partition",
        ));
    }
    emit(cx, out)
}

/// The drive letter of a mount point such as `C:/`.
fn drive_letter(mount: &str) -> Option<String> {
    let mut characters = mount.chars();
    let first = characters.next()?;
    if first.is_ascii_alphabetic() && characters.next() == Some(':') {
        Some(first.to_ascii_uppercase().to_string())
    } else {
        None
    }
}

/// Implements the Get-Volume cmdlet.
fn get_volume(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let letters: Vec<String> = list(cx, "DriveLetter")
        .iter()
        .map(|letter| letter.trim_end_matches(':').to_ascii_uppercase())
        .collect();
    let labels = list(cx, "FileSystemLabel");
    let paths = list(cx, "Path");
    let result = execute(cx, "disks", &Prog::new("disks").build(), false)?;
    let mut items = Vec::new();
    for record in records(&result) {
        let mut shaped = record.clone();
        let mount = record_text(record, &["mount", "Path"]);
        if let Some(object) = shaped.as_object_mut()
            && let Some(letter) = drive_letter(&mount)
        {
            object.insert("drive_letter".to_owned(), serde_json::Value::from(letter));
        }
        let letter = record_text(&shaped, &["drive_letter"]);
        if !letters.is_empty() && !letters.contains(&letter) {
            continue;
        }
        if !paths.is_empty()
            && !paths.iter().any(|path| {
                path.trim_end_matches(['/', '\\']) == mount.trim_end_matches(['/', '\\'])
            })
        {
            continue;
        }
        let label = record_text(&shaped, &["label", "FileSystemLabel"]);
        items.push((
            label,
            shape_cim(&shaped, VOLUME_FIELDS, NAMESPACE, "MSFT_Volume"),
        ));
    }
    emit_matching(cx, &labels, "FileSystemLabel", "MSFT_Volume", items)
}

/// Implements the Initialize-Disk cmdlet.
fn initialize_disk(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let numbers = numbers(cx, "Number");
    if numbers.is_empty() {
        return Err(invalid_parameters("-Number is required."));
    }
    let style = text(cx, "PartitionStyle").unwrap_or_else(|| "GPT".to_owned());
    for number in numbers {
        let program = Prog::new("disks.initialize")
            .arg(&number.to_string())
            .word("style", &style.to_ascii_lowercase())
            .build();
        change(
            cx,
            &format!("Disk {number}"),
            "Initialize-Disk",
            "disks.initialize",
            &program,
        )?;
    }
    Ok(())
}

/// Implements the New-Partition cmdlet.
fn new_partition(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let disk =
        int(cx, "DiskNumber").ok_or_else(|| invalid_parameters("-DiskNumber is required."))?;
    let mut program = Prog::new("disks.partition")
        .arg(&disk.to_string())
        .word("action", "create");
    if let Some(size) = raw(cx, "Size").and_then(|value| as_i64(&value)) {
        program = program.word("size", &size_literal(size));
    }
    let built = program.build();
    change(
        cx,
        &format!("Disk {disk}"),
        "New-Partition",
        "disks.partition",
        &built,
    )?;
    Ok(())
}

/// Implements the Remove-Partition cmdlet.
fn remove_partition(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let disk =
        int(cx, "DiskNumber").ok_or_else(|| invalid_parameters("-DiskNumber is required."))?;
    let number = int(cx, "PartitionNumber")
        .ok_or_else(|| invalid_parameters("-PartitionNumber is required."))?;
    let program = Prog::new("disks.partition")
        .arg(&disk.to_string())
        .word("action", "delete")
        .int("number", number)
        .build();
    change(
        cx,
        &format!("Disk {disk}, partition {number}"),
        "Remove-Partition",
        "disks.partition",
        &program,
    )?;
    Ok(())
}

/// Implements the Resize-Partition cmdlet.
fn resize_partition(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let disk =
        int(cx, "DiskNumber").ok_or_else(|| invalid_parameters("-DiskNumber is required."))?;
    let number = int(cx, "PartitionNumber")
        .ok_or_else(|| invalid_parameters("-PartitionNumber is required."))?;
    let size = raw(cx, "Size")
        .and_then(|value| as_i64(&value))
        .ok_or_else(|| invalid_parameters("-Size is required."))?;
    let program = Prog::new("disks.partition")
        .arg(&disk.to_string())
        .word("action", "resize")
        .int("number", number)
        .word("size", &size_literal(size))
        .build();
    change(
        cx,
        &format!("Disk {disk}, partition {number}"),
        "Resize-Partition",
        "disks.partition",
        &program,
    )?;
    Ok(())
}

/// Implements the Format-Volume cmdlet.
fn format_volume(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let device = match (text(cx, "DriveLetter"), text(cx, "Path")) {
        (Some(letter), _) => format!("{}:", letter.trim_end_matches(':').to_ascii_uppercase()),
        (None, Some(path)) => path,
        (None, None) => {
            return Err(invalid_parameters("-DriveLetter or -Path is required."));
        }
    };
    let fs = text(cx, "FileSystem").unwrap_or_else(|| "ntfs".to_owned());
    let fs_word = match fs.to_ascii_lowercase().as_str() {
        "fat32" => "vfat".to_owned(),
        other => other.to_owned(),
    };
    let mut program = Prog::new("disks.format").pos(&device).word("fs", &fs_word);
    if let Some(label) = text(cx, "NewFileSystemLabel") {
        program = program.str("label", &label);
    }
    let built = program.build();
    change(cx, &device, "Format-Volume", "disks.format", &built)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
