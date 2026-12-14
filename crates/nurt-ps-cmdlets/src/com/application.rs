// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::com::application
// Responsibility:   The Shell.Application object with its Folder, FolderItems and FolderItem objects.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `Shell.Application` object.
//!
//! | Member | Realisation |
//! |---|---|
//! | `Namespace(folder)` | a folder object for a directory, a `.zip` file or a number of `ShellSpecialFolderConstants` |
//! | `Folder.Items()` | the entries of the directory, or the members of the archive from `archive.list` |
//! | `Folder.CopyHere(item)` | `copy … into:` for files, `archive.extract … into:` for the members of an archive |
//! | `Folder.MoveHere(item)` | `move … into:` for files |
//! | `Folder.NewFolder(name)` | `create … type: directory` |
//! | `ShellExecute`, `Open` | `run [...] background: true` |
//! | `Windows()` | an empty collection |
//!
//! Adding files to an archive (`CopyHere` on a `.zip` folder) needs
//! `archive.update`, which the engine does not have: it is reported as
//! `E_COM_UNSUPPORTED`. The options of `CopyHere` (progress dialog, answers)
//! are ignored.

use std::path::PathBuf;

use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{CallContext, MemberInfo, RuntimeError, Value};

use super::collection::Collection;
use super::filesystem::display;
use super::paths::{
    date_of, extension_name, file_name, folder_not_found, int_arg, normalize, path_text,
    required_text, text_arg, unsupported_member,
};
use super::shell::special_folders;
use super::{Node, Source, source_of, wrap};
use crate::admin::support::{Prog, record_text, records, run_on, split_command_line};

const PROG_ID: &str = "Shell.Application";

/// The object of the class `Shell.Application`.
#[derive(Debug)]
pub(crate) struct ShellApplication;

/// Returns the value of the environment variable.
fn variable(cx: &dyn CallContext, name: &str) -> Option<String> {
    cx.environment()
        .into_iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

/// The folder of a `ShellSpecialFolderConstants` number.
fn constant_path(cx: &dyn CallContext, number: i64) -> Option<PathBuf> {
    let named = |wanted: &str| {
        special_folders(cx)
            .into_iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, path)| PathBuf::from(path))
    };
    match number {
        0 | 16 => named("Desktop"),
        2 => named("Programs"),
        5 => named("MyDocuments"),
        6 => named("Favorites"),
        7 => named("Startup"),
        8 => named("Recent"),
        9 => named("SendTo"),
        11 => named("StartMenu"),
        19 => named("NetHood"),
        20 => named("Fonts"),
        21 => named("Templates"),
        22 => named("AllUsersStartMenu"),
        23 => named("AllUsersPrograms"),
        24 => named("AllUsersStartup"),
        25 => named("AllUsersDesktop"),
        26 => variable(cx, "APPDATA").map(PathBuf::from),
        28 => variable(cx, "LOCALAPPDATA").map(PathBuf::from),
        35 => variable(cx, "ProgramData").map(PathBuf::from),
        36 => variable(cx, "WINDIR").map(PathBuf::from),
        37 => variable(cx, "WINDIR").map(|root| PathBuf::from(format!("{root}\\System32"))),
        38 => variable(cx, "ProgramFiles").map(PathBuf::from),
        40 => variable(cx, "USERPROFILE").map(PathBuf::from),
        42 => variable(cx, "ProgramFiles(x86)").map(PathBuf::from),
        _ => None,
    }
}

/// Returns whether the path is a zip archive.
fn is_zip(path: &std::path::Path) -> bool {
    path.is_file() && extension_name(&path_text(path)).eq_ignore_ascii_case("zip")
}

/// A folder of the shell: a directory, or a folder inside a `.zip` file.
#[derive(Debug)]
struct ShellFolder {
    path: PathBuf,
    zip_prefix: Option<String>,
}

/// Returns the folder object for the argument of the namespace call.
fn namespace(cx: &mut dyn CallContext, argument: &Value) -> Result<Value, RuntimeError> {
    let path = match argument {
        Value::String(text) => normalize(&cx.resolve_path(text)),
        other => match int_arg(std::slice::from_ref(other), 0) {
            Some(number) => match constant_path(&*cx, number) {
                Some(path) => path,
                None => return Ok(Value::Null),
            },
            None => {
                let text = cx.to_text(other);
                normalize(&cx.resolve_path(&text))
            }
        },
    };
    if path.is_dir() {
        return Ok(wrap(ShellFolder {
            path,
            zip_prefix: None,
        }));
    }
    if is_zip(&path) {
        return Ok(wrap(ShellFolder {
            path,
            zip_prefix: Some(String::new()),
        }));
    }
    Ok(Value::Null)
}

/// A member of the list of an archive that is a direct child of `prefix`.
struct ZipChild {
    member: String,
    directory: bool,
    size: i64,
}

/// Returns the children of the folder inside the zip archive.
fn zip_children(
    cx: &mut dyn CallContext,
    archive: &std::path::Path,
    prefix: &str,
) -> Result<Vec<ZipChild>, RuntimeError> {
    let program = Prog::new("archive.list").pos(&path_text(archive)).build();
    let result = run_on(&*cx, "archive.list", &program, false)?;
    let mut children: Vec<ZipChild> = Vec::new();
    for record in records(&result) {
        let full = record_text(record, &["path"]);
        let trimmed = full.trim_end_matches('/');
        let Some(rest) = trimmed.strip_prefix(prefix) else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        let (segment, nested) = match rest.split_once('/') {
            Some((head, _)) => (head, true),
            None => (rest, false),
        };
        let member = format!("{prefix}{segment}");
        let directory = nested || record_text(record, &["type"]) == "directory";
        if let Some(existing) = children.iter_mut().find(|child| child.member == member) {
            existing.directory = existing.directory || directory;
            continue;
        }
        children.push(ZipChild {
            member,
            directory,
            size: record
                .get("size")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0),
        });
    }
    Ok(children)
}

impl ShellFolder {
    /// Returns the items of the folder.
    fn items(&self, cx: &mut dyn CallContext) -> Result<Vec<Value>, RuntimeError> {
        match &self.zip_prefix {
            None => {
                let mut paths: Vec<PathBuf> = std::fs::read_dir(&self.path)
                    .map_err(|_| folder_not_found(&display(&self.path)))?
                    .flatten()
                    .map(|entry| entry.path())
                    .collect();
                paths.sort_by_key(|path| path_text(path).to_lowercase());
                Ok(paths
                    .into_iter()
                    .map(|path| wrap(FolderItem::file_system(path)))
                    .collect())
            }
            Some(prefix) => Ok(zip_children(cx, &self.path, prefix)?
                .into_iter()
                .map(|child| {
                    wrap(FolderItem {
                        location: ItemLocation::Zip {
                            archive: self.path.clone(),
                            member: child.member,
                            directory: child.directory,
                            size: child.size,
                        },
                    })
                })
                .collect()),
        }
    }

    /// Returns the title of the folder.
    fn title(&self) -> String {
        match &self.zip_prefix {
            Some(prefix) if !prefix.is_empty() => file_name(prefix.trim_end_matches('/')),
            _ => file_name(&display(&self.path)),
        }
    }

    /// Returns the item that represents the folder.
    fn folder_item(&self) -> FolderItem {
        match &self.zip_prefix {
            Some(prefix) if !prefix.is_empty() => FolderItem {
                location: ItemLocation::Zip {
                    archive: self.path.clone(),
                    member: prefix.trim_end_matches('/').to_owned(),
                    directory: true,
                    size: 0,
                },
            },
            _ => FolderItem::file_system(self.path.clone()),
        }
    }
}

/// Every source that a `CopyHere` or `MoveHere` argument stands for.
fn flatten(source: Source, out: &mut Vec<Source>) {
    match source {
        Source::Many(items) => {
            for item in items {
                flatten(item, out);
            }
        }
        other => out.push(other),
    }
}

/// Transfers the items of the argument into the destination.
fn transfer_into(
    cx: &mut dyn CallContext,
    destination: &std::path::Path,
    argument: &Value,
    moving: bool,
) -> Result<(), RuntimeError> {
    let source = match argument {
        Value::String(text) => Source::Path(normalize(&cx.resolve_path(text))),
        other => source_of(other).ok_or_else(|| super::paths::missing_argument("CopyHere"))?,
    };
    let mut sources = Vec::new();
    flatten(source, &mut sources);
    let target = path_text(destination);
    let mut program: Option<Prog> = None;
    for source in sources {
        let statement = match source {
            Source::Path(path) => {
                let command = if moving { "move" } else { "copy" };
                Prog::new(command)
                    .pos(&path_text(&path))
                    .str("into", &target)
                    .word("on_conflict", "overwrite")
            }
            Source::ZipAll { archive } if !moving => Prog::new("archive.extract")
                .pos(&path_text(&archive))
                .str("into", &target),
            Source::ZipMember {
                archive,
                member,
                directory,
            } if !moving => {
                let pattern = if directory {
                    format!("{member}/**")
                } else {
                    member
                };
                Prog::new("archive.extract")
                    .pos(&path_text(&archive))
                    .str("into", &target)
                    .str("only", &pattern)
            }
            _ => {
                return Err(unsupported_member(
                    PROG_ID,
                    "MoveHere",
                    "the members of an archive cannot be moved out of it",
                ));
            }
        };
        program = Some(match program {
            Some(existing) => existing.then(&statement),
            None => statement,
        });
    }
    if let Some(program) = program {
        let command = if moving { "move" } else { "copy" };
        run_on(&*cx, command, &program.build(), false)?;
    }
    Ok(())
}

impl Node for ShellFolder {
    /// Returns the class name of the folder object.
    fn class(&self) -> &'static str {
        "Folder3"
    }

    /// Returns the members of the folder object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("ParentFolder", "Folder ParentFolder {get;}"),
            MemberInfo::property("Self", "FolderItem Self {get;}"),
            MemberInfo::property("Title", "string Title {get;}"),
            MemberInfo::method("CopyHere", "void CopyHere (Variant, Variant)"),
            MemberInfo::method("Items", "FolderItems Items ()"),
            MemberInfo::method("MoveHere", "void MoveHere (Variant, Variant)"),
            MemberInfo::method("NewFolder", "void NewFolder (string, Variant)"),
            MemberInfo::method("ParseName", "FolderItem ParseName (string)"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        match name.to_ascii_lowercase().as_str() {
            "title" => Ok(Some(Value::from(self.title()))),
            "self" => Ok(Some(wrap(self.folder_item()))),
            "parentfolder" => Ok(Some(match (&self.zip_prefix, self.path.parent()) {
                (None, Some(parent)) if !parent.as_os_str().is_empty() => wrap(ShellFolder {
                    path: parent.to_path_buf(),
                    zip_prefix: None,
                }),
                _ => Value::Null,
            })),
            _ => Ok(None),
        }
    }

    /// Calls the method of the folder object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        match name.to_ascii_lowercase().as_str() {
            "items" => {
                let items = self.items(cx)?;
                let whole = self
                    .zip_prefix
                    .as_ref()
                    .and_then(|prefix| prefix.is_empty().then(|| self.path.clone()));
                Ok(Some(wrap(FolderItems { items, whole })))
            }
            "parsename" => {
                let wanted = required_text(cx, args, 0, "ParseName")?;
                let found = self.items(cx)?.into_iter().find(|item| {
                    source_of(item).is_some_and(|source| match source {
                        Source::Path(path) => {
                            file_name(&path_text(&path)).eq_ignore_ascii_case(&wanted)
                        }
                        Source::ZipMember { member, .. } => {
                            file_name(&member).eq_ignore_ascii_case(&wanted)
                        }
                        _ => false,
                    })
                });
                Ok(Some(found.unwrap_or(Value::Null)))
            }
            "copyhere" | "movehere" => {
                if self.zip_prefix.is_some() {
                    return Err(unsupported_member(
                        PROG_ID,
                        "CopyHere",
                        "adding files to an archive needs the command archive.update",
                    ));
                }
                let argument = args
                    .first()
                    .ok_or_else(|| super::paths::missing_argument("CopyHere"))?;
                transfer_into(
                    cx,
                    &self.path,
                    argument,
                    name.eq_ignore_ascii_case("MoveHere"),
                )?;
                Ok(Some(Value::AutomationNull))
            }
            "newfolder" => {
                if self.zip_prefix.is_some() {
                    return Err(unsupported_member(
                        PROG_ID,
                        "NewFolder",
                        "folders cannot be added to an archive",
                    ));
                }
                let child = required_text(cx, args, 0, "NewFolder")?;
                let path = self.path.join(&child);
                let program = Prog::new("create")
                    .pos(&path_text(&path))
                    .word("type", "directory")
                    .build();
                run_on(&*cx, "create", &program, false)?;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the text form of the object.
    fn text(&self) -> String {
        "System.__ComObject".to_owned()
    }
}

/// Where a folder item is.
#[derive(Debug)]
enum ItemLocation {
    FileSystem(PathBuf),
    Zip {
        archive: PathBuf,
        member: String,
        directory: bool,
        size: i64,
    },
}

/// The object `FolderItem`.
#[derive(Debug)]
struct FolderItem {
    location: ItemLocation,
}

impl FolderItem {
    /// Creates the item of the file system path.
    fn file_system(path: PathBuf) -> Self {
        FolderItem {
            location: ItemLocation::FileSystem(path),
        }
    }
}

impl Node for FolderItem {
    /// Returns the class name of the item object.
    fn class(&self) -> &'static str {
        "FolderItem"
    }

    /// Returns the members of the item object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("IsFolder", "bool IsFolder {get;}"),
            MemberInfo::property("IsLink", "bool IsLink {get;}"),
            MemberInfo::property("ModifyDate", "datetime ModifyDate {get;}"),
            MemberInfo::property("Name", "string Name {get;}"),
            MemberInfo::property("Path", "string Path {get;}"),
            MemberInfo::property("Size", "long Size {get;}"),
            MemberInfo::property("Type", "string Type {get;}"),
            MemberInfo::method("GetFolder", "Folder GetFolder ()"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        let lower = name.to_ascii_lowercase();
        let value = match (&self.location, lower.as_str()) {
            (ItemLocation::FileSystem(path), "name") => Value::from(file_name(&display(path))),
            (ItemLocation::Zip { member, .. }, "name") => Value::from(file_name(member)),
            (ItemLocation::FileSystem(path), "path") => Value::from(display(path)),
            (
                ItemLocation::Zip {
                    archive, member, ..
                },
                "path",
            ) => Value::from(format!(
                "{}\\{}",
                display(archive),
                member.replace('/', "\\")
            )),
            (ItemLocation::FileSystem(path), "isfolder") => {
                Value::Bool(path.is_dir() || is_zip(path))
            }
            (ItemLocation::Zip { directory, .. }, "isfolder") => Value::Bool(*directory),
            (_, "islink") => Value::Bool(false),
            (ItemLocation::FileSystem(path), "size") => Value::Int64(
                std::fs::metadata(path)
                    .map_or(0, |meta| i64::try_from(meta.len()).unwrap_or(i64::MAX)),
            ),
            (ItemLocation::Zip { size, .. }, "size") => Value::Int64(*size),
            (ItemLocation::FileSystem(path), "modifydate") => {
                date_of(std::fs::metadata(path).and_then(|meta| meta.modified()))
            }
            (ItemLocation::Zip { .. }, "modifydate") => Value::Null,
            (ItemLocation::FileSystem(path), "type") => Value::from(if path.is_dir() {
                "File folder".to_owned()
            } else {
                match extension_name(&path_text(path))
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "" => "File".to_owned(),
                    "txt" => "Text Document".to_owned(),
                    other => format!("{} File", other.to_ascii_uppercase()),
                }
            }),
            (ItemLocation::Zip { directory, .. }, "type") => {
                Value::from(if *directory { "File folder" } else { "File" })
            }
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Calls the method of the item object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (args, cx);
        if !name.eq_ignore_ascii_case("GetFolder") {
            return Ok(None);
        }
        let folder = match &self.location {
            ItemLocation::FileSystem(path) if path.is_dir() => wrap(ShellFolder {
                path: path.clone(),
                zip_prefix: None,
            }),
            ItemLocation::FileSystem(path) if is_zip(path) => wrap(ShellFolder {
                path: path.clone(),
                zip_prefix: Some(String::new()),
            }),
            ItemLocation::Zip {
                archive,
                member,
                directory: true,
                ..
            } => wrap(ShellFolder {
                path: archive.clone(),
                zip_prefix: Some(format!("{member}/")),
            }),
            _ => Value::Null,
        };
        Ok(Some(folder))
    }

    /// Returns the source of the item.
    fn source(&self) -> Option<Source> {
        Some(match &self.location {
            ItemLocation::FileSystem(path) => Source::Path(path.clone()),
            ItemLocation::Zip {
                archive,
                member,
                directory,
                ..
            } => Source::ZipMember {
                archive: archive.clone(),
                member: member.clone(),
                directory: *directory,
            },
        })
    }

    /// Returns the text form of the item.
    fn text(&self) -> String {
        match &self.location {
            ItemLocation::FileSystem(path) => file_name(&display(path)),
            ItemLocation::Zip { member, .. } => file_name(member),
        }
    }
}

/// The object `FolderItems`.
#[derive(Debug)]
struct FolderItems {
    items: Vec<Value>,
    whole: Option<PathBuf>,
}

impl Node for FolderItems {
    /// Returns the class name of the items collection.
    fn class(&self) -> &'static str {
        "FolderItems"
    }

    /// Returns the members of the items collection.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("Count", "int Count {get;}"),
            MemberInfo::method("Item", "FolderItem Item (Variant)"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        if name.eq_ignore_ascii_case("Count") {
            return Ok(Some(Value::Int32(
                i32::try_from(self.items.len()).unwrap_or(i32::MAX),
            )));
        }
        Ok(None)
    }

    /// Calls the method of the items collection.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        if name.eq_ignore_ascii_case("Item") {
            let found = int_arg(args, 0)
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| self.items.get(index).cloned());
            let _ = text_arg(cx, args, 0);
            return Ok(Some(found.unwrap_or(Value::Null)));
        }
        self.get(name, cx)
    }

    /// Returns the items of the collection for enumeration.
    fn items(&self, cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        let _ = cx;
        Some(self.items.clone())
    }

    /// Returns the item at the index.
    fn index(
        &self,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        let found = int_arg(std::slice::from_ref(index), 0)
            .and_then(|position| usize::try_from(position).ok())
            .and_then(|position| self.items.get(position).cloned());
        Ok(Some(found.unwrap_or(Value::Null)))
    }

    /// Returns the source of the collection.
    fn source(&self) -> Option<Source> {
        if let Some(archive) = &self.whole {
            return Some(Source::ZipAll {
                archive: archive.clone(),
            });
        }
        Some(Source::Many(
            self.items.iter().filter_map(source_of).collect(),
        ))
    }
}

/// The program that `ShellExecute` and `Open` start.
fn start_argv(file: &str, arguments: &str) -> Vec<String> {
    let mut argv = vec![file.to_owned()];
    argv.extend(split_command_line(arguments));
    let extension = extension_name(file).to_ascii_lowercase();
    if matches!(extension.as_str(), "exe" | "com" | "bat" | "cmd") {
        return argv;
    }
    let mut command = vec![
        "cmd.exe".to_owned(),
        "/c".to_owned(),
        "start".to_owned(),
        String::new(),
    ];
    command.extend(argv);
    command
}

impl Node for ShellApplication {
    /// Returns the class name of the application object.
    fn class(&self) -> &'static str {
        PROG_ID
    }

    /// Returns the members of the application object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::method("Namespace", "Folder NameSpace (Variant)"),
            MemberInfo::method("Open", "void Open (Variant)"),
            MemberInfo::method(
                "ShellExecute",
                "void ShellExecute (string, Variant, Variant, Variant, Variant)",
            ),
            MemberInfo::method("Windows", "IDispatch Windows ()"),
        ]
    }

    /// Calls the method of the application object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        match name.to_ascii_lowercase().as_str() {
            "namespace" => {
                let argument = args
                    .first()
                    .ok_or_else(|| super::paths::missing_argument("NameSpace"))?;
                namespace(cx, argument).map(Some)
            }
            "windows" => Ok(Some(wrap(Collection::new("ShellWindows", Vec::new())))),
            "shellexecute" => {
                let file = required_text(cx, args, 0, "ShellExecute")?;
                let arguments = text_arg(cx, args, 1).unwrap_or_default();
                let directory = text_arg(cx, args, 2)
                    .filter(|text| !text.is_empty())
                    .map_or_else(|| cx.location(), |text| normalize(&cx.resolve_path(&text)));
                let verb = text_arg(cx, args, 3).unwrap_or_default();
                let argv = start_argv(&file, &arguments);
                let literals: Vec<String> = argv.iter().map(|part| nurt_string(part)).collect();
                let mut program = Prog::new("run")
                    .arg(&format!("[{}]", literals.join(", ")))
                    .str("cwd", &path_text(&directory))
                    .bool("background", true);
                if verb.eq_ignore_ascii_case("runas") {
                    program = program.word("privilege", "elevated");
                }
                run_on(&*cx, "run", &program.build(), false)?;
                Ok(Some(Value::AutomationNull))
            }
            "open" | "explore" => {
                let target = required_text(cx, args, 0, "Open")?;
                let resolved = path_text(&normalize(&cx.resolve_path(&target)));
                let program = Prog::new("run")
                    .arg(&format!("[\"explorer.exe\", {}]", nurt_string(&resolved)))
                    .str("cwd", &path_text(&cx.location()))
                    .bool("background", true)
                    .build();
                run_on(&*cx, "run", &program, false)?;
                Ok(Some(Value::AutomationNull))
            }
            "minimizeall" | "undominimizeall" | "filerun" | "shutdownwindows"
            | "tilehorizontally" | "tilevertically" | "cascadewindows" | "toggledesktop"
            | "canceltimer" => Err(unsupported_member(
                PROG_ID,
                name,
                "windows of the desktop are not controlled",
            )),
            _ => Ok(None),
        }
    }

    /// Returns the text form of the object.
    fn text(&self) -> String {
        "System.__ComObject".to_owned()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
