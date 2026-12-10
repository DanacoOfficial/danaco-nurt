// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::com::filesystem
// Responsibility:   The Scripting.FileSystemObject object with its File, Folder and Drive objects.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `Scripting.FileSystemObject` object with its `File`, `Folder` and
//! `Drive` objects.
//!
//! Reading uses the standard library (`FileExists`, `FolderExists`,
//! `GetFile`, `GetFolder`, the properties of files and folders, reading a
//! text file). Changing goes through the gateway: `CopyFile` and
//! `CopyFolder` run `copy`, `MoveFile` and `MoveFolder` run `move`,
//! `DeleteFile` and `DeleteFolder` run `remove`, `CreateFolder` runs
//! `create … type: directory`, and the text streams run `write`. `Drives`
//! runs `disks`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nurt_ps_runtime::{CallContext, MemberInfo, RuntimeError, Value};

use super::collection::Collection;
use super::paths::{
    already_exists, base_name, bool_arg, build_path, date_of, extension_name, file_name,
    file_not_found, folder_not_found, int_arg, is_separator, normalize, parent_folder_name,
    path_text, required_text, text_arg,
};
use super::stream::{open_read, open_write};
use super::{Node, wrap};
use crate::admin::support::{Prog, record_text, records, run_on, wildcard};

const PROG_ID: &str = "Scripting.FileSystemObject";

/// The path as a script of Windows writes it: with backslashes.
pub(crate) fn display(path: &Path) -> String {
    let text = path_text(path);
    if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text
    }
}

/// Resolves the path against the current directory of the context.
fn resolve(cx: &dyn CallContext, path: &str) -> PathBuf {
    normalize(&cx.resolve_path(path))
}

/// Returns whether the name contains a wildcard.
fn has_wildcard(name: &str) -> bool {
    name.contains('*') || name.contains('?')
}

/// The files that a source of `CopyFile`, `MoveFile` or `DeleteFile` names:
/// the path itself, or the files of a folder that match a wildcard in the
/// file name.
fn expand_files(cx: &dyn CallContext, spec: &str) -> Vec<PathBuf> {
    let name = file_name(spec);
    if !has_wildcard(&name) {
        return vec![resolve(cx, spec)];
    }
    let folder = resolve(cx, &parent_folder_name(spec));
    let folder = if folder.as_os_str().is_empty() {
        cx.location()
    } else {
        folder
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| wildcard(&name, &entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// Joins the statements into one text or returns none when there are none.
fn join_statements(statements: Vec<Prog>) -> Option<String> {
    let mut iterator = statements.into_iter();
    let mut program = iterator.next()?;
    for next in iterator {
        program = program.then(&next);
    }
    Some(program.build())
}

/// The statement that copies or moves `source` to `destination`; a
/// destination that ends with a separator is a folder that receives it.
fn transfer_statement(command: &str, source: &Path, destination: &str, overwrite: bool) -> Prog {
    let conflict = if overwrite { "overwrite" } else { "error" };
    let program = Prog::new(command).pos(&path_text(source));
    let program = if destination.ends_with(is_separator) {
        program.str("into", destination)
    } else {
        program.str("to", destination)
    };
    program.word("on_conflict", conflict)
}

/// Copies or moves the sources with the command.
fn transfer(
    cx: &mut dyn CallContext,
    command: &str,
    sources: &[PathBuf],
    destination: &str,
    overwrite: bool,
) -> Result<(), RuntimeError> {
    let target = resolve(&*cx, destination);
    let target_text = if destination.ends_with(is_separator) {
        format!("{}/", path_text(&target))
    } else {
        path_text(&target)
    };
    let mut statements = Vec::new();
    for source in sources {
        if !source.exists() {
            return Err(file_not_found(&display(source)));
        }
        if !overwrite {
            let landing = if destination.ends_with(is_separator) {
                target.join(source.file_name().unwrap_or_default())
            } else {
                target.clone()
            };
            if landing.exists() {
                return Err(already_exists(&display(&landing)));
            }
        }
        statements.push(transfer_statement(command, source, &target_text, overwrite));
    }
    if let Some(program) = join_statements(statements) {
        run_on(&*cx, command, &program, false)?;
    }
    Ok(())
}

/// Removes the paths.
fn remove(cx: &mut dyn CallContext, paths: &[PathBuf]) -> Result<(), RuntimeError> {
    let mut statements = Vec::new();
    for path in paths {
        statements.push(Prog::new("remove").pos(&path_text(path)));
    }
    if let Some(program) = join_statements(statements) {
        run_on(&*cx, "remove", &program, false)?;
    }
    Ok(())
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns a unique name of a temporary file.
fn temp_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mixed = u64::from(nanos)
        .wrapping_mul(2_654_435_761)
        .wrapping_add(count.wrapping_mul(40_503));
    format!("rad{:05X}.tmp", mixed & 0xF_FFFF)
}

/// A file or a folder as the objects `File` and `Folder`.
#[derive(Debug)]
pub(crate) struct FsItem {
    path: PathBuf,
    directory: bool,
}

/// The object `File` for `path`.
pub(crate) fn file_object(path: PathBuf) -> Value {
    wrap(FsItem {
        path,
        directory: false,
    })
}

/// The object `Folder` for `path`.
pub(crate) fn folder_object(path: PathBuf) -> Value {
    wrap(FsItem {
        path,
        directory: true,
    })
}

/// Returns the total size of the files in the directory.
fn directory_size(path: &Path) -> i64 {
    let mut total: i64 = 0;
    for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            total += directory_size(&entry.path());
        } else if let Ok(meta) = entry.metadata() {
            total += i64::try_from(meta.len()).unwrap_or(i64::MAX);
        }
    }
    total
}

/// Returns the attributes of the file as flags.
fn attributes_of(meta: &std::fs::Metadata) -> i32 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        i32::try_from(meta.file_attributes() & 0x27 | if meta.is_dir() { 16 } else { 0 })
            .unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        let mut bits = if meta.is_dir() { 16 } else { 32 };
        if meta.permissions().readonly() {
            bits |= 1;
        }
        bits
    }
}

/// Returns the type name of the path.
fn type_name_of(path: &Path, directory: bool) -> String {
    if directory {
        return "File folder".to_owned();
    }
    let extension = extension_name(&path_text(path));
    match extension.to_ascii_lowercase().as_str() {
        "" => "File".to_owned(),
        "txt" => "Text Document".to_owned(),
        other => format!("{} File", other.to_ascii_uppercase()),
    }
}

/// Returns the drive letter of the path.
fn drive_letter_of(path: &str) -> Option<char> {
    let mut characters = path.chars();
    let letter = characters.next()?;
    if letter.is_ascii_alphabetic() && characters.next() == Some(':') {
        Some(letter.to_ascii_uppercase())
    } else {
        None
    }
}

impl FsItem {
    /// Returns the metadata of the path.
    fn meta(&self) -> Result<std::fs::Metadata, RuntimeError> {
        std::fs::metadata(&self.path).map_err(|_| {
            if self.directory {
                folder_not_found(&display(&self.path))
            } else {
                file_not_found(&display(&self.path))
            }
        })
    }

    /// Returns the child folders or files of the folder.
    fn children(&self, directories: bool) -> Vec<Value> {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&self.path)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                entry
                    .file_type()
                    .is_ok_and(|kind| kind.is_dir() == directories)
            })
            .map(|entry| entry.path())
            .collect();
        paths.sort_by_key(|path| path_text(path).to_lowercase());
        paths
            .into_iter()
            .map(|path| {
                if directories {
                    folder_object(path)
                } else {
                    file_object(path)
                }
            })
            .collect()
    }

    /// Returns the parent folder object.
    fn parent(&self) -> Value {
        match self.path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => folder_object(parent.to_path_buf()),
            _ => Value::Null,
        }
    }

    /// Returns whether the folder is a root.
    fn is_root(&self) -> bool {
        self.path
            .parent()
            .is_none_or(|parent| parent.as_os_str().is_empty())
    }
}

impl Node for FsItem {
    /// Returns the class name of the file or the folder object.
    fn class(&self) -> &'static str {
        if self.directory { "Folder" } else { "File" }
    }

    /// Returns the members of the file or the folder object.
    fn members(&self) -> Vec<MemberInfo> {
        let mut members = vec![
            MemberInfo::property("Attributes", "int Attributes {get;}"),
            MemberInfo::property("DateCreated", "datetime DateCreated {get;}"),
            MemberInfo::property("DateLastAccessed", "datetime DateLastAccessed {get;}"),
            MemberInfo::property("DateLastModified", "datetime DateLastModified {get;}"),
            MemberInfo::property("Drive", "IDrive Drive {get;}"),
            MemberInfo::property("Name", "string Name {get;}"),
            MemberInfo::property("ParentFolder", "IFolder ParentFolder {get;}"),
            MemberInfo::property("Path", "string Path {get;}"),
            MemberInfo::property("Size", "long Size {get;}"),
            MemberInfo::property("Type", "string Type {get;}"),
            MemberInfo::method("Copy", "void Copy (string, bool)"),
            MemberInfo::method("Delete", "void Delete (bool)"),
            MemberInfo::method("Move", "void Move (string)"),
        ];
        if self.directory {
            members.push(MemberInfo::property(
                "Files",
                "IFileCollection Files {get;}",
            ));
            members.push(MemberInfo::property(
                "IsRootFolder",
                "bool IsRootFolder {get;}",
            ));
            members.push(MemberInfo::property(
                "SubFolders",
                "IFolderCollection SubFolders {get;}",
            ));
            members.push(MemberInfo::method(
                "CreateTextFile",
                "ITextStream CreateTextFile (string, bool, bool)",
            ));
        } else {
            members.push(MemberInfo::method(
                "OpenAsTextStream",
                "ITextStream OpenAsTextStream (int, int)",
            ));
        }
        members
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        let lower = name.to_ascii_lowercase();
        let value = match lower.as_str() {
            "name" => Value::from(file_name(&display(&self.path))),
            "path" => Value::from(display(&self.path)),
            "size" => {
                let meta = self.meta()?;
                Value::Int64(if self.directory {
                    directory_size(&self.path)
                } else {
                    i64::try_from(meta.len()).unwrap_or(i64::MAX)
                })
            }
            "datelastmodified" => date_of(self.meta()?.modified()),
            "datecreated" => date_of(self.meta()?.created()),
            "datelastaccessed" => date_of(self.meta()?.accessed()),
            "attributes" => Value::Int32(attributes_of(&self.meta()?)),
            "type" => Value::from(type_name_of(&self.path, self.directory)),
            "parentfolder" => self.parent(),
            "drive" => match drive_letter_of(&display(&self.path)) {
                Some(letter) => wrap(Drive { letter }),
                None => Value::Null,
            },
            "files" if self.directory => {
                self.meta()?;
                wrap(Collection::new("FileCollection", self.children(false)))
            }
            "subfolders" if self.directory => {
                self.meta()?;
                wrap(Collection::new("FolderCollection", self.children(true)))
            }
            "isrootfolder" if self.directory => Value::Bool(self.is_root()),
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Calls the method of the file or the folder object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        match name.to_ascii_lowercase().as_str() {
            "copy" | "move" => {
                self.meta()?;
                let destination = required_text(cx, args, 0, name)?;
                let command = if name.eq_ignore_ascii_case("copy") {
                    "copy"
                } else {
                    "move"
                };
                let overwrite = bool_arg(args, 1, true);
                transfer(
                    cx,
                    command,
                    std::slice::from_ref(&self.path),
                    &destination,
                    overwrite,
                )?;
                Ok(Some(Value::AutomationNull))
            }
            "delete" => {
                self.meta()?;
                remove(cx, std::slice::from_ref(&self.path))?;
                Ok(Some(Value::AutomationNull))
            }
            "createtextfile" if self.directory => {
                let file = required_text(cx, args, 0, "CreateTextFile")?;
                let path = resolve(&*cx, &build_path(&display(&self.path), &file));
                create_text_file(cx, &path, bool_arg(args, 1, true), bool_arg(args, 2, false))
                    .map(Some)
            }
            "openastextstream" if !self.directory => {
                self.meta()?;
                let mode = int_arg(args, 0).unwrap_or(1);
                let unicode = int_arg(args, 1) == Some(-1);
                open_stream(cx, &path_text(&self.path), mode, false, unicode).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// Returns the source of the object.
    fn source(&self) -> Option<super::Source> {
        Some(super::Source::Path(self.path.clone()))
    }

    /// Returns the text form of the object.
    fn text(&self) -> String {
        display(&self.path)
    }
}

/// Creates the text file at the path.
fn create_text_file(
    cx: &mut dyn CallContext,
    path: &Path,
    overwrite: bool,
    unicode: bool,
) -> Result<Value, RuntimeError> {
    if !overwrite && path.exists() {
        return Err(already_exists(&display(path)));
    }
    open_write(cx, &path_text(path), false, true, unicode)
}

/// `OpenTextFile` and `OpenAsTextStream`: mode 1 reads, 2 writes, 8 appends.
fn open_stream(
    cx: &mut dyn CallContext,
    path: &str,
    mode: i64,
    create: bool,
    unicode: bool,
) -> Result<Value, RuntimeError> {
    match mode {
        1 => open_read(cx, path),
        2 => open_write(cx, path, false, create, unicode),
        8 => open_write(cx, path, true, create, unicode),
        other => Err(super::paths::unsupported_member(
            PROG_ID,
            "OpenTextFile",
            &format!("the mode {other} is not supported; use 1, 2 or 8"),
        )),
    }
}

/// The object `Drive` of a drive letter.
#[derive(Debug)]
struct Drive {
    letter: char,
}

/// Returns the record of the disk with the drive letter.
fn disk_record(
    cx: &mut dyn CallContext,
    letter: char,
) -> Result<Option<serde_json::Value>, RuntimeError> {
    let program = Prog::new("disks").build();
    let result = run_on(&*cx, "disks", &program, false)?;
    Ok(records(&result)
        .iter()
        .find(|record| drive_letter_of(&record_text(record, &["mount"])) == Some(letter))
        .cloned())
}

impl Node for Drive {
    /// Returns the class name of the drive object.
    fn class(&self) -> &'static str {
        "Drive"
    }

    /// Returns the members of the drive object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("AvailableSpace", "double AvailableSpace {get;}"),
            MemberInfo::property("DriveLetter", "string DriveLetter {get;}"),
            MemberInfo::property("DriveType", "int DriveType {get;}"),
            MemberInfo::property("FileSystem", "string FileSystem {get;}"),
            MemberInfo::property("FreeSpace", "double FreeSpace {get;}"),
            MemberInfo::property("IsReady", "bool IsReady {get;}"),
            MemberInfo::property("Path", "string Path {get;}"),
            MemberInfo::property("RootFolder", "IFolder RootFolder {get;}"),
            MemberInfo::property("TotalSize", "double TotalSize {get;}"),
            MemberInfo::property("VolumeName", "string VolumeName {get;}"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "driveletter" => return Ok(Some(Value::from(self.letter.to_string()))),
            "path" => return Ok(Some(Value::from(format!("{}:", self.letter)))),
            "rootfolder" => {
                return Ok(Some(folder_object(PathBuf::from(format!(
                    "{}:\\",
                    self.letter
                )))));
            }
            _ => {}
        }
        let known = matches!(
            lower.as_str(),
            "isready"
                | "totalsize"
                | "freespace"
                | "availablespace"
                | "filesystem"
                | "volumename"
                | "drivetype"
        );
        if !known {
            return Ok(None);
        }
        let record = disk_record(cx, self.letter)?;
        let number = |key: &str| -> Value {
            record
                .as_ref()
                .and_then(|found| found.get(key))
                .and_then(serde_json::Value::as_f64)
                .map_or(Value::Double(0.0), Value::Double)
        };
        let value = match lower.as_str() {
            "isready" => Value::Bool(record.is_some()),
            "totalsize" => number("total"),
            "freespace" | "availablespace" => number("free"),
            "filesystem" => Value::from(
                record
                    .as_ref()
                    .map(|found| record_text(found, &["fs", "filesystem"]))
                    .unwrap_or_default()
                    .to_ascii_uppercase(),
            ),
            "volumename" => Value::from(
                record
                    .as_ref()
                    .map(|found| record_text(found, &["label"]))
                    .unwrap_or_default(),
            ),
            _ => {
                let kind = record
                    .as_ref()
                    .map(|found| record_text(found, &["type"]))
                    .unwrap_or_default();
                Value::Int32(match kind.as_str() {
                    "removable" => 1,
                    "network" => 3,
                    "ram" => 5,
                    _ => 2,
                })
            }
        };
        Ok(Some(value))
    }

    /// Calls the method of the drive object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (name, args, cx);
        Ok(None)
    }

    /// Returns the text form of the drive.
    fn text(&self) -> String {
        format!("{}:", self.letter)
    }
}

/// The object of the class `Scripting.FileSystemObject`.
#[derive(Debug)]
pub(crate) struct FileSystemObject;

/// Returns the path of the special folder.
fn special_folder(cx: &dyn CallContext, kind: i64) -> Result<PathBuf, RuntimeError> {
    let variable = |name: &str| {
        cx.environment()
            .into_iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    };
    let windows = variable("WINDIR").or_else(|| variable("SystemRoot"));
    let folder = match kind {
        0 => windows,
        1 => windows.map(|root| format!("{root}\\System32")),
        2 => variable("TEMP").or_else(|| variable("TMP")),
        other => {
            return Err(super::paths::unsupported_member(
                PROG_ID,
                "GetSpecialFolder",
                &format!("the folder {other} does not exist; use 0, 1 or 2"),
            ));
        }
    };
    folder
        .map(PathBuf::from)
        .ok_or_else(|| folder_not_found("special folder"))
}

impl Node for FileSystemObject {
    /// Returns the class name of the file system object.
    fn class(&self) -> &'static str {
        PROG_ID
    }

    /// Returns the members of the file system object.
    fn members(&self) -> Vec<MemberInfo> {
        let methods: [(&str, &str); 24] = [
            ("BuildPath", "string BuildPath (string, string)"),
            ("CopyFile", "void CopyFile (string, string, bool)"),
            ("CopyFolder", "void CopyFolder (string, string, bool)"),
            ("CreateFolder", "IFolder CreateFolder (string)"),
            (
                "CreateTextFile",
                "ITextStream CreateTextFile (string, bool, bool)",
            ),
            ("DeleteFile", "void DeleteFile (string, bool)"),
            ("DeleteFolder", "void DeleteFolder (string, bool)"),
            ("DriveExists", "bool DriveExists (string)"),
            ("FileExists", "bool FileExists (string)"),
            ("FolderExists", "bool FolderExists (string)"),
            ("GetAbsolutePathName", "string GetAbsolutePathName (string)"),
            ("GetBaseName", "string GetBaseName (string)"),
            ("GetDrive", "IDrive GetDrive (string)"),
            ("GetDriveName", "string GetDriveName (string)"),
            ("GetExtensionName", "string GetExtensionName (string)"),
            ("GetFile", "IFile GetFile (string)"),
            ("GetFileName", "string GetFileName (string)"),
            ("GetFolder", "IFolder GetFolder (string)"),
            ("GetParentFolderName", "string GetParentFolderName (string)"),
            ("GetSpecialFolder", "IFolder GetSpecialFolder (int)"),
            ("GetTempName", "string GetTempName ()"),
            ("MoveFile", "void MoveFile (string, string)"),
            ("MoveFolder", "void MoveFolder (string, string)"),
            (
                "OpenTextFile",
                "ITextStream OpenTextFile (string, int, bool, int)",
            ),
        ];
        let mut members: Vec<MemberInfo> = methods
            .iter()
            .map(|(name, definition)| MemberInfo::method(name, definition))
            .collect();
        members.push(MemberInfo::property(
            "Drives",
            "IDriveCollection Drives {get;}",
        ));
        members
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        if !name.eq_ignore_ascii_case("Drives") {
            return Ok(None);
        }
        let program = Prog::new("disks").build();
        let result = run_on(&*cx, "disks", &program, false)?;
        let drives: Vec<Value> = records(&result)
            .iter()
            .filter_map(|record| drive_letter_of(&record_text(record, &["mount"])))
            .map(|letter| wrap(Drive { letter }))
            .collect();
        Ok(Some(wrap(Collection::new("DriveCollection", drives))))
    }

    /// Calls the method of the file system object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        let value = match lower.as_str() {
            "buildpath" => {
                let left = text_arg(cx, args, 0).unwrap_or_default();
                let right = text_arg(cx, args, 1).unwrap_or_default();
                Value::from(build_path(&left, &right))
            }
            "getfilename" => Value::from(file_name(&required_text(cx, args, 0, name)?)),
            "getbasename" => Value::from(base_name(&required_text(cx, args, 0, name)?)),
            "getextensionname" => Value::from(extension_name(&required_text(cx, args, 0, name)?)),
            "getparentfoldername" => {
                Value::from(parent_folder_name(&required_text(cx, args, 0, name)?))
            }
            "getdrivename" => {
                let path = required_text(cx, args, 0, name)?;
                Value::from(
                    drive_letter_of(&path).map_or_else(String::new, |_| path[..2].to_owned()),
                )
            }
            "getabsolutepathname" => {
                let path = required_text(cx, args, 0, name)?;
                Value::from(display(&resolve(&*cx, &path)))
            }
            "gettempname" => Value::from(temp_name()),
            "fileexists" => {
                let path = required_text(cx, args, 0, name)?;
                Value::Bool(resolve(&*cx, &path).is_file())
            }
            "folderexists" => {
                let path = required_text(cx, args, 0, name)?;
                Value::Bool(resolve(&*cx, &path).is_dir())
            }
            "driveexists" => {
                let spec = required_text(cx, args, 0, name)?;
                Value::Bool(
                    drive_letter_of(&spec)
                        .or_else(|| spec.chars().next().filter(char::is_ascii_alphabetic))
                        .is_some_and(|letter| {
                            Path::new(&format!("{}:\\", letter.to_ascii_uppercase())).exists()
                        }),
                )
            }
            "getfile" => {
                let text = required_text(cx, args, 0, name)?;
                let path = resolve(&*cx, &text);
                if !path.is_file() {
                    return Err(file_not_found(&display(&path)));
                }
                file_object(path)
            }
            "getfolder" => {
                let text = required_text(cx, args, 0, name)?;
                let path = resolve(&*cx, &text);
                if !path.is_dir() {
                    return Err(folder_not_found(&display(&path)));
                }
                folder_object(path)
            }
            "getdrive" => {
                let spec = required_text(cx, args, 0, name)?;
                let letter = spec
                    .chars()
                    .next()
                    .filter(char::is_ascii_alphabetic)
                    .ok_or_else(|| folder_not_found(&spec))?;
                wrap(Drive {
                    letter: letter.to_ascii_uppercase(),
                })
            }
            "getspecialfolder" => {
                let kind = int_arg(args, 0).unwrap_or(0);
                folder_object(special_folder(&*cx, kind)?)
            }
            "copyfile" | "copyfolder" | "movefile" | "movefolder" => {
                let spec = required_text(cx, args, 0, name)?;
                let destination = required_text(cx, args, 1, name)?;
                let overwrite = bool_arg(args, 2, true);
                let folders = lower.ends_with("folder");
                let sources = if folders {
                    vec![resolve(&*cx, spec.trim_end_matches(is_separator))]
                } else {
                    expand_files(&*cx, &spec)
                };
                if sources.is_empty() || (!folders && sources.iter().any(|path| path.is_dir())) {
                    return Err(file_not_found(&spec));
                }
                if folders && sources.iter().any(|path| !path.is_dir()) {
                    return Err(folder_not_found(&spec));
                }
                let command = if lower.starts_with("copy") {
                    "copy"
                } else {
                    "move"
                };
                transfer(cx, command, &sources, &destination, overwrite)?;
                Value::AutomationNull
            }
            "deletefile" => {
                let spec = required_text(cx, args, 0, name)?;
                let force = bool_arg(args, 1, false);
                let sources = expand_files(&*cx, &spec);
                if sources.is_empty() || sources.iter().any(|path| !path.is_file()) {
                    return Err(file_not_found(&spec));
                }
                if !force
                    && sources.iter().any(|path| {
                        std::fs::metadata(path).is_ok_and(|meta| meta.permissions().readonly())
                    })
                {
                    return Err(RuntimeError::new(
                        "System.UnauthorizedAccessException",
                        "Permission denied",
                    )
                    .with_id("PermissionDenied"));
                }
                remove(cx, &sources)?;
                Value::AutomationNull
            }
            "deletefolder" => {
                let spec = required_text(cx, args, 0, name)?;
                let path = resolve(&*cx, spec.trim_end_matches(is_separator));
                if !path.is_dir() {
                    return Err(folder_not_found(&spec));
                }
                remove(cx, &[path])?;
                Value::AutomationNull
            }
            "createfolder" => {
                let spec = required_text(cx, args, 0, name)?;
                let path = resolve(&*cx, spec.trim_end_matches(is_separator));
                if path.exists() {
                    return Err(already_exists(&display(&path)));
                }
                let program = Prog::new("create")
                    .pos(&path_text(&path))
                    .word("type", "directory")
                    .build();
                run_on(&*cx, "create", &program, false)?;
                folder_object(path)
            }
            "createtextfile" => {
                let spec = required_text(cx, args, 0, name)?;
                let path = resolve(&*cx, &spec);
                create_text_file(cx, &path, bool_arg(args, 1, true), bool_arg(args, 2, false))?
            }
            "opentextfile" => {
                let spec = required_text(cx, args, 0, name)?;
                let mode = int_arg(args, 1).unwrap_or(1);
                let create = bool_arg(args, 2, false);
                let unicode = int_arg(args, 3) == Some(-1);
                open_stream(cx, &spec, mode, create, unicode)?
            }
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Returns the text form of the object.
    fn text(&self) -> String {
        "System.__ComObject".to_owned()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
