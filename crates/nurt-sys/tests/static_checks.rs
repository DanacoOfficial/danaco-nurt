// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/tests/static_checks.rs
// Responsibility:   Static checks of the system, administration, network, schedule and program crates.
// Dependencies:     regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Static checks of the system, administration, network, schedule and program
//! crates.
//!
//! The checks read the sources of the workspace and run none of the code under
//! test. They cover the places where the crates start programs, the
//! portability of their files, the producer header and the absence of network
//! policy keys in the configuration. Patterns that the checks reject are
//! assembled from fragments or written with escapes, so that this file passes
//! the checks it implements.

#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

/// Crates whose files are subject to the checks.
const CRATES: [&str; 6] = [
    "nurt-sys",
    "nurt-syslog",
    "nurt-net",
    "nurt-sched",
    "nurt-service",
    "nurt-programs",
];

/// Catalog groups implemented by [`CRATES`].
const GROUPS: [&str; 6] = [
    "system",
    "administration",
    "package",
    "network",
    "schedule",
    "program",
];

/// Commands of the `system` catalog group implemented by other crates: the
/// program host owns the signals, priorities, limits and jobs of processes.
const FOREIGN_COMMANDS: [&str; 8] = [
    "suspend", "resume", "signal", "signals", "renice", "disown", "exec", "limits",
];

/// Number of lines at the start of a file that hold the producer header.
const HEADER_LINES: usize = 15;

/// Package managers run for `package.install`, `package.remove` and
/// `package.upgrade`.
const PACKAGE_MANAGERS: [&str; 13] = [
    "apt-get", "apt", "dnf", "yum", "zypper", "pacman", "apk", "brew", "winget", "choco", "scoop",
    "flatpak", "snap",
];

/// Running package managers for changing commands is approved; reading
/// package databases stays native.
const PACKAGE_MANAGER_EXECUTION_APPROVED: bool = true;

/// Running programs with `--version` is not approved: versions come from
/// package metadata and executable file headers.
const VERSION_PROBE_APPROVED: bool = false;

/// Crates that start processes and must not be dependencies of [`CRATES`].
const PROCESS_CRATES: [&str; 7] = [
    "nurt-proc",
    "duct",
    "subprocess",
    "xshell",
    "cmd_lib",
    "process-wrap",
    "command-group",
];

/// Programs a site may start.
#[derive(Debug, Clone, Copy)]
enum Allowed {
    /// Exactly the listed programs, named by literals or constants.
    Only(&'static [&'static str]),
    /// Package managers from [`PACKAGE_MANAGERS`], also chosen at run time.
    PackageManagers,
    /// The program named by the caller; literal program names are rejected.
    DescribedProgram,
    /// The programs named by the literals of `Call::new` and `Call::owned`
    /// in the administration module, all in the listed set; the site itself
    /// runs the program of the call.
    NamedByCall(&'static [&'static str]),
}

/// Source file permitted to start programs through the process host.
#[derive(Debug, Clone, Copy)]
struct Site {
    /// Path relative to the workspace root; a directory of the same name
    /// without `.rs` is included.
    path: &'static str,
    /// Programs the site may start.
    allowed: Allowed,
    /// Catalog commands served by the site; empty for code outside stages.
    commands: &'static [&'static str],
    /// The site is approved; otherwise any execution in it is rejected.
    approved: bool,
}

/// Commands that manage services.
const SERVICE_COMMANDS: &[&str] = &["services", "start", "restart", "enable", "disable"];

/// Programs of the firewall, network and clock commands (`admin/tool.rs`).
const NETWORK_PROGRAMS: &[&str] = &[
    "nft",
    "firewall-cmd",
    "ufw",
    "pfctl",
    "ip",
    "route",
    "netstat",
    "resolvectl",
    "networksetup",
    "timedatectl",
    "systemsetup",
    "tzutil",
    "date",
    "reg",
    "netsh",
    "sc",
    "cmd",
    "ipconfig",
];

/// Commands that change the firewall, the routes, the DNS and the clock.
const NETWORK_COMMANDS: &[&str] = &[
    "firewall.rules",
    "firewall.allow",
    "firewall.deny",
    "firewall.remove",
    "network.route_add",
    "network.route_remove",
    "network.dns_set",
    "clock.timezone_set",
    "clock.set",
    "clock.ntp",
];

/// Commands that change accounts, groups, mounts, kernel parameters, power
/// and disks through system programs.
const ADMIN_COMMANDS: &[&str] = &[
    "accounts.create",
    "accounts.modify",
    "accounts.remove",
    "accounts.password",
    "groups.create",
    "groups.remove",
    "groups.add_member",
    "groups.remove_member",
    "mount",
    "unmount",
    "sysctl.set",
    "modules.load",
    "modules.unload",
    "power.restart",
    "power.shutdown",
    "power.cancel",
    "disks.partition",
    "disks.format",
];

/// Programs that the administration commands start; they build the program
/// from the plan of the command, so the site of the execution takes the
/// program named by the caller.
const ADMIN_PROGRAMS: &[&str] = &[
    "useradd",
    "sysadminctl",
    "net",
    "usermod",
    "dscl",
    "userdel",
    "chpasswd",
    "groupadd",
    "dseditgroup",
    "groupdel",
    "gpasswd",
    "mount",
    "mountvol",
    "umount",
    "sysctl",
    "modprobe",
    "lsmod",
    "shutdown",
    "pkill",
    "parted",
    "lsblk",
    "diskutil",
    "mkfs",
    "diskpart",
    "format",
];

/// Sites permitted to start programs.
const SITES: [Site; 7] = [
    Site {
        path: "crates/nurt-sys/src/services/macos.rs",
        allowed: Allowed::Only(&["launchctl"]),
        commands: SERVICE_COMMANDS,
        approved: true,
    },
    Site {
        path: "crates/nurt-service/src/install/macos.rs",
        allowed: Allowed::Only(&["launchctl"]),
        commands: &[],
        approved: true,
    },
    Site {
        path: "crates/nurt-sys/src/admin/sys.rs",
        allowed: Allowed::DescribedProgram,
        commands: &[],
        approved: true,
    },
    Site {
        path: "crates/nurt-sys/src/admin/mod.rs",
        allowed: Allowed::Only(ADMIN_PROGRAMS),
        commands: ADMIN_COMMANDS,
        approved: true,
    },
    Site {
        path: "crates/nurt-sys/src/package/exec.rs",
        allowed: Allowed::PackageManagers,
        commands: &["package.install", "package.remove", "package.upgrade"],
        approved: PACKAGE_MANAGER_EXECUTION_APPROVED,
    },
    Site {
        path: "crates/nurt-programs/src/help.rs",
        allowed: Allowed::DescribedProgram,
        commands: &["program.describe"],
        approved: true,
    },
    Site {
        path: "crates/nurt-sys/src/admin/tool.rs",
        allowed: Allowed::NamedByCall(NETWORK_PROGRAMS),
        commands: NETWORK_COMMANDS,
        approved: true,
    },
];

/// File outside the approved sites that runs program specifications built by
/// an approved site.
#[derive(Debug, Clone, Copy)]
struct Delegation {
    /// Path of the file relative to the workspace root.
    path: &'static str,
    /// Path of the approved site that builds the specifications.
    site: &'static str,
    /// Pattern of the call of the site that builds a specification.
    builder: &'static str,
}

/// The package stages run the command lines of the package managers in the
/// stage module, between the checks of the transaction; every specification
/// comes from the builder of the package manager site.
const DELEGATIONS: [Delegation; 1] = [Delegation {
    path: "crates/nurt-sys/src/package/mod.rs",
    site: "crates/nurt-sys/src/package/exec.rs",
    builder: r"exec\s*::\s*program_spec\s*\(",
}];

fn workspace_root() -> PathBuf {
    Path::new(
        std::env::var("CARGO_MANIFEST_DIR")
            .as_deref()
            .unwrap_or(env!("CARGO_MANIFEST_DIR")),
    )
    .ancestors()
    .nth(2)
    .expect("the crate lies two levels below the workspace root")
    .to_path_buf()
}

fn relative(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Regular files under `dir`, sorted; build output and hidden directories are
/// skipped.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("directory entry is readable").path();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let name = name.unwrap_or_default();
            if path.is_dir() {
                if name != "target" && !name.starts_with('.') {
                    pending.push(path);
                }
            } else if path.is_file() {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Text of a file; `None` for files that are not UTF-8 text.
fn read_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.contains(&e))
}

fn line_of(code: &str, offset: usize) -> usize {
    code[..offset].bytes().filter(|&b| b == b'\n').count() + 1
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Rust source with comments removed and literals separated from the code.
#[derive(Debug, Default)]
struct Scanned {
    /// Code with comments and the contents of literals replaced by spaces.
    /// Line breaks are kept and other non-ASCII characters become `_`, so
    /// byte offsets equal character offsets and map to source lines.
    code: String,
    /// String literals by the offset of their first character in `code`.
    literals: BTreeMap<usize, String>,
    /// Names of modules declared as `mod name;` under `#[cfg(test)]`.
    test_modules: Vec<String>,
}

struct Scanner {
    chars: Vec<char>,
    pos: usize,
    code: String,
    literals: BTreeMap<usize, String>,
}

impl Scanner {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.pos + ahead).copied()
    }

    fn emit(&mut self, c: char) {
        self.code.push(if c.is_ascii() { c } else { '_' });
    }

    fn blank(&mut self, c: char) {
        self.code.push(if c == '\n' { '\n' } else { ' ' });
    }

    fn run(mut self) -> (String, BTreeMap<usize, String>) {
        while let Some(c) = self.peek(0) {
            match (c, self.peek(1)) {
                ('/', Some('/')) => self.line_comment(),
                ('/', Some('*')) => self.block_comment(),
                ('"', _) => self.string(0),
                ('r', _) if self.raw_string_hashes().is_some() => {
                    let hashes = self.raw_string_hashes().unwrap_or_default();
                    self.string(hashes + 1);
                }
                ('\'', _) => self.quote(),
                _ => {
                    self.emit(c);
                    self.pos += 1;
                }
            }
        }
        (self.code, self.literals)
    }

    fn line_comment(&mut self) {
        while let Some(c) = self.peek(0) {
            if c == '\n' {
                return;
            }
            self.blank(c);
            self.pos += 1;
        }
    }

    fn block_comment(&mut self) {
        let mut depth = 0usize;
        while let Some(c) = self.peek(0) {
            let next = self.peek(1);
            if c == '/' && next == Some('*') {
                depth += 1;
            } else if c == '*' && next == Some('/') {
                depth -= 1;
            } else {
                self.blank(c);
                self.pos += 1;
                continue;
            }
            self.code.push_str("  ");
            self.pos += 2;
            if depth == 0 {
                return;
            }
        }
    }

    /// Number of `#` after an `r` that starts a raw string literal.
    fn raw_string_hashes(&self) -> Option<usize> {
        let before = self
            .pos
            .checked_sub(1)
            .and_then(|i| self.chars.get(i))
            .copied();
        let prefix_ok = match before {
            None => true,
            Some('b' | 'c') => {
                let earlier = self
                    .pos
                    .checked_sub(2)
                    .and_then(|i| self.chars.get(i))
                    .copied();
                !earlier.is_some_and(is_ident_char)
            }
            Some(c) => !is_ident_char(c),
        };
        if !prefix_ok {
            return None;
        }
        let hashes = self.chars[self.pos + 1..]
            .iter()
            .take_while(|&&c| c == '#')
            .count();
        (self.peek(1 + hashes) == Some('"')).then_some(hashes)
    }

    /// Reads a string literal. `raw` is zero for an ordinary literal and the
    /// number of `#` plus one for a raw literal that starts with `r`.
    fn string(&mut self, raw: usize) {
        let start = self.code.len();
        let opening = if raw == 0 { 1 } else { raw + 1 };
        for _ in 0..opening {
            let c = self.peek(0).unwrap_or('"');
            self.emit(c);
            self.pos += 1;
        }
        let hashes = raw.saturating_sub(1);
        let mut value = String::new();
        while let Some(c) = self.peek(0) {
            if raw == 0 && c == '\\' {
                value.push(c);
                self.blank(c);
                self.pos += 1;
                if let Some(escaped) = self.peek(0) {
                    value.push(escaped);
                    self.blank(escaped);
                    self.pos += 1;
                }
                continue;
            }
            if c == '"' && self.closes_raw(hashes) {
                for _ in 0..=hashes {
                    let closing = self.peek(0).unwrap_or('"');
                    self.emit(closing);
                    self.pos += 1;
                }
                break;
            }
            value.push(c);
            self.blank(c);
            self.pos += 1;
        }
        self.literals.insert(start, value);
    }

    fn closes_raw(&self, hashes: usize) -> bool {
        (1..=hashes).all(|i| self.peek(i) == Some('#'))
    }

    /// Reads a character literal, or a lifetime that is kept as code.
    fn quote(&mut self) {
        let end = match (self.peek(1), self.peek(2)) {
            (Some('\\'), _) => self.chars[self.pos + 3..]
                .iter()
                .position(|&c| c == '\'')
                .map(|i| self.pos + 3 + i),
            (Some(_), Some('\'')) => Some(self.pos + 2),
            _ => None,
        };
        let Some(end) = end else {
            self.emit('\'');
            self.pos += 1;
            return;
        };
        self.emit('\'');
        for i in self.pos + 1..end {
            let c = self.chars[i];
            self.blank(c);
        }
        self.emit('\'');
        self.pos = end + 1;
    }
}

fn scan(source: &str) -> Scanned {
    let scanner = Scanner {
        chars: source.chars().collect(),
        pos: 0,
        code: String::with_capacity(source.len()),
        literals: BTreeMap::new(),
    };
    let (code, literals) = scanner.run();
    let mut scanned = Scanned {
        code,
        literals,
        test_modules: Vec::new(),
    };
    drop_test_items(&mut scanned);
    scanned
}

/// End offset (exclusive) of the item that starts at `start`: the first `;`
/// outside brackets, or the brace that closes the first block.
fn item_end(code: &[u8], start: usize) -> usize {
    let mut depth = 0usize;
    let mut braces = 0usize;
    for (i, &b) in code.iter().enumerate().skip(start) {
        match b {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b'{' => braces += 1,
            b'}' => {
                braces = braces.saturating_sub(1);
                if braces == 0 && depth == 0 {
                    return i + 1;
                }
            }
            b';' if depth == 0 && braces == 0 => return i + 1,
            _ => {}
        }
    }
    code.len()
}

/// Offset after the attributes that follow `start`.
fn skip_attributes(code: &[u8], mut start: usize) -> usize {
    loop {
        while code.get(start).is_some_and(u8::is_ascii_whitespace) {
            start += 1;
        }
        if code.get(start) != Some(&b'#') {
            return start;
        }
        let Some(open) = code[start..].iter().position(|&b| b == b'[') else {
            return start;
        };
        start = item_end_of_brackets(code, start + open);
    }
}

fn item_end_of_brackets(code: &[u8], open: usize) -> usize {
    let mut depth = 0usize;
    for (i, &b) in code.iter().enumerate().skip(open) {
        match b {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
    }
    code.len()
}

/// Blanks the items compiled only for tests and records their module files.
fn drop_test_items(scanned: &mut Scanned) {
    let attribute = Regex::new(r"#\s*\[\s*cfg\s*\(\s*(?:test|all\s*\(\s*test\b[^\]]*\))\s*\)\s*\]")
        .expect("attribute pattern is valid");
    let module = Regex::new(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;")
        .expect("module pattern is valid");
    let path_attribute =
        Regex::new(r"#\s*\[\s*path\s*=\s*").expect("path attribute pattern is valid");
    let mut ranges = Vec::new();
    for found in attribute.find_iter(&scanned.code) {
        let bytes = scanned.code.as_bytes();
        let item = skip_attributes(bytes, found.end());
        let end = item_end(bytes, item);
        if let Some(name) = module.captures(&scanned.code[item..end]) {
            let named_file = path_attribute
                .find(&scanned.code[found.end()..item])
                .and_then(|attr| {
                    let at = found.end() + attr.end();
                    scanned
                        .literals
                        .get(&at)
                        .or_else(|| scanned.literals.get(&(at + 1)))
                })
                .map(|file| file.trim_end_matches(".rs").to_owned());
            scanned
                .test_modules
                .push(named_file.unwrap_or_else(|| name[1].to_owned()));
        }
        ranges.push(found.start()..end);
    }
    let mut code = scanned.code.clone().into_bytes();
    for range in ranges {
        for b in &mut code[range.clone()] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
        scanned.literals.retain(|offset, _| !range.contains(offset));
    }
    scanned.code = String::from_utf8(code).expect("code is ASCII");
}

/// Directory that holds the files of the child modules of `file`.
fn child_module_dir(file: &Path) -> PathBuf {
    let parent = file.parent().unwrap_or(Path::new(""));
    match file.file_name().and_then(|n| n.to_str()) {
        Some("lib.rs" | "main.rs" | "mod.rs") => parent.to_path_buf(),
        _ => parent.join(file.file_stem().unwrap_or_default()),
    }
}

/// Production source file of a crate, scanned.
struct ProductionFile {
    rel: String,
    scanned: Scanned,
}

/// Production sources of [`CRATES`]: `src/` and build scripts, without the
/// files of modules compiled only for tests.
fn production_files(root: &Path) -> Vec<ProductionFile> {
    let mut scanned: Vec<(PathBuf, Scanned)> = Vec::new();
    for krate in CRATES {
        let dir = root.join("crates").join(krate);
        let mut paths = files_under(&dir.join("src"));
        paths.push(dir.join("build.rs"));
        for path in paths {
            if !has_extension(&path, &["rs"]) {
                continue;
            }
            if let Some(text) = read_text(&path) {
                scanned.push((path, scan(&text)));
            }
        }
    }
    let mut excluded = BTreeSet::new();
    for (path, file) in &scanned {
        let dir = child_module_dir(path);
        for name in &file.test_modules {
            excluded.insert(dir.join(format!("{name}.rs")));
            excluded.insert(dir.join(name));
        }
    }
    scanned
        .into_iter()
        .filter(|(path, _)| !excluded.iter().any(|e| path.starts_with(e)))
        .map(|(path, scanned)| ProductionFile {
            rel: relative(root, &path),
            scanned,
        })
        .collect()
}

/// Program named at an execution site.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProgramName {
    /// A string literal, directly or through a constant of the same file.
    Literal(String),
    /// An expression evaluated at run time.
    Dynamic(String),
}

/// Place in production code that starts a program through the process host.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ExecSite {
    line: usize,
    construct: String,
    program: Option<ProgramName>,
}

fn skip_spaces(code: &str, mut offset: usize) -> usize {
    let bytes = code.as_bytes();
    while bytes.get(offset).is_some_and(u8::is_ascii_whitespace) {
        offset += 1;
    }
    offset
}

/// Program named by the expression that starts at `offset`.
fn program_at(scanned: &Scanned, offset: usize) -> ProgramName {
    let offset = skip_spaces(&scanned.code, offset);
    let rest = &scanned.code[offset..];
    if let Some(value) = scanned.literals.get(&offset) {
        return ProgramName::Literal(value.clone());
    }
    let path: String = rest
        .chars()
        .take_while(|&c| is_ident_char(c) || c == ':')
        .collect();
    let after = skip_spaces(&scanned.code, offset + path.len());
    if scanned.code.as_bytes().get(after) == Some(&b'(') && path.ends_with("from") {
        return program_at(scanned, after + 1);
    }
    let name = path.rsplit("::").next().unwrap_or_default();
    constant_value(scanned, name).map_or_else(
        || {
            ProgramName::Dynamic(
                rest.chars()
                    .take_while(|&c| c != ',' && c != '\n')
                    .collect(),
            )
        },
        ProgramName::Literal,
    )
}

/// Value of a string constant declared in the file.
fn constant_value(scanned: &Scanned, name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let pattern = format!(
        r"\bconst\s+{}\s*:\s*&\s*(?:'static\s+)?str\s*=\s*",
        regex::escape(name)
    );
    let found = Regex::new(&pattern).ok()?.find(&scanned.code)?;
    scanned
        .literals
        .get(&skip_spaces(&scanned.code, found.end()))
        .cloned()
}

/// Execution sites of one file.
fn exec_sites(scanned: &Scanned) -> Vec<ExecSite> {
    let construct = Regex::new(
        r"\b(?:ProgramSpec\s*::\s*new\s*\(|(?:ProgramSpec|ServiceSpawnSpec)\s*\{|run_program\b|spawn_service\b)",
    )
    .expect("construct pattern is valid");
    let field = Regex::new(r"\bprogram\s*:").expect("field pattern is valid");
    let mut sites = Vec::new();
    for found in construct.find_iter(&scanned.code) {
        let text = found.as_str();
        let program = if text.ends_with('(') {
            Some(program_at(scanned, found.end()))
        } else if text.ends_with('{') {
            let end = item_end(scanned.code.as_bytes(), found.end() - 1);
            field
                .find(&scanned.code[found.end()..end])
                .map(|f| program_at(scanned, found.end() + f.end()))
        } else {
            None
        };
        sites.push(ExecSite {
            line: line_of(&scanned.code, found.start()),
            construct: text.split_whitespace().collect(),
            program,
        });
    }
    sites
}

/// File name of a program given by path; programs are compared by it.
fn program_file_name(program: &str) -> &str {
    program.rsplit(['/', '\\']).next().unwrap_or(program)
}

/// The `run_program` calls of a delegating file run only specifications
/// bound from the builder of an approved site.
fn runs_delegated_specs(file: &ProductionFile) -> bool {
    let Some(delegation) = DELEGATIONS.iter().find(|d| d.path == file.rel) else {
        return false;
    };
    if !site_for(delegation.site).is_some_and(|site| site.approved) {
        return false;
    }
    let call = Regex::new(r"\brun_program\s*\(\s*&?\s*([A-Za-z_][A-Za-z0-9_]*)\s*,")
        .expect("call pattern is valid");
    let arguments: Vec<String> = call
        .captures_iter(&file.scanned.code)
        .map(|c| c[1].to_owned())
        .collect();
    !arguments.is_empty()
        && arguments.iter().all(|argument| {
            let binding = format!(
                r"\blet\s+(?:mut\s+)?{}\s*=\s*{}",
                regex::escape(argument),
                delegation.builder
            );
            Regex::new(&binding).is_ok_and(|b| b.is_match(&file.scanned.code))
        })
}

/// Offset after the method calls without arguments that follow `offset`, as
/// in `"x".to_owned()`.
fn skip_method_calls(code: &str, mut offset: usize) -> usize {
    let call = Regex::new(r"^\s*\.\s*[A-Za-z_][A-Za-z0-9_]*\s*(?:::\s*<[^>]*>\s*)?\(\s*\)")
        .expect("call pattern is valid");
    while let Some(found) = call.find(&code[offset..]) {
        offset += found.end();
    }
    skip_spaces(code, offset)
}

/// The literal `--version` at `offset` ends its argument list and asks the
/// program for its own version. Followed by another argument, the option
/// selects the version of a package.
fn is_version_probe(scanned: &Scanned, offset: usize, value: &str) -> bool {
    if value != "--version" {
        return false;
    }
    let code = scanned.code.as_bytes();
    let quote = |from: usize| {
        code.get(from..)
            .and_then(|rest| rest.iter().position(|&b| b == b'"'))
            .map(|i| from + i)
    };
    let Some(close) = quote(offset).and_then(|open| quote(open + 1)) else {
        return true;
    };
    let mut next = close + 1;
    while code.get(next) == Some(&b'#') {
        next += 1;
    }
    let next = skip_method_calls(&scanned.code, next);
    if code.get(next) != Some(&b',') {
        return true;
    }
    let after = skip_spaces(&scanned.code, next + 1);
    matches!(code.get(after), Some(b']' | b')') | None)
}

fn site_for(rel: &str) -> Option<&'static Site> {
    SITES.iter().find(|site| {
        let dir = site.path.trim_end_matches(".rs");
        rel == site.path || rel.starts_with(&format!("{dir}/"))
    })
}

/// Direct process creation, outside the process host.
fn direct_process_patterns() -> Vec<(&'static str, Regex)> {
    [
        (
            "std::process types",
            r"\bprocess\s*::\s*(?:Command|Stdio|Child)\b",
        ),
        (
            "std::process types",
            r"\bprocess\s*::\s*\{[^}]*\b(?:Command|Stdio|Child)\b",
        ),
        ("command builder", r"\bCommand\s*::\s*new\b|\bCommandExt\b"),
        (
            "operating system process creation",
            r"\b(?:CreateProcess\w*|ShellExecute\w*|WinExec|posix_spawnp?)\b",
        ),
        (
            "operating system process creation",
            r"\b(?:libc|nix\s*::\s*unistd)\s*::\s*(?:system|popen|fork|vfork|exec\w*)\b",
        ),
    ]
    .into_iter()
    .map(|(label, pattern)| (label, Regex::new(pattern).expect("pattern is valid")))
    .collect()
}

fn manifest_dependencies(manifest: &toml::Table) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let sections = ["dependencies", "dev-dependencies", "build-dependencies"];
    let mut tables: Vec<&toml::Table> = vec![manifest];
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        tables.extend(targets.values().filter_map(toml::Value::as_table));
    }
    for table in tables {
        for section in sections {
            if let Some(deps) = table.get(section).and_then(toml::Value::as_table) {
                names.extend(deps.keys().cloned());
            }
        }
    }
    names
}

#[test]
fn static_no_std_process_command_in_d7_crates() {
    let root = workspace_root();
    let patterns = direct_process_patterns();
    let mut findings = Vec::new();
    for file in production_files(&root) {
        for (label, pattern) in &patterns {
            for found in pattern.find_iter(&file.scanned.code) {
                let line = line_of(&file.scanned.code, found.start());
                findings.push(format!("{}:{line}: {label}: {}", file.rel, found.as_str()));
            }
        }
    }
    for krate in CRATES {
        let path = root.join("crates").join(krate).join("Cargo.toml");
        let manifest: toml::Table = read_text(&path)
            .expect("crate manifest is readable")
            .parse()
            .expect("crate manifest is valid TOML");
        for name in manifest_dependencies(&manifest) {
            if PROCESS_CRATES.contains(&name.as_str()) {
                findings.push(format!(
                    "{}: process crate dependency: {name}",
                    relative(&root, &path)
                ));
            }
        }
    }
    assert!(
        findings.is_empty(),
        "programs are started only through the process host:\n{}",
        findings.join("\n")
    );
}

/// Findings for the program named at one execution site of an approved file.
fn program_findings(site: &Site, rel: &str, exec: &ExecSite) -> Option<String> {
    let program = exec.program.as_ref()?;
    let location = format!("{rel}:{}", exec.line);
    match (site.allowed, program) {
        (Allowed::Only(names), ProgramName::Literal(name))
            if !names.contains(&program_file_name(name)) =>
        {
            Some(format!(
                "{location}: program `{name}` is not permitted here"
            ))
        }
        (Allowed::Only(_), ProgramName::Dynamic(expr)) => Some(format!(
            "{location}: program must be a literal or a constant, found `{expr}`"
        )),
        (Allowed::PackageManagers, ProgramName::Literal(name))
            if !PACKAGE_MANAGERS.contains(&name.as_str()) =>
        {
            Some(format!("{location}: `{name}` is not a package manager"))
        }
        (Allowed::DescribedProgram, ProgramName::Literal(name)) => Some(format!(
            "{location}: only the described program is run, found `{name}`"
        )),
        (Allowed::NamedByCall(names), ProgramName::Literal(name))
            if !names.contains(&program_file_name(name)) =>
        {
            Some(format!(
                "{location}: program `{name}` is not permitted here"
            ))
        }
        (Allowed::NamedByCall(_), ProgramName::Dynamic(expr))
            if !expr.trim_start().starts_with("call.program") =>
        {
            Some(format!(
                "{location}: the program must be the program of the call, found `{expr}`"
            ))
        }
        _ => None,
    }
}

/// Findings for the option literals of a file with execution sites.
fn option_findings(rel: &str, scanned: &Scanned, site: Option<&Site>) -> Vec<String> {
    let help_permitted = site.is_some_and(|s| matches!(s.allowed, Allowed::DescribedProgram));
    let mut findings = Vec::new();
    for (offset, value) in &scanned.literals {
        let line = line_of(&scanned.code, *offset);
        if !VERSION_PROBE_APPROVED && is_version_probe(scanned, *offset, value) {
            findings.push(format!("{rel}:{line}: `--version` probe awaits approval"));
        }
        if value.starts_with("--help") && !help_permitted {
            findings.push(format!(
                "{rel}:{line}: `--help` is run only by program descriptions"
            ));
        }
    }
    findings
}

fn file_exec_findings(file: &ProductionFile, sites: &[ExecSite]) -> Vec<String> {
    let site = site_for(&file.rel);
    let mut findings = option_findings(&file.rel, &file.scanned, site);
    let delegated = runs_delegated_specs(file);
    match site {
        None => findings.extend(
            sites
                .iter()
                .filter(|s| !(delegated && s.construct == "run_program"))
                .map(|s| {
                    format!(
                        "{}:{}: `{}` outside an approved site",
                        file.rel, s.line, s.construct
                    )
                }),
        ),
        Some(site) if !site.approved => findings.extend(sites.iter().map(|s| {
            format!(
                "{}:{}: `{}` awaits approval of the site",
                file.rel, s.line, s.construct
            )
        })),
        Some(site) => findings.extend(
            sites
                .iter()
                .filter_map(|exec| program_findings(site, &file.rel, exec)),
        ),
    }
    findings
}

#[test]
fn static_only_launchctl_and_approved_external_programs() {
    let root = workspace_root();
    let mut findings = Vec::new();
    for file in production_files(&root) {
        let sites = exec_sites(&file.scanned);
        if !sites.is_empty() {
            findings.extend(file_exec_findings(&file, &sites));
        }
    }
    assert!(
        findings.is_empty(),
        "programs are started only at approved sites:\n{}",
        findings.join("\n")
    );
}

/// Commands of the catalog groups in [`GROUPS`], by name.
fn domain_commands(root: &Path) -> BTreeMap<String, toml::Table> {
    let mut commands = BTreeMap::new();
    for group in GROUPS {
        let path = root.join("catalog").join(format!("{group}.toml"));
        let catalog: toml::Table = read_text(&path)
            .expect("catalog file is readable")
            .parse()
            .expect("catalog file is valid TOML");
        let entries = catalog.get("command").and_then(toml::Value::as_array);
        for entry in entries.into_iter().flatten() {
            let table = entry.as_table().expect("command entry is a table").clone();
            let name = table
                .get("name")
                .and_then(toml::Value::as_str)
                .unwrap_or_default();
            if !FOREIGN_COMMANDS.contains(&name) {
                commands.insert(name.to_owned(), table);
            }
        }
    }
    commands
}

fn string_field<'a>(table: &'a toml::Table, key: &str) -> Option<&'a str> {
    table.get(key).and_then(toml::Value::as_str)
}

fn external_programs(command: &toml::Table) -> Vec<String> {
    command
        .get("external")
        .and_then(|e| e.get("programs"))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// Findings when `command` does not declare the external use of `site`.
fn declaration_findings(
    site: &Site,
    name: &str,
    command: &toml::Table,
    used: &[String],
) -> Vec<String> {
    let external = command.get("external").and_then(toml::Value::as_table);
    let kind = external.and_then(|e| string_field(e, "kind"));
    let declared = external_programs(command);
    let mut findings = Vec::new();
    match site.allowed {
        Allowed::Only(_) | Allowed::NamedByCall(_) => {
            if kind != Some("system_program") {
                findings.push(format!(
                    "{name}: external kind `system_program` is not declared"
                ));
            }
            for program in used.iter().filter(|p| !declared.contains(p)) {
                findings.push(format!("{name}: program `{program}` is not declared"));
            }
        }
        Allowed::PackageManagers => {
            if string_field(command, "implementation") != Some("package_manager") {
                findings.push(format!(
                    "{name}: implementation `package_manager` is not declared"
                ));
            }
        }
        Allowed::DescribedProgram => {
            if kind != Some("user_program") {
                findings.push(format!(
                    "{name}: external kind `user_program` is not declared"
                ));
            }
        }
    }
    findings
}

/// Programs named by literals at the execution sites of the files of `site`.
fn used_programs(files: &[ProductionFile], site: &Site) -> Option<Vec<String>> {
    let mut used = BTreeSet::new();
    let mut any = false;
    for file in files
        .iter()
        .filter(|f| site_for(&f.rel).is_some_and(|s| s.path == site.path))
    {
        for exec in exec_sites(&file.scanned) {
            any = true;
            if let Some(ProgramName::Literal(name)) = exec.program {
                used.insert(program_file_name(&name).to_owned());
            }
        }
    }
    any.then(|| used.into_iter().collect())
}

#[path = "static_checks/portability_and_headers.rs"]
mod portability_and_headers;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
