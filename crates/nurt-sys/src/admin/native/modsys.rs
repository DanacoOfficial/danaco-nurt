// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::modsys
// Responsibility:   Loads and unloads kernel modules through finit_module(2), init_module(2) and delete_module(2).
// Dependencies:     flate2, libc, liblzma, nurt_contracts, zstd
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Loads and unloads kernel modules through `finit_module(2)`,
//! `init_module(2)` and `delete_module(2)`.
//!
//! The file of a module and the modules it needs come from
//! `/lib/modules/<release>/modules.dep`; the dependencies load in reverse
//! order of the listing, as `modprobe` loads them. A module that the
//! configuration of `modprobe` mentions (`install`, `remove`, `softdep`,
//! `alias`, `options`), a name that is an alias and a system without
//! `modules.dep` stay with the program, because only `modprobe` applies that
//! configuration. A compressed module (`.ko.xz`, `.ko.zst`, `.ko.gz`) is
//! decompressed in memory and loaded with `init_module(2)`.

use std::ffi::CString;
use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use libc::{c_long, c_ulong, c_void};
use nurt_contracts::error::{Error, ErrorCode};

use super::{NativeError, NativeResult};

/// Largest module that is decompressed in memory.
const MAX_IMAGE: u64 = 256 * 1024 * 1024;
const NO_FLAGS: c_long = 0;

/// Directories of the configuration of `modprobe`.
const CONFIG_DIRECTORIES: [&str; 5] = [
    "/etc/modprobe.d",
    "/run/modprobe.d",
    "/usr/local/lib/modprobe.d",
    "/usr/lib/modprobe.d",
    "/lib/modprobe.d",
];

/// Directives of the configuration that change how a module loads or unloads.
const DIRECTIVES: [&str; 5] = ["install", "remove", "softdep", "alias", "options"];

/// Where the kernel and the configuration keep the facts about modules.
#[derive(Debug, Clone)]
pub(super) struct Paths {
    /// The list of loaded modules, `/proc/modules`.
    pub proc_modules: PathBuf,
    /// The directory of the modules of the running kernel.
    pub modules_dir: PathBuf,
    /// Directories whose `*.conf` files configure `modprobe`.
    pub config_dirs: Vec<PathBuf>,
    /// Files that configure `modprobe`.
    pub config_files: Vec<PathBuf>,
}

impl Paths {
    /// The locations of the running system. A kernel whose release cannot be
    /// read has no `modules.dep`, which makes loading unavailable.
    pub(super) fn system() -> Self {
        let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        Self {
            proc_modules: PathBuf::from("/proc/modules"),
            modules_dir: Path::new("/lib/modules").join(release.trim()),
            config_dirs: CONFIG_DIRECTORIES.iter().map(PathBuf::from).collect(),
            config_files: vec![PathBuf::from("/etc/modprobe.conf")],
        }
    }
}

/// A module as `/proc/modules` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Loaded {
    /// Name of the module.
    pub name: String,
    /// Number of users of the module.
    pub users: u64,
}

/// A line of `modules.dep`: the file of a module and the files it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    /// File of the module, relative to the directory of the modules.
    pub path: String,
    /// Files of the modules that it needs, the nearest first.
    pub deps: Vec<String>,
}

/// The name of a module as the kernel writes it: `_` instead of `-`.
pub(super) fn normalize(name: &str) -> String {
    name.replace('-', "_")
}

/// The name of the module of the file `path`.
pub(super) fn module_name(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.find(".ko").map_or(file, |at| &file[..at]);
    normalize(stem)
}

/// The modules in the text of `/proc/modules`.
pub(super) fn parse_proc_modules(text: &str) -> Vec<Loaded> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?;
            let _size = fields.next()?;
            let users = fields.next()?.parse().ok()?;
            Some(Loaded {
                name: normalize(name),
                users,
            })
        })
        .collect()
}

/// The entries in the text of `modules.dep`.
pub(super) fn parse_dep(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| {
            let (path, deps) = line.split_once(':')?;
            Some(Entry {
                path: path.trim().to_owned(),
                deps: deps.split_whitespace().map(str::to_owned).collect(),
            })
        })
        .collect()
}

/// Returns the entry of the module with the name.
fn find_entry<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
    entries
        .iter()
        .find(|entry| module_name(&entry.path) == name)
}

/// Whether the text of `modules.builtin` lists the module.
pub(super) fn is_builtin(text: &str, name: &str) -> bool {
    text.lines().any(|line| module_name(line.trim()) == name)
}

/// Whether the text of a configuration file of `modprobe` changes how the
/// module `name` loads: a directive that names it. `blacklist` does not,
/// because `modprobe` ignores it for a module that is loaded by name.
pub(super) fn config_mentions(text: &str, name: &str) -> bool {
    text.lines().any(|line| {
        let mut words = line.split_whitespace();
        match words.next() {
            Some(directive) if DIRECTIVES.contains(&directive) => {
                words.any(|word| normalize(word) == name)
            }
            _ => false,
        }
    })
}

/// Returns the text of the file, if it can be read.
fn read_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// The reason why the program has to load or unload one of `names`, when the
/// configuration of `modprobe` or the soft dependencies of the kernel name it.
fn conflict(paths: &Paths, names: &[String]) -> Option<String> {
    let mut texts: Vec<String> = Vec::new();
    for directory in &paths.config_dirs {
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.path();
            if file
                .extension()
                .is_some_and(|extension| extension == "conf")
            {
                texts.extend(read_text(&file));
            }
        }
    }
    texts.extend(paths.config_files.iter().filter_map(|file| read_text(file)));
    texts.extend(read_text(&paths.modules_dir.join("modules.softdep")));
    names
        .iter()
        .find(|name| texts.iter().any(|text| config_mentions(text, name)))
        .map(|name| format!("the configuration of modprobe mentions `{name}`"))
}

/// Returns the index of the available modules.
fn index(paths: &Paths) -> NativeResult<Vec<Entry>> {
    let file = paths.modules_dir.join("modules.dep");
    match std::fs::read_to_string(&file) {
        Ok(text) => Ok(parse_dep(&text)),
        Err(error) => Err(NativeError::unavailable(format!(
            "cannot read `{}`: {error}",
            file.display()
        ))),
    }
}

/// Returns the loaded modules.
fn loaded(paths: &Paths) -> NativeResult<Vec<Loaded>> {
    match std::fs::read_to_string(&paths.proc_modules) {
        Ok(text) => Ok(parse_proc_modules(&text)),
        Err(error) => Err(NativeError::unavailable(format!(
            "cannot read `{}`: {error}",
            paths.proc_modules.display()
        ))),
    }
}

/// Whether the module is loaded.
pub(super) fn is_loaded(paths: &Paths, name: &str) -> NativeResult<bool> {
    let wanted = normalize(name);
    Ok(loaded(paths)?.iter().any(|module| module.name == wanted))
}

/// What loading a module takes.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Loading {
    /// The module is part of the kernel; nothing to load.
    Builtin,
    /// The files to load in order, each with the name of its module.
    Files(Vec<(String, PathBuf)>),
}

/// The files that loading `wanted` takes, without loading anything.
pub(super) fn plan_load(paths: &Paths, wanted: &str) -> NativeResult<Loading> {
    let entries = index(paths)?;
    let Some(entry) = find_entry(&entries, wanted) else {
        let builtin = read_text(&paths.modules_dir.join("modules.builtin"))
            .is_some_and(|text| is_builtin(&text, wanted));
        return if builtin {
            Ok(Loading::Builtin)
        } else {
            Err(NativeError::unavailable(format!(
                "`{wanted}` is not in modules.dep; it can be an alias"
            )))
        };
    };
    let mut files: Vec<(String, PathBuf)> = entry
        .deps
        .iter()
        .rev()
        .map(|dep| (module_name(dep), paths.modules_dir.join(dep)))
        .collect();
    files.push((wanted.to_owned(), paths.modules_dir.join(&entry.path)));
    let names: Vec<String> = files.iter().map(|(name, _)| name.clone()).collect();
    if let Some(reason) = conflict(paths, &names) {
        return Err(NativeError::Unavailable(reason));
    }
    Ok(Loading::Files(files))
}

/// Decompresses the module file.
fn decompress(path: &Path) -> std::io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let mut image = Vec::new();
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("xz") => liblzma::read::XzDecoder::new(file)
            .take(MAX_IMAGE)
            .read_to_end(&mut image)?,
        Some("zst") => zstd::stream::read::Decoder::new(file)?
            .take(MAX_IMAGE)
            .read_to_end(&mut image)?,
        _ => flate2::read::GzDecoder::new(file)
            .take(MAX_IMAGE)
            .read_to_end(&mut image)?,
    };
    Ok(image)
}

/// Converts the result code of the call to a result.
fn finish(code: c_long) -> std::io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Inserts the module file `path` into the kernel.
fn insert(path: &Path, params: &str) -> std::io::Result<()> {
    let params_c = CString::new(params).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a module parameter holds a NUL character",
        )
    })?;
    let compressed = matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("xz" | "zst" | "gz")
    );
    if compressed {
        let image = decompress(path)?;
        // SAFETY: `image` is readable for `image.len()` bytes and `params_c`
        // is a NUL-terminated string; both outlive the call, which only reads
        // them.
        let code = unsafe {
            libc::syscall(
                libc::SYS_init_module,
                image.as_ptr().cast::<c_void>(),
                image.len() as c_ulong,
                params_c.as_ptr(),
            )
        };
        return finish(code);
    }
    let file = File::open(path)?;
    // SAFETY: the descriptor stays open until the call returns and `params_c`
    // is a NUL-terminated string that outlives it.
    let code = unsafe {
        libc::syscall(
            libc::SYS_finit_module,
            c_long::from(file.as_raw_fd()),
            params_c.as_ptr(),
            NO_FLAGS,
        )
    };
    finish(code)
}

/// Removes the module `name` from the kernel without waiting for its users.
fn remove(name: &str) -> std::io::Result<()> {
    let name_c = CString::new(name).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a module name holds a NUL character",
        )
    })?;
    // SAFETY: `name_c` is a NUL-terminated string that outlives the call.
    let code = unsafe {
        libc::syscall(
            libc::SYS_delete_module,
            name_c.as_ptr(),
            c_long::from(libc::O_NONBLOCK),
        )
    };
    finish(code)
}

/// Builds the error of a failed module action.
fn failure(action: &str, name: &str, error: &std::io::Error) -> NativeError {
    match error.raw_os_error() {
        Some(libc::EPERM | libc::EACCES) => {
            NativeError::denied(format!("cannot {action} the module `{name}`: {error}"))
        }
        Some(libc::ENOSYS) => {
            NativeError::unavailable(format!("cannot {action} the module `{name}`: {error}"))
        }
        Some(libc::EBUSY) => NativeError::Failed(Error::new(
            ErrorCode::InUse,
            format!("the module `{name}` is in use"),
        )),
        Some(libc::ENOENT) if action == "unload" => NativeError::Failed(Error::new(
            ErrorCode::NotFound,
            format!("the module `{name}` is not loaded"),
        )),
        _ => NativeError::Failed(Error::new(
            ErrorCode::StageFailed,
            format!("cannot {action} the module `{name}`: {error}"),
        )),
    }
}

/// Loads `name` with `params`, after the modules it needs.
pub(super) fn load(paths: &Paths, name: &str, params: &[String]) -> NativeResult<()> {
    let wanted = normalize(name);
    let files = match plan_load(paths, &wanted)? {
        Loading::Builtin => return Ok(()),
        Loading::Files(files) => files,
    };
    let present = loaded(paths)?;
    for (module, file) in files {
        if present.iter().any(|known| known.name == module) {
            continue;
        }
        let own = if module == wanted {
            params.join(" ")
        } else {
            String::new()
        };
        match insert(&file, &own) {
            Ok(()) => {}
            Err(error) if error.raw_os_error() == Some(libc::EEXIST) => {}
            Err(error) => return Err(failure("load", &module, &error)),
        }
    }
    Ok(())
}

/// Unloads `name`, then the modules it needed that nothing uses any more.
pub(super) fn unload(paths: &Paths, name: &str) -> NativeResult<()> {
    let wanted = normalize(name);
    let entries = index(paths)?;
    let dependencies: Vec<String> = find_entry(&entries, &wanted)
        .map(|entry| entry.deps.iter().map(|dep| module_name(dep)).collect())
        .unwrap_or_default();
    let mut names = vec![wanted.clone()];
    names.extend(dependencies.iter().cloned());
    if let Some(reason) = conflict(paths, &names) {
        return Err(NativeError::Unavailable(reason));
    }
    remove(&wanted).map_err(|error| failure("unload", &wanted, &error))?;
    for dependency in dependencies {
        let idle = loaded(paths)?
            .iter()
            .any(|module| module.name == dependency && module.users == 0);
        if idle {
            // A dependency that another module claimed in the meantime stays.
            remove(&dependency).ok();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROC_MODULES: &str = "\
xfs 2043904 1 - Live 0x0000000000000000
libcrc32c 12288 1 xfs, Live 0x0000000000000000
snd_hda_intel 61440 0 - Live 0x0000000000000000
";

    const DEP: &str = "\
kernel/fs/xfs/xfs.ko.xz: kernel/lib/libcrc32c.ko.xz kernel/lib/crc32.ko.xz
kernel/lib/libcrc32c.ko.xz: kernel/lib/crc32.ko.xz
kernel/lib/crc32.ko.xz:
kernel/sound/pci/hda/snd-hda-intel.ko:\x20
";

    /// Builds a directory tree of modules for the tests.
    fn tree() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().expect("temporary directory");
        let modules_dir = dir.path().join("lib/modules/6.12.0");
        std::fs::create_dir_all(&modules_dir).expect("directories");
        std::fs::write(modules_dir.join("modules.dep"), DEP).expect("modules.dep");
        std::fs::write(
            modules_dir.join("modules.builtin"),
            "kernel/fs/ext4/ext4.ko\nkernel/drivers/char/random.ko\n",
        )
        .expect("modules.builtin");
        let config = dir.path().join("modprobe.d");
        std::fs::create_dir_all(&config).expect("config directory");
        let proc_modules = dir.path().join("proc_modules");
        std::fs::write(&proc_modules, PROC_MODULES).expect("proc modules");
        let paths = Paths {
            proc_modules,
            modules_dir,
            config_dirs: vec![config],
            config_files: Vec::new(),
        };
        (dir, paths)
    }

    /// Covers the case: names are normalized and taken from files.
    #[test]
    fn names_are_normalized_and_taken_from_files() {
        assert_eq!(normalize("snd-hda-intel"), "snd_hda_intel");
        assert_eq!(module_name("kernel/fs/xfs/xfs.ko.xz"), "xfs");
        assert_eq!(
            module_name("kernel/sound/snd-hda-intel.ko"),
            "snd_hda_intel"
        );
        assert_eq!(module_name("kernel/lib/crc32.ko.zst"), "crc32");
        assert_eq!(module_name("plain.ko.gz"), "plain");
    }

    /// Covers the case: loaded modules are read with their users.
    #[test]
    fn loaded_modules_are_read_with_their_users() {
        let modules = parse_proc_modules(PROC_MODULES);
        assert_eq!(modules.len(), 3);
        assert_eq!(
            modules[1],
            Loaded {
                name: "libcrc32c".to_owned(),
                users: 1
            }
        );
        assert_eq!(modules[2].users, 0);
        assert!(parse_proc_modules("garbage").is_empty());
    }

    /// Covers the case: dependencies are read with their order.
    #[test]
    fn dependencies_are_read_with_their_order() {
        let entries = parse_dep(DEP);
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].path, "kernel/fs/xfs/xfs.ko.xz");
        assert_eq!(
            entries[0].deps,
            ["kernel/lib/libcrc32c.ko.xz", "kernel/lib/crc32.ko.xz"]
        );
        assert!(entries[2].deps.is_empty());
    }

    /// Covers the case: builtin modules are listed by name.
    #[test]
    fn builtin_modules_are_listed_by_name() {
        let text = "kernel/fs/ext4/ext4.ko\nkernel/drivers/char/random.ko\n";
        assert!(is_builtin(text, "ext4"));
        assert!(!is_builtin(text, "xfs"));
    }

    /// Covers the case: a directive that names the module is a conflict.
    #[test]
    fn a_directive_that_names_the_module_is_a_conflict() {
        assert!(config_mentions("options kvm_intel nested=1\n", "kvm_intel"));
        assert!(config_mentions(
            "install usb-storage /bin/true\n",
            "usb_storage"
        ));
        assert!(config_mentions(
            "alias char-major-10-175 agpgart\n",
            "agpgart"
        ));
        assert!(config_mentions("softdep mod pre: other\n", "other"));
        assert!(config_mentions("remove foo /bin/true\n", "foo"));
    }

    /// Covers the case: a blacklist a comment and other modules are no conflict.
    #[test]
    fn a_blacklist_a_comment_and_other_modules_are_no_conflict() {
        assert!(!config_mentions("blacklist nouveau\n", "nouveau"));
        assert!(!config_mentions("# options foo bar=1\n", "foo"));
        assert!(!config_mentions("options kvm_intel nested=1\n", "xfs"));
        assert!(!config_mentions("", "xfs"));
    }

    /// Covers the case: a module loads after its dependencies in reverse listing order.
    #[test]
    fn a_module_loads_after_its_dependencies_in_reverse_listing_order() {
        let (_dir, paths) = tree();
        let Loading::Files(files) = plan_load(&paths, "xfs").expect("plan") else {
            panic!("files expected");
        };
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["crc32", "libcrc32c", "xfs"]);
        assert!(
            files[2]
                .1
                .ends_with("lib/modules/6.12.0/kernel/fs/xfs/xfs.ko.xz")
        );
    }

    /// Covers the case: a module without dependencies has one file.
    #[test]
    fn a_module_without_dependencies_has_one_file() {
        let (_dir, paths) = tree();
        let Loading::Files(files) = plan_load(&paths, "snd_hda_intel").expect("plan") else {
            panic!("files expected");
        };
        assert_eq!(files.len(), 1);
    }

    /// Covers the case: a builtin module needs nothing.
    #[test]
    fn a_builtin_module_needs_nothing() {
        let (_dir, paths) = tree();
        assert_eq!(plan_load(&paths, "ext4").expect("plan"), Loading::Builtin);
    }

    /// Covers the case: an unknown name may be an alias and goes to the program.
    #[test]
    fn an_unknown_name_may_be_an_alias_and_goes_to_the_program() {
        let (_dir, paths) = tree();
        let error = plan_load(&paths, "pci:v00008086").expect_err("an error");
        assert!(matches!(error, NativeError::Unavailable(_)), "{error:?}");
    }

    /// Covers the case: the configuration of modprobe sends a module to the program.
    #[test]
    fn the_configuration_of_modprobe_sends_a_module_to_the_program() {
        let (_dir, paths) = tree();
        std::fs::write(
            paths.config_dirs[0].join("kvm.conf"),
            "options libcrc32c debug=1\n",
        )
        .expect("config");
        let error = plan_load(&paths, "xfs").expect_err("an error");
        match error {
            NativeError::Unavailable(reason) => assert!(reason.contains("libcrc32c"), "{reason}"),
            other => panic!("unexpected {other:?}"),
        }
        assert!(plan_load(&paths, "snd_hda_intel").is_ok());
    }

    /// Covers the case: a file that is not a conf file is ignored.
    #[test]
    fn a_file_that_is_not_a_conf_file_is_ignored() {
        let (_dir, paths) = tree();
        std::fs::write(
            paths.config_dirs[0].join("xfs.conf.disabled"),
            "options xfs a=1\n",
        )
        .expect("config");
        assert!(plan_load(&paths, "xfs").is_ok());
    }

    /// Covers the case: loaded state follows the list of the kernel.
    #[test]
    fn loaded_state_follows_the_list_of_the_kernel() {
        let (_dir, paths) = tree();
        assert!(is_loaded(&paths, "xfs").expect("state"));
        assert!(is_loaded(&paths, "snd-hda-intel").expect("state"));
        assert!(!is_loaded(&paths, "ext4").expect("state"));
    }

    /// Covers the case: a missing index makes the interface unavailable.
    #[test]
    fn a_missing_index_makes_the_interface_unavailable() {
        let (_dir, mut paths) = tree();
        paths.modules_dir = paths.modules_dir.join("absent");
        let error = plan_load(&paths, "xfs").expect_err("an error");
        assert!(matches!(error, NativeError::Unavailable(_)), "{error:?}");
        let error = unload(&paths, "xfs").expect_err("an error");
        assert!(matches!(error, NativeError::Unavailable(_)), "{error:?}");
    }

    /// Covers the case: a module with a configuration is not unloaded natively.
    #[test]
    fn a_module_with_a_configuration_is_not_unloaded_natively() {
        let (_dir, paths) = tree();
        std::fs::write(
            paths.config_dirs[0].join("xfs.conf"),
            "remove xfs /bin/true\n",
        )
        .expect("config");
        let error = unload(&paths, "xfs").expect_err("an error");
        assert!(matches!(error, NativeError::Unavailable(_)), "{error:?}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
