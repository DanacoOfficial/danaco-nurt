// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::install
// Responsibility:   Placing a resolved tree on the disk: tarballs, links, executables, scripts.
// Dependencies:     flate2, tar, serde_json, crate::registry, crate::scripts, crate::tree
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Placing the tree on the disk.
//!
//! A package already present at its location with the same version is kept;
//! a different one is removed and the tarball is unpacked again. The first
//! folder of every tarball entry (`package/` in tarballs of the registry) is
//! dropped; entries that leave the target folder, links and devices are
//! skipped. Packages that are no longer in the tree are removed. The
//! executables of every package are linked into the `.bin` folder of the
//! `node_modules` that holds it: a symbolic link on Unix, the shims
//! `<name>.cmd`, `<name>.ps1` and `<name>` on Windows. The scripts
//! `preinstall`, `install` and `postinstall` of the packages run from the
//! deepest package to the root; a package with `binding.gyp` and no install
//! script gets a warning, because `node-gyp` is not part of Nurt. The file
//! `node_modules/.package-lock.json` records the placed tree.

use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};

use crate::registry::Registry;
use crate::scripts::{self, ScriptContext};
use crate::tree::{Node, Tree, parent_location};

/// What an installation did.
#[derive(Debug, Default)]
pub struct Report {
    /// Packages unpacked or linked.
    pub added: usize,
    /// Packages removed.
    pub removed: usize,
    /// Packages kept as they were.
    pub kept: usize,
    /// Warnings.
    pub warnings: Vec<String>,
}

/// Reads `package/package.json` of a gzipped tarball.
///
/// # Errors
///
/// The message when the tarball cannot be read or has no manifest.
pub fn read_tarball_manifest(data: &[u8]) -> Result<Map<String, Value>, String> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(data));
    let entries = archive.entries().map_err(|error| error.to_string())?;
    for entry in entries {
        let mut entry = entry.map_err(|error| error.to_string())?;
        let path = entry
            .path()
            .map_err(|error| error.to_string())?
            .into_owned();
        let inner: PathBuf = path.components().skip(1).collect();
        if inner == Path::new("package.json") {
            let mut text = String::new();
            entry
                .read_to_string(&mut text)
                .map_err(|error| error.to_string())?;
            return match serde_json::from_str(&text) {
                Ok(Value::Object(map)) => Ok(map),
                _ => Err("the package.json of the tarball is not a JSON object".to_owned()),
            };
        }
    }
    Err("the tarball has no package.json".to_owned())
}

/// Unpacks the gzipped tarball `data` into `target`, dropping the first folder.
///
/// # Errors
///
/// The message of a broken tarball or of the file system.
pub fn unpack(data: &[u8], target: &Path) -> Result<(), String> {
    std::fs::create_dir_all(target).map_err(|error| format!("{}: {error}", target.display()))?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(data));
    let entries = archive.entries().map_err(|error| error.to_string())?;
    for entry in entries {
        let mut entry = entry.map_err(|error| error.to_string())?;
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            continue;
        }
        let path = entry
            .path()
            .map_err(|error| error.to_string())?
            .into_owned();
        let inner: PathBuf = path.components().skip(1).collect();
        if inner.as_os_str().is_empty()
            || inner
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            continue;
        }
        let destination = target.join(&inner);
        if kind.is_dir() {
            std::fs::create_dir_all(&destination)
                .map_err(|error| format!("{}: {error}", destination.display()))?;
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|error| error.to_string())?;
        std::fs::write(&destination, &content)
            .map_err(|error| format!("{}: {error}", destination.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = entry.header().mode().unwrap_or(0o644);
            let mode = if mode & 0o111 != 0 { 0o755 } else { 0o644 };
            std::fs::set_permissions(&destination, std::fs::Permissions::from_mode(mode)).ok();
        }
    }
    Ok(())
}

/// Removes the file, the link or the directory at the path.
fn remove_path(path: &Path) {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || meta.is_file() => {
            std::fs::remove_file(path)
                .or_else(|_| std::fs::remove_dir(path))
                .ok();
        }
        Ok(_) => {
            std::fs::remove_dir_all(path).ok();
        }
        Err(_) => {}
    }
}

/// Returns the version in the `package.json` of the directory.
fn installed_version(directory: &Path) -> Option<String> {
    let text = std::fs::read_to_string(directory.join("package.json")).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    value.get("version")?.as_str().map(str::to_owned)
}

/// Returns the path that reaches `to` from `from`.
fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<Component<'_>> = from.components().collect();
    let to: Vec<Component<'_>> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for part in to.iter().skip(common) {
        out.push(part.as_os_str());
    }
    out
}

/// Links the directory `target` at `link`: a symbolic link on Unix, a
/// junction-like directory link on Windows.
fn link_directory(target: &Path, link: &Path) -> std::io::Result<()> {
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)?;
    }
    remove_path(link);
    #[cfg(unix)]
    {
        let relative = relative_path(link.parent().unwrap_or(Path::new("")), target);
        std::os::unix::fs::symlink(relative, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
    }
}

/// The interpreter named by the first line `#!` of `file`: `node` for
/// `#!/usr/bin/env node`, else the program of the line.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "only the Windows install reads it; the tests of every platform do"
    )
)]
/// Returns the interpreter named in the first line of the file, if any.
fn shebang(file: &Path) -> Option<String> {
    let mut head = [0_u8; 256];
    let read = std::fs::File::open(file)
        .and_then(|mut file| file.read(&mut head))
        .ok()?;
    let line = String::from_utf8_lossy(head.get(..read).unwrap_or_default());
    let line = line.lines().next()?.strip_prefix("#!")?.trim().to_owned();
    let mut words = line.split_whitespace();
    let first = words.next()?;
    let program = if first.ends_with("/env") {
        words.find(|word| !word.starts_with('-'))?
    } else {
        first.rsplit('/').next()?
    };
    Some(program.to_owned())
}

/// Links the executable `command` of the package at `package` into `bin_dir`.
///
/// # Errors
///
/// The error of the file system.
pub fn link_bin(bin_dir: &Path, command: &str, package: &Path, file: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(bin_dir)?;
    let target = package.join(file);
    let relative = relative_path(bin_dir, &target);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let link = bin_dir.join(command);
        remove_path(&link);
        if let Ok(meta) = std::fs::metadata(&target) {
            let mode = meta.permissions().mode() | 0o111;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode)).ok();
        }
        std::os::unix::fs::symlink(relative, link)
    }
    #[cfg(windows)]
    {
        let relative = relative.to_string_lossy().replace('/', "\\");
        let program = shebang(&target);
        let (cmd, ps1, sh) = match program.as_deref() {
            Some(program) => (
                format!(
                    "@ECHO off\r\nSETLOCAL\r\nIF EXIST \"%~dp0\\{program}.exe\" (\r\n  \"%~dp0\\{program}.exe\" \"%~dp0\\{relative}\" %*\r\n) ELSE (\r\n  {program} \"%~dp0\\{relative}\" %*\r\n)\r\n"
                ),
                format!(
                    "#!/usr/bin/env pwsh\r\n$basedir = Split-Path $MyInvocation.MyCommand.Definition -Parent\r\n& \"{program}\" \"$basedir/{}\" $args\r\nexit $LASTEXITCODE\r\n",
                    relative.replace('\\', "/")
                ),
                format!(
                    "#!/bin/sh\nbasedir=$(dirname \"$(echo \"$0\" | sed -e 's,\\\\,/,g')\")\nexec {program} \"$basedir/{}\" \"$@\"\n",
                    relative.replace('\\', "/")
                ),
            ),
            None => (
                format!("@ECHO off\r\n\"%~dp0\\{relative}\" %*\r\n"),
                format!(
                    "#!/usr/bin/env pwsh\r\n$basedir = Split-Path $MyInvocation.MyCommand.Definition -Parent\r\n& \"$basedir/{}\" $args\r\nexit $LASTEXITCODE\r\n",
                    relative.replace('\\', "/")
                ),
                format!(
                    "#!/bin/sh\nbasedir=$(dirname \"$(echo \"$0\" | sed -e 's,\\\\,/,g')\")\nexec \"$basedir/{}\" \"$@\"\n",
                    relative.replace('\\', "/")
                ),
            ),
        };
        std::fs::write(bin_dir.join(format!("{command}.cmd")), cmd)?;
        std::fs::write(bin_dir.join(format!("{command}.ps1")), ps1)?;
        std::fs::write(bin_dir.join(command), sh)
    }
}

/// Removes the executables of `command` from `bin_dir`.
pub fn unlink_bin(bin_dir: &Path, command: &str) {
    for name in [
        command.to_owned(),
        format!("{command}.cmd"),
        format!("{command}.ps1"),
    ] {
        remove_path(&bin_dir.join(name));
    }
}

/// Returns the directory of the executables for the location.
fn bin_dir_of(project: &Path, location: &str) -> PathBuf {
    let parent = parent_location(location);
    let base = if parent.is_empty() {
        project.to_path_buf()
    } else {
        project.join(&parent)
    };
    base.join("node_modules").join(".bin")
}

/// Returns the executables that the package declares as pairs of name and path.
fn package_bins(directory: &Path, node: &Node) -> Vec<(String, String)> {
    let from_disk = std::fs::read_to_string(directory.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned());
    let mut bins = from_disk
        .as_ref()
        .map(crate::manifest::bins_of)
        .unwrap_or_default();
    if bins.is_empty() {
        bins = crate::manifest::bins_of(&node.meta);
    }
    if let Some(data) = &from_disk
        && bins.is_empty()
        && let Some(folder) = data
            .get("directories")
            .and_then(|directories| directories.get("bin"))
            .and_then(Value::as_str)
        && let Ok(entries) = std::fs::read_dir(directory.join(folder))
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            bins.push((name.clone(), format!("{folder}/{name}")));
        }
    }
    bins
}

/// The options of [`reify`].
pub struct ReifyOptions<'a> {
    /// The project directory.
    pub project: &'a Path,
    /// The tree on the disk before the installation (the hidden lockfile).
    pub actual: &'a Tree,
    /// Whether the development packages are left out.
    pub omit_dev: bool,
    /// Whether the optional packages are left out.
    pub omit_optional: bool,
    /// Whether the lifecycle scripts are skipped.
    pub ignore_scripts: bool,
    /// The context of the scripts.
    pub scripts: &'a ScriptContext,
}

/// Places `tree` on the disk.
///
/// # Errors
///
/// The message of the first required package that cannot be placed.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Makes the installed packages on disk match the tree and returns the report and the tree.
pub fn reify(
    tree: &Tree,
    options: &ReifyOptions<'_>,
    registry: &Registry,
) -> Result<(Report, Tree), String> {
    let project = options.project;
    let mut report = Report::default();
    let mut placed = Tree::default();
    for (location, node) in &tree.nodes {
        if (options.omit_dev && node.dev) || (options.omit_optional && node.optional) {
            continue;
        }
        placed.nodes.insert(location.clone(), node.clone());
    }
    for location in options.actual.nodes.keys() {
        if !placed.nodes.contains_key(location) {
            let directory = project.join(location);
            if directory.exists() || std::fs::symlink_metadata(&directory).is_ok() {
                if let Some(actual) = options.actual.nodes.get(location) {
                    for (command, _) in package_bins(&directory, actual) {
                        unlink_bin(&bin_dir_of(project, location), &command);
                    }
                }
                remove_path(&directory);
                report.removed += 1;
            }
        }
    }
    let mut failed: Vec<String> = Vec::new();
    for (location, node) in &placed.nodes {
        let directory = project.join(location);
        if node.link {
            let target = project.join(&node.resolved);
            link_directory(&target, &directory)
                .map_err(|error| format!("{}: {error}", directory.display()))?;
            report.added += 1;
            continue;
        }
        let same = installed_version(&directory).as_deref() == Some(node.version.as_str())
            && options
                .actual
                .nodes
                .get(location)
                .is_some_and(|old| old.resolved == node.resolved);
        if same {
            report.kept += 1;
            continue;
        }
        remove_path(&directory);
        let fetched = registry
            .tarball(&node.resolved, node.integrity.as_deref(), None)
            .and_then(|data| unpack(&data, &directory));
        match fetched {
            Ok(()) => report.added += 1,
            Err(error) if node.optional => {
                report.warnings.push(format!(
                    "skipping optional dependency {}: {error}",
                    node.name
                ));
                remove_path(&directory);
                failed.push(location.clone());
            }
            Err(error) => return Err(format!("{}@{}: {error}", node.name, node.version)),
        }
    }
    for location in &failed {
        placed.nodes.remove(location);
    }
    for (location, node) in &placed.nodes {
        let directory = project.join(location);
        let bin_dir = bin_dir_of(project, location);
        for (command, file) in package_bins(&directory, node) {
            if let Err(error) = link_bin(&bin_dir, &command, &directory, &file) {
                report.warnings.push(format!(
                    "cannot link the executable {command} of {}: {error}",
                    node.name
                ));
            }
        }
    }
    if !options.ignore_scripts {
        let mut order: Vec<(&String, &Node)> = placed
            .nodes
            .iter()
            .filter(|(location, node)| {
                !node.link
                    && (node.has_install_script()
                        || options
                            .actual
                            .nodes
                            .get(*location)
                            .is_none_or(|old| old != *node))
            })
            .collect();
        order.sort_by_key(|(location, _)| {
            std::cmp::Reverse(location.matches("node_modules/").count())
        });
        for (location, node) in order {
            let directory = project.join(location);
            let Ok(package) = crate::manifest::Manifest::read(&directory) else {
                continue;
            };
            let has_scripts = ["preinstall", "install", "postinstall"]
                .iter()
                .any(|event| package.script(event).is_some());
            if !has_scripts {
                if directory.join("binding.gyp").is_file() {
                    report.warnings.push(format!(
                        "{}@{} has binding.gyp; native addons need node-gyp, which is not part of Nurt",
                        node.name, node.version
                    ));
                }
                continue;
            }
            for event in ["preinstall", "install", "postinstall"] {
                let code = scripts::run_event(options.scripts, &package, event, &[])?;
                if code != 0 {
                    if node.optional {
                        report.warnings.push(format!(
                            "optional dependency {}: {event} failed with code {code}",
                            node.name
                        ));
                        break;
                    }
                    return Err(format!(
                        "{}@{}: the script {event} failed with the code {code}",
                        node.name, node.version
                    ));
                }
            }
        }
    }
    let hidden = project.join("node_modules").join(".package-lock.json");
    if placed.nodes.is_empty() {
        std::fs::remove_file(&hidden).ok();
    } else if let Ok(root) = crate::manifest::Manifest::read(project) {
        std::fs::write(
            &hidden,
            crate::manifest::to_json(&placed.to_lock(&root), "  "),
        )
        .ok();
    }
    Ok((report, placed))
}

/// The tree on the disk: the hidden lockfile, else a scan of `node_modules`.
#[must_use]
pub fn actual_tree(project: &Path) -> Tree {
    let hidden = project.join("node_modules").join(".package-lock.json");
    if let Ok(text) = std::fs::read_to_string(hidden)
        && let Ok(value) = serde_json::from_str::<Value>(&text)
    {
        let tree = Tree::from_lock(&value);
        if tree
            .nodes
            .keys()
            .all(|location| project.join(location).exists())
        {
            return tree;
        }
    }
    let mut tree = Tree::default();
    scan(project, "", &mut tree);
    tree
}

/// Scans the `node_modules` folder and adds the packages found to the tree.
fn scan(project: &Path, parent: &str, tree: &mut Tree) {
    let folder = if parent.is_empty() {
        project.join("node_modules")
    } else {
        project.join(parent).join("node_modules")
    };
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return;
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if name.starts_with('@') {
            if let Ok(scoped) = std::fs::read_dir(entry.path()) {
                for inner in scoped.flatten() {
                    names.push(format!("{name}/{}", inner.file_name().to_string_lossy()));
                }
            }
        } else {
            names.push(name);
        }
    }
    for name in names {
        let location = crate::tree::child_location(parent, &name);
        let directory = project.join(&location);
        let link =
            std::fs::symlink_metadata(&directory).is_ok_and(|meta| meta.file_type().is_symlink());
        let Ok(manifest) = crate::manifest::Manifest::read(&directory) else {
            continue;
        };
        let meta: Map<String, Value> = [
            "dependencies",
            "optionalDependencies",
            "peerDependencies",
            "bin",
        ]
        .iter()
        .filter_map(|key| {
            manifest
                .data
                .get(*key)
                .map(|value| ((*key).to_owned(), value.clone()))
        })
        .collect();
        tree.nodes.insert(
            location.clone(),
            Node {
                name: name.clone(),
                version: manifest.version().to_owned(),
                resolved: String::new(),
                integrity: None,
                dev: false,
                optional: false,
                link,
                meta,
            },
        );
        if !link {
            scan(project, &location, tree);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a gzip-compressed tar archive with the files.
    fn tarball(files: &[(&str, &str)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::default(),
        ));
        for (path, content) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, path, content.as_bytes())
                .unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    /// Covers the case: a tarball is unpacked without its first folder.
    #[test]
    fn a_tarball_is_unpacked_without_its_first_folder() {
        let data = tarball(&[
            ("package/package.json", r#"{"name":"x","version":"1.0.0"}"#),
            ("package/lib/index.js", "module.exports = 1;\n"),
        ]);
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("node_modules/x");
        unpack(&data, &target).unwrap();
        assert!(target.join("lib/index.js").is_file());
        assert_eq!(read_tarball_manifest(&data).unwrap()["version"], "1.0.0");
        assert_eq!(installed_version(&target).as_deref(), Some("1.0.0"));
    }

    /// Covers the case: relative paths climb to the common folder.
    #[test]
    fn relative_paths_climb_to_the_common_folder() {
        assert_eq!(
            relative_path(
                Path::new("/p/node_modules/.bin"),
                Path::new("/p/node_modules/x/cli.js")
            ),
            PathBuf::from("../x/cli.js")
        );
    }

    /// Covers the case: shebangs name the interpreter.
    #[test]
    fn shebangs_name_the_interpreter() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("cli.js");
        std::fs::write(&file, "#!/usr/bin/env -S node --no-warnings\nx\n").unwrap();
        assert_eq!(shebang(&file).as_deref(), Some("node"));
        std::fs::write(&file, "#!/bin/sh\n").unwrap();
        assert_eq!(shebang(&file).as_deref(), Some("sh"));
        std::fs::write(&file, "console.log(1)\n").unwrap();
        assert_eq!(shebang(&file), None);
    }

    /// Covers the case: executables are linked into bin.
    #[test]
    fn executables_are_linked_into_bin() {
        let directory = tempfile::tempdir().unwrap();
        let package = directory.path().join("node_modules/x");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("cli.js"), "#!/usr/bin/env node\n").unwrap();
        let bin = directory.path().join("node_modules/.bin");
        link_bin(&bin, "x", &package, "cli.js").unwrap();
        assert!(std::fs::symlink_metadata(bin.join("x")).is_ok());
        unlink_bin(&bin, "x");
        assert!(std::fs::symlink_metadata(bin.join("x")).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
