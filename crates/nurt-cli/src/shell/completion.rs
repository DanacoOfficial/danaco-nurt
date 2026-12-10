// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::completion
// Responsibility:   Completion of the arguments of other programs: declared rules, sources of words and the flags read from `--help`.
// Dependencies:     prompt
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Completion of the arguments of other programs.
//!
//! The commands of the language complete from the catalog. For any other
//! program the shell completes from [`Rule`]s that the account declares with
//! `complete`, imports from the completion files of fish, or reads from the
//! output of `PROGRAM --help`:
//!
//! ```text
//! complete git words: "status commit checkout"
//! complete git for: checkout args: git-branches
//! complete git flag: "--version" description: "Print the version"
//! complete ssh args: ssh-hosts
//! complete import "/usr/share/fish/completions/git.fish"
//! complete learn rg
//! ```
//!
//! A rule belongs to a program and says what may stand in a place of its
//! command line: a flag, a fixed word, or a [`Source`] of words that is read
//! when the completion runs. A rule with `for: SUB` applies after the first
//! argument that is not a flag equals `SUB`; a rule of fixed words without
//! `for:` applies to the first argument that is not a flag, the place of the
//! subcommand.
//!
//! Without a rule for a program, the completion of an argument that is not a
//! flag offers the files of the directory. Inside a quoted text of a program
//! of the language the completion offers files as well. A word that starts
//! with `$` completes to the names of the variables of the environment.
//!
//! The shell runs `PROGRAM --help` only when the word to complete is a flag,
//! the program has no rule, the program is a file of a directory of `PATH`
//! (never a name with a directory), and `complete learn off` has not been
//! given. The program runs without a terminal and without input, for at most
//! two seconds, and at most 256 KiB of its output is read.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::prompt;

/// Longest time that `PROGRAM --help` may run.
const HELP_TIMEOUT: Duration = Duration::from_secs(2);

/// Largest number of bytes read from the output of `PROGRAM --help`.
const HELP_LIMIT: u64 = 256 * 1024;

/// Largest number of candidates that a source gives.
const SOURCE_LIMIT: usize = 500;

/// Deepest directory level that the names of git references are read from.
const REF_DEPTH: usize = 8;

/// Where a place of a command line takes its words from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The files and directories of a directory.
    Files,
    /// The directories of a directory.
    Directories,
    /// The programs in the directories of `PATH`.
    Commands,
    /// The local branches of the git repository that holds the base directory.
    GitBranches,
    /// The tags of that repository.
    GitTags,
    /// The remotes of that repository.
    GitRemotes,
    /// The host names of `~/.ssh/config` and `~/.ssh/known_hosts`.
    SshHosts,
    /// The names of the variables of the environment.
    Variables,
    /// Fixed words.
    Words(Vec<String>),
}

impl Source {
    /// Reads the name of a source: `files`, `directories`, `commands`,
    /// `git-branches`, `git-tags`, `git-remotes`, `ssh-hosts` or `variables`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "files" => Self::Files,
            "directories" => Self::Directories,
            "commands" => Self::Commands,
            "git-branches" => Self::GitBranches,
            "git-tags" => Self::GitTags,
            "git-remotes" => Self::GitRemotes,
            "ssh-hosts" => Self::SshHosts,
            "variables" => Self::Variables,
            _ => return None,
        })
    }

    /// The name of the source; `None` for fixed words.
    #[must_use]
    pub fn name(&self) -> Option<&'static str> {
        match self {
            Self::Files => Some("files"),
            Self::Directories => Some("directories"),
            Self::Commands => Some("commands"),
            Self::GitBranches => Some("git-branches"),
            Self::GitTags => Some("git-tags"),
            Self::GitRemotes => Some("git-remotes"),
            Self::SshHosts => Some("ssh-hosts"),
            Self::Variables => Some("variables"),
            Self::Words(_) => None,
        }
    }
}

/// What a rule offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A flag such as `-v` or `--version`.
    Flag(String),
    /// Words from a source.
    Source(Source),
}

/// A rule of the completion of one program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The name of the program, without its directory.
    pub program: String,
    /// The rule applies after the first argument that is not a flag equals
    /// this subcommand.
    pub subcommand: Option<String>,
    /// The rule applies only while no argument that is not a flag has been
    /// written: the place of the subcommand.
    pub first_only: bool,
    /// What the rule offers.
    pub kind: Kind,
    /// A short description shown beside the candidate.
    pub description: Option<String>,
}

/// A word offered by the completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The text that replaces the word under the cursor.
    pub value: String,
    /// A short description, when the rule has one.
    pub description: Option<String>,
}

/// The things the completion reads: the base directory, the home directory,
/// the directories of `PATH` and the names of the variables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Surroundings {
    /// The base directory of the session; relative paths are read from it.
    pub base: Option<PathBuf>,
    /// The home directory of the account.
    pub home: Option<PathBuf>,
    /// The directories of `PATH`.
    pub path: Vec<PathBuf>,
    /// The names of the variables of the environment.
    pub variables: Vec<String>,
}

impl Surroundings {
    /// Reads the surroundings from the environment of the process, with
    /// `base` as the base directory.
    #[must_use]
    pub fn from_process(base: Option<PathBuf>) -> Self {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        let path = std::env::var_os("PATH")
            .map(|value| std::env::split_paths(&value).collect())
            .unwrap_or_default();
        let mut variables: Vec<String> = std::env::vars_os()
            .filter_map(|(name, _)| name.into_string().ok())
            .collect();
        variables.sort();
        Self {
            base,
            home,
            path,
            variables,
        }
    }
}

/// A place from which the output of `PROGRAM --help` is read.
pub trait HelpSource {
    /// The text that `program --help` writes, or `None` when the program is
    /// not found or writes nothing.
    fn help(&self, program: &str) -> Option<String>;
}

/// The help of programs that are files of the directories of `PATH`.
#[derive(Debug, Clone, Default)]
pub struct ProcessHelp {
    /// The directories that are searched, in order.
    pub search: Vec<PathBuf>,
}

impl HelpSource for ProcessHelp {
    /// Returns the help text of the program.
    fn help(&self, program: &str) -> Option<String> {
        if program.is_empty() || program.contains(['/', '\\']) {
            return None;
        }
        let executable = self.search.iter().find_map(|directory| {
            let plain = directory.join(program);
            let with_extension = directory.join(format!("{program}.exe"));
            [plain, with_extension]
                .into_iter()
                .find(|candidate| candidate.is_file())
        })?;
        let mut child = Command::new(executable)
            .arg("--help")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take()?;
        let stderr = child.stderr.take()?;
        let out_reader = std::thread::spawn(move || read_limited(stdout));
        let err_reader = std::thread::spawn(move || read_limited(stderr));
        let deadline = Instant::now() + HELP_TIMEOUT;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    child.kill().ok();
                    child.wait().ok();
                    break;
                }
            }
        }
        let out = out_reader.join().ok()?;
        let err = err_reader.join().ok()?;
        let text = if out.trim().is_empty() { err } else { out };
        (!text.trim().is_empty()).then_some(text)
    }
}

/// Reads the source within the size limit.
fn read_limited(mut source: impl Read) -> String {
    let mut buffer = Vec::new();
    source
        .by_ref()
        .take(HELP_LIMIT)
        .read_to_end(&mut buffer)
        .ok();
    String::from_utf8_lossy(&buffer).into_owned()
}

/// The rules of the completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Specs {
    rules: Vec<Rule>,
    learned: BTreeSet<String>,
    learning: bool,
}

impl Default for Specs {
    /// Creates the empty set of completion rules.
    fn default() -> Self {
        Self {
            rules: Vec::new(),
            learned: BTreeSet::new(),
            learning: true,
        }
    }
}

impl Specs {
    /// Creates an empty set of rules; reading `--help` is allowed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a rule.
    pub fn add(&mut self, rule: Rule) {
        if !self.rules.contains(&rule) {
            self.rules.push(rule);
        }
    }

    /// Adds rules; returns how many were new.
    pub fn add_all(&mut self, rules: Vec<Rule>) -> usize {
        let before = self.rules.len();
        for rule in rules {
            self.add(rule);
        }
        self.rules.len() - before
    }

    /// Removes the rules of a program and forgets that it was learned;
    /// returns how many rules were removed.
    pub fn remove_program(&mut self, program: &str) -> usize {
        let before = self.rules.len();
        self.rules.retain(|rule| rule.program != program);
        self.learned.remove(program);
        before - self.rules.len()
    }

    /// Whether the program has a rule.
    #[must_use]
    pub fn has_program(&self, program: &str) -> bool {
        self.rules.iter().any(|rule| rule.program == program)
    }

    /// Allows or forbids running `PROGRAM --help` to learn flags.
    pub fn set_learning(&mut self, allowed: bool) {
        self.learning = allowed;
    }

    /// Whether running `PROGRAM --help` to learn flags is allowed.
    #[must_use]
    pub fn learning(&self) -> bool {
        self.learning
    }

    /// The number of rules.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether there is no rule.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// One line for each program that has rules: its name and the number of
    /// its rules.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for rule in &self.rules {
            *counts.entry(rule.program.as_str()).or_default() += 1;
        }
        counts
            .iter()
            .map(|(program, count)| format!("{program}  {count} rules"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The rules of a program as the declarations that read them back, one
    /// per line.
    #[must_use]
    pub fn listing_for(&self, program: &str) -> String {
        self.rules
            .iter()
            .filter(|rule| rule.program == program)
            .map(declaration)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Adds the flags that the text of `PROGRAM --help` shows to the rules of
    /// the program and marks the program as learned; returns the number of
    /// rules added.
    pub fn learn_from_text(&mut self, program: &str, text: &str) -> usize {
        self.learned.insert(program.to_owned());
        let rules = flags_from_help(text)
            .into_iter()
            .map(|(flag, description)| Rule {
                program: program.to_owned(),
                subcommand: None,
                first_only: false,
                kind: Kind::Flag(flag),
                description,
            })
            .collect();
        self.add_all(rules)
    }

    /// Runs `PROGRAM --help` through `help` and learns the flags; returns the
    /// number of rules added.
    pub fn learn(&mut self, program: &str, help: &dyn HelpSource) -> usize {
        match help.help(program) {
            Some(text) => self.learn_from_text(program, &text),
            None => {
                self.learned.insert(program.to_owned());
                0
            }
        }
    }

    /// Returns whether the completions of the program should be learned.
    fn should_learn(&self, program: &str) -> bool {
        self.learning && !self.has_program(program) && !self.learned.contains(program)
    }
}

/// The declaration of a rule, written as the word `complete` reads it.
#[must_use]
pub fn declaration(rule: &Rule) -> String {
    let mut line = format!("complete {}", rule.program);
    if let Some(subcommand) = &rule.subcommand {
        line.push_str(&format!(" for: {subcommand}"));
    }
    match &rule.kind {
        Kind::Flag(flag) => line.push_str(&format!(" flag: {}", super::scan::quote(flag))),
        Kind::Source(Source::Words(words)) => {
            line.push_str(&format!(" words: {}", super::scan::quote(&words.join(" "))));
        }
        Kind::Source(source) => {
            if let Some(name) = source.name() {
                line.push_str(&format!(" args: {name}"));
            }
        }
    }
    if let Some(description) = &rule.description {
        line.push_str(&format!(
            " description: {}",
            super::scan::quote(description)
        ));
    }
    line
}

/// The completion state that the session and the line editor share.
#[derive(Debug, Clone, Default)]
pub struct Shared {
    /// The rules.
    pub specs: Arc<Mutex<Specs>>,
    base: Arc<Mutex<Option<PathBuf>>>,
}

impl Shared {
    /// Creates an empty state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Tells the completion the base directory of the session.
    pub fn set_base(&self, base: Option<PathBuf>) {
        *self.base.lock().unwrap_or_else(PoisonError::into_inner) = base;
    }

    /// The base directory of the session.
    #[must_use]
    pub fn base(&self) -> Option<PathBuf> {
        self.base
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The name of a program without its directory and, on Windows, without its
/// extension `.exe`.
#[must_use]
pub fn program_name(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.strip_suffix(".exe").unwrap_or(name)
}

/// Filters the candidates by the current text and sorts them.
fn finish(mut found: Vec<Candidate>, current: &str) -> Vec<Candidate> {
    found.retain(|candidate| candidate.value.starts_with(current));
    found.sort_by(|left, right| left.value.cmp(&right.value));
    found.dedup_by(|later, earlier| later.value == earlier.value);
    found
}

/// Builds plain candidates from the values.
fn plain(values: impl IntoIterator<Item = String>) -> Vec<Candidate> {
    values
        .into_iter()
        .map(|value| Candidate {
            value,
            description: None,
        })
        .collect()
}

/// Whether `rule` applies at a place where `positionals` arguments that are
/// not flags are written, the first of them being `first`.
fn applies(rule: &Rule, first: Option<&str>, positionals: usize) -> bool {
    if rule.first_only && positionals > 0 {
        return false;
    }
    match &rule.subcommand {
        Some(subcommand) => first == Some(subcommand.as_str()),
        None => true,
    }
}

/// What a rule offers for the word `current`: its flag when the word is a
/// flag, the words of its source when it is not. The flag `true` marks the
/// words of a source. `None` when the rule has nothing for this kind of word.
fn offered(rule: &Rule, current: &str, around: &Surroundings) -> Option<(Vec<Candidate>, bool)> {
    let flag_word = current.starts_with('-');
    match &rule.kind {
        Kind::Flag(flag) if flag_word => Some((
            vec![Candidate {
                value: flag.clone(),
                description: rule.description.clone(),
            }],
            false,
        )),
        Kind::Source(source) if !flag_word => {
            let mut found = from_source(source, current, around);
            for candidate in &mut found {
                if candidate.description.is_none() {
                    candidate.description.clone_from(&rule.description);
                }
            }
            Some((found, true))
        }
        _ => None,
    }
}

/// The candidates for the word `current` of the command line `words` (the
/// program first, the words before `current` after it).
///
/// `help` is used when `current` is a flag of a program without rules.
pub fn candidates(
    specs: &mut Specs,
    words: &[String],
    current: &str,
    around: &Surroundings,
    help: Option<&dyn HelpSource>,
) -> Vec<Candidate> {
    if current.starts_with('$') {
        let names = around
            .variables
            .iter()
            .map(|name| format!("${name}"))
            .collect::<Vec<_>>();
        return finish(plain(names), current);
    }
    let Some(program_word) = words.first() else {
        return Vec::new();
    };
    let program = program_name(program_word).to_owned();
    if current.starts_with('-')
        && specs.should_learn(&program)
        && let Some(help) = help
    {
        specs.learn(&program, help);
    }
    let positionals: Vec<&str> = words
        .iter()
        .skip(1)
        .map(String::as_str)
        .filter(|word| !word.starts_with('-'))
        .collect();
    let first = positionals.first().copied();
    let mut found = Vec::new();
    let mut offers_source = false;
    let applicable = specs
        .rules
        .iter()
        .filter(|rule| rule.program == program && applies(rule, first, positionals.len()));
    for rule in applicable {
        if let Some((candidates, is_source)) = offered(rule, current, around) {
            offers_source |= is_source;
            found.extend(candidates);
        }
    }
    if !current.starts_with('-') && !offers_source {
        found.extend(files(current, false, around));
    }
    finish(found, current)
}

/// The candidates of one source for the word `current`.
#[must_use]
pub fn from_source(source: &Source, current: &str, around: &Surroundings) -> Vec<Candidate> {
    match source {
        Source::Files => files(current, false, around),
        Source::Directories => files(current, true, around),
        Source::Commands => plain(commands(&around.path)),
        Source::GitBranches => plain(git_refs(around, "refs/heads")),
        Source::GitTags => plain(git_refs(around, "refs/tags")),
        Source::GitRemotes => plain(git_remotes(around)),
        Source::SshHosts => plain(ssh_hosts(around)),
        Source::Variables => plain(around.variables.clone()),
        Source::Words(words) => plain(words.clone()),
    }
}

/// The words of `sources` that start with `prefix`, sorted: what
/// `complete list` writes.
#[must_use]
pub fn list(sources: &[Source], prefix: &str, around: &Surroundings) -> Vec<Candidate> {
    let found = sources
        .iter()
        .flat_map(|source| from_source(source, prefix, around))
        .collect();
    finish(found, prefix)
}

/// Resolves the directory part of a path that is being typed.
fn directory_of(text: &str, around: &Surroundings) -> PathBuf {
    if text.is_empty() {
        return around.base.clone().unwrap_or_else(|| PathBuf::from("."));
    }
    if let Some(tail) = text.strip_prefix('~')
        && let Some(home) = &around.home
    {
        return home.join(tail.trim_start_matches(['/', '\\']));
    }
    let path = Path::new(text);
    match (&around.base, path.is_relative()) {
        (Some(base), true) => base.join(path),
        _ => path.to_path_buf(),
    }
}

/// The files and directories that complete the path `current`. A directory
/// ends with `/`. The names that start with a dot are offered only for a
/// prefix that starts with a dot.
#[must_use]
pub fn files(current: &str, directories_only: bool, around: &Surroundings) -> Vec<Candidate> {
    let (directory_text, prefix) = match current.rfind(['/', '\\']) {
        Some(index) => (&current[..=index], &current[index + 1..]),
        None => ("", current),
    };
    let Ok(entries) = std::fs::read_dir(directory_of(directory_text, around)) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(prefix) || (name.starts_with('.') && !prefix.starts_with('.')) {
            continue;
        }
        let is_directory = entry.path().is_dir();
        if directories_only && !is_directory {
            continue;
        }
        let suffix = if is_directory { "/" } else { "" };
        found.push(format!("{directory_text}{name}{suffix}"));
        if found.len() >= SOURCE_LIMIT {
            break;
        }
    }
    plain(found)
}

/// The programs in the directories of `PATH`.
fn commands(path: &[PathBuf]) -> Vec<String> {
    let mut names = BTreeSet::new();
    for directory in path {
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            if is_executable(&entry.path()) {
                names.insert(entry.file_name().to_string_lossy().into_owned());
            }
            if names.len() >= SOURCE_LIMIT * 8 {
                break;
            }
        }
    }
    names.into_iter().collect()
}

/// Returns whether the file is executable.
#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// Returns whether the path is a file.
#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// The common directory of a git directory: the one that holds the
/// references and the configuration, which differs for a linked worktree.
fn common_dir(git_dir: &Path) -> PathBuf {
    match std::fs::read_to_string(git_dir.join("commondir")) {
        Ok(text) => {
            let relative = PathBuf::from(text.trim());
            if relative.is_absolute() {
                relative
            } else {
                git_dir.join(relative)
            }
        }
        Err(_) => git_dir.to_path_buf(),
    }
}

/// The names of the references below `prefix` (`refs/heads`, `refs/tags`) of
/// the repository that holds the base directory.
fn git_refs(around: &Surroundings, prefix: &str) -> Vec<String> {
    let Some(git_dir) = around.base.as_deref().and_then(prompt::git_dir) else {
        return Vec::new();
    };
    let common = common_dir(&git_dir);
    let mut names = BTreeSet::new();
    walk_refs(&common.join(prefix), "", 0, &mut names);
    if let Ok(packed) = std::fs::read_to_string(common.join("packed-refs")) {
        for line in packed.lines() {
            let Some((_, name)) = line.split_once(' ') else {
                continue;
            };
            if let Some(short) = name
                .strip_prefix(prefix)
                .and_then(|tail| tail.strip_prefix('/'))
            {
                names.insert(short.to_owned());
            }
        }
    }
    names.into_iter().take(SOURCE_LIMIT * 4).collect()
}

/// Collects the names of the references below the directory.
fn walk_refs(directory: &Path, prefix: &str, depth: usize, names: &mut BTreeSet<String>) {
    if depth > REF_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let full = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if entry.path().is_dir() {
            walk_refs(&entry.path(), &full, depth + 1, names);
        } else if !full.ends_with(".lock") {
            names.insert(full);
        }
    }
}

/// The remotes of the repository that holds the base directory, from its
/// configuration.
fn git_remotes(around: &Surroundings) -> Vec<String> {
    let Some(git_dir) = around.base.as_deref().and_then(prompt::git_dir) else {
        return Vec::new();
    };
    let Ok(config) = std::fs::read_to_string(common_dir(&git_dir).join("config")) else {
        return Vec::new();
    };
    let mut names = BTreeSet::new();
    for line in config.lines() {
        let line = line.trim();
        if let Some(name) = line
            .strip_prefix("[remote \"")
            .and_then(|tail| tail.strip_suffix("\"]"))
        {
            names.insert(name.to_owned());
        }
    }
    names.into_iter().collect()
}

/// The host names that `ssh` knows: the `Host` lines of `~/.ssh/config`
/// without patterns and the first field of `~/.ssh/known_hosts` without
/// hashed entries.
fn ssh_hosts(around: &Surroundings) -> Vec<String> {
    let Some(home) = &around.home else {
        return Vec::new();
    };
    let mut hosts = BTreeSet::new();
    if let Ok(config) = std::fs::read_to_string(home.join(".ssh").join("config")) {
        for line in config.lines() {
            let mut words = line.split_whitespace();
            if words
                .next()
                .is_some_and(|word| word.eq_ignore_ascii_case("host"))
            {
                for host in words {
                    if !host.contains(['*', '?', '!']) {
                        hosts.insert(host.to_owned());
                    }
                }
            }
        }
    }
    if let Ok(known) = std::fs::read_to_string(home.join(".ssh").join("known_hosts")) {
        for line in known.lines() {
            let Some(field) = line.split_whitespace().next() else {
                continue;
            };
            if field.starts_with(['|', '#', '@']) {
                continue;
            }
            for entry in field.split(',') {
                let host = entry
                    .strip_prefix('[')
                    .and_then(|tail| tail.split_once(']'))
                    .map_or(entry, |(host, _)| host);
                if !host.is_empty() && !host.contains(['*', '?', '!']) {
                    hosts.insert(host.to_owned());
                }
            }
        }
    }
    hosts.into_iter().collect()
}

/// The flags that the text of `--help` shows, with the description that
/// follows two or more spaces. A flag is `-x` or `--long`; a value written
/// after `=`, in brackets or in angle brackets is not part of it.
#[must_use]
pub fn flags_from_help(text: &str) -> Vec<(String, Option<String>)> {
    let mut flags = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('-') {
            continue;
        }
        let (options, description) = match trimmed.find("  ") {
            Some(index) => (&trimmed[..index], Some(trimmed[index..].trim().to_owned())),
            None => (trimmed, None),
        };
        let description = description.filter(|text| !text.is_empty());
        for token in options.split([' ', ',']) {
            let name = token.split(['=', '[', '<']).next().unwrap_or_default();
            if is_flag(name) {
                flags.push((name.to_owned(), description.clone()));
            }
        }
    }
    flags
}

/// Returns whether the text is a flag.
fn is_flag(text: &str) -> bool {
    let body = text.strip_prefix("--").or_else(|| {
        text.strip_prefix('-')
            .filter(|rest| rest.chars().count() == 1)
    });
    body.is_some_and(|body| {
        body.chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphanumeric())
            && body
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Splits the text into words.
    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// Returns the values of the candidates.
    fn values(found: &[Candidate]) -> Vec<&str> {
        found
            .iter()
            .map(|candidate| candidate.value.as_str())
            .collect()
    }

    /// Builds the rule of the program.
    fn rule(program: &str, subcommand: Option<&str>, first_only: bool, kind: Kind) -> Rule {
        Rule {
            program: program.to_owned(),
            subcommand: subcommand.map(str::to_owned),
            first_only,
            kind,
            description: None,
        }
    }

    /// Builds the rule that offers the listed words.
    fn words_rule(program: &str, subcommand: Option<&str>, first_only: bool, list: &str) -> Rule {
        rule(
            program,
            subcommand,
            first_only,
            Kind::Source(Source::Words(words(list))),
        )
    }

    /// Covers the case: subcommand words apply only in the first place.
    #[test]
    fn subcommand_words_apply_only_in_the_first_place() {
        let mut specs = Specs::new();
        specs.add(words_rule("git", None, true, "status stash checkout"));
        let around = Surroundings::default();
        let found = candidates(&mut specs, &words("git"), "st", &around, None);
        assert_eq!(values(&found), ["stash", "status"]);
        let later = candidates(&mut specs, &words("git status"), "st", &around, None);
        assert!(!values(&later).contains(&"status"));
    }

    /// Covers the case: a scoped rule applies after its subcommand.
    #[test]
    fn a_scoped_rule_applies_after_its_subcommand() {
        let mut specs = Specs::new();
        specs.add(words_rule("git", Some("checkout"), false, "main dev"));
        specs.add(rule(
            "git",
            Some("checkout"),
            false,
            Kind::Flag("--detach".to_owned()),
        ));
        specs.add(rule("git", None, false, Kind::Flag("--version".to_owned())));
        let around = Surroundings::default();
        let after = candidates(&mut specs, &words("git checkout"), "", &around, None);
        assert!(values(&after).starts_with(&["dev", "main"]));
        let flags = candidates(&mut specs, &words("git checkout"), "--", &around, None);
        assert_eq!(values(&flags), ["--detach", "--version"]);
        let other = candidates(&mut specs, &words("git status"), "--", &around, None);
        assert_eq!(values(&other), ["--version"]);
    }

    /// Covers the case: descriptions come with the candidates.
    #[test]
    fn descriptions_come_with_the_candidates() {
        let mut specs = Specs::new();
        let mut flag = rule("tool", None, false, Kind::Flag("--all".to_owned()));
        flag.description = Some("Everything".to_owned());
        specs.add(flag);
        let found = candidates(
            &mut specs,
            &words("tool"),
            "--a",
            &Surroundings::default(),
            None,
        );
        assert_eq!(found[0].description.as_deref(), Some("Everything"));
    }

    /// Covers the case: files are offered when a program has no source.
    #[test]
    fn files_are_offered_when_a_program_has_no_source() {
        let work = tempfile::tempdir().unwrap();
        std::fs::create_dir(work.path().join("docs")).unwrap();
        std::fs::write(work.path().join("data.txt"), "x").unwrap();
        std::fs::write(work.path().join(".hidden"), "x").unwrap();
        let around = Surroundings {
            base: Some(work.path().to_path_buf()),
            ..Surroundings::default()
        };
        let mut specs = Specs::new();
        let found = candidates(&mut specs, &words("cat"), "d", &around, None);
        assert_eq!(values(&found), ["data.txt", "docs/"]);
        let hidden = candidates(&mut specs, &words("cat"), ".", &around, None);
        assert_eq!(values(&hidden), [".hidden"]);
        let nested = files("docs/", false, &around);
        assert!(nested.is_empty());
        let only_directories = from_source(&Source::Directories, "", &around);
        assert_eq!(values(&only_directories), ["docs/"]);
    }

    /// Covers the case: the home directory and variables are read.
    #[test]
    fn the_home_directory_and_variables_are_read() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("notes.md"), "x").unwrap();
        let around = Surroundings {
            home: Some(home.path().to_path_buf()),
            variables: vec!["HOME".to_owned(), "PATH".to_owned()],
            ..Surroundings::default()
        };
        let mut specs = Specs::new();
        let found = candidates(&mut specs, &words("cat"), "~/n", &around, None);
        assert_eq!(values(&found), ["~/notes.md"]);
        let variables = candidates(&mut specs, &words("echo"), "$P", &around, None);
        assert_eq!(values(&variables), ["$PATH"]);
    }

    /// Covers the case: git branches tags and remotes come from the repository.
    #[test]
    fn git_branches_tags_and_remotes_come_from_the_repository() {
        let work = tempfile::tempdir().unwrap();
        let git = work.path().join(".git");
        std::fs::create_dir_all(git.join("refs/heads/feat")).unwrap();
        std::fs::create_dir_all(git.join("refs/tags")).unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(git.join("refs/heads/main"), "0\n").unwrap();
        std::fs::write(git.join("refs/heads/feat/x"), "0\n").unwrap();
        std::fs::write(git.join("refs/tags/v1"), "0\n").unwrap();
        std::fs::write(
            git.join("packed-refs"),
            "# pack\n0 refs/heads/old\n0 refs/tags/v0\n",
        )
        .unwrap();
        std::fs::write(
            git.join("config"),
            "[core]\n[remote \"origin\"]\n\turl = x\n",
        )
        .unwrap();
        let inside = work.path().join("src");
        std::fs::create_dir(&inside).unwrap();
        let around = Surroundings {
            base: Some(inside),
            ..Surroundings::default()
        };
        assert_eq!(
            values(&from_source(&Source::GitBranches, "", &around)),
            ["feat/x", "main", "old"]
        );
        assert_eq!(
            values(&from_source(&Source::GitTags, "v", &around)),
            ["v0", "v1"]
        );
        assert_eq!(
            values(&from_source(&Source::GitRemotes, "", &around)),
            ["origin"]
        );
        assert!(from_source(&Source::GitBranches, "", &Surroundings::default()).is_empty());
    }

    /// Covers the case: ssh hosts come from the config and the known hosts.
    #[test]
    fn ssh_hosts_come_from_the_config_and_the_known_hosts() {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        std::fs::write(
            ssh.join("config"),
            "Host web db *.internal !skip\n  User x\nhost  cache\n",
        )
        .unwrap();
        std::fs::write(
            ssh.join("known_hosts"),
            "|1|hash|salt ssh-ed25519 AAAA\nbuild,192.0.2.5 ssh-ed25519 AAAA\n[edge]:2222 ssh-rsa AAAA\n",
        )
        .unwrap();
        let around = Surroundings {
            home: Some(home.path().to_path_buf()),
            ..Surroundings::default()
        };
        assert_eq!(
            ssh_hosts(&around),
            ["192.0.2.5", "build", "cache", "db", "edge", "web"]
        );
    }

    /// Covers the case: flags are read from help text.
    #[test]
    fn flags_are_read_from_help_text() {
        let text = "Usage: tool [OPTIONS]\n\nOptions:\n  -a, --all            Show everything\n  -n, --lines=NUM      Number of lines\n      --color[=WHEN]   Colour\n  -V\n  --no-heading  Hide it\n  not an option\n  -long\n";
        let flags = flags_from_help(text);
        let names: Vec<&str> = flags.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "-a",
                "--all",
                "-n",
                "--lines",
                "--color",
                "-V",
                "--no-heading"
            ]
        );
        assert_eq!(flags[0].1.as_deref(), Some("Show everything"));
        assert_eq!(flags[5].1, None);
    }

    struct Fixed {
        text: Option<String>,
        asked: Cell<u32>,
    }

    impl HelpSource for Fixed {
        /// Counts the request for help and returns none.
        fn help(&self, _program: &str) -> Option<String> {
            self.asked.set(self.asked.get() + 1);
            self.text.clone()
        }
    }

    /// Covers the case: a program without rules learns its flags once.
    #[test]
    fn a_program_without_rules_learns_its_flags_once() {
        let help = Fixed {
            text: Some("  -q, --quiet   Be quiet\n".to_owned()),
            asked: Cell::new(0),
        };
        let mut specs = Specs::new();
        let around = Surroundings::default();
        let found = candidates(&mut specs, &words("tool"), "--q", &around, Some(&help));
        assert_eq!(values(&found), ["--quiet"]);
        let again = candidates(&mut specs, &words("tool"), "-", &around, Some(&help));
        assert_eq!(values(&again), ["--quiet", "-q"]);
        assert_eq!(help.asked.get(), 1);
        let silent = Fixed {
            text: None,
            asked: Cell::new(0),
        };
        let _ = candidates(&mut specs, &words("other"), "-", &around, Some(&silent));
        let _ = candidates(&mut specs, &words("other"), "-", &around, Some(&silent));
        assert_eq!(silent.asked.get(), 1);
    }

    /// Covers the case: learning can be forbidden and a word is not a flag.
    #[test]
    fn learning_can_be_forbidden_and_a_word_is_not_a_flag() {
        let help = Fixed {
            text: Some("  --x  y\n".to_owned()),
            asked: Cell::new(0),
        };
        let mut specs = Specs::new();
        specs.set_learning(false);
        let around = Surroundings::default();
        assert!(candidates(&mut specs, &words("tool"), "--", &around, Some(&help)).is_empty());
        specs.set_learning(true);
        let _ = candidates(&mut specs, &words("tool"), "x", &around, Some(&help));
        assert_eq!(help.asked.get(), 0);
    }

    /// Covers the case: rules are listed as declarations and removed.
    #[test]
    fn rules_are_listed_as_declarations_and_removed() {
        let mut specs = Specs::new();
        let mut flag = rule(
            "git",
            Some("log"),
            false,
            Kind::Flag("--oneline".to_owned()),
        );
        flag.description = Some("One line".to_owned());
        specs.add(flag.clone());
        specs.add(flag);
        specs.add(words_rule("git", None, true, "status stash"));
        specs.add(rule("ssh", None, false, Kind::Source(Source::SshHosts)));
        assert_eq!(specs.len(), 3);
        assert_eq!(specs.summary(), "git  2 rules\nssh  1 rules");
        assert_eq!(
            specs.listing_for("git"),
            "complete git for: log flag: \"--oneline\" description: \"One line\"\ncomplete git words: \"status stash\""
        );
        assert_eq!(specs.listing_for("ssh"), "complete ssh args: ssh-hosts");
        assert_eq!(specs.remove_program("git"), 2);
        assert!(!specs.has_program("git"));
    }

    /// Covers the case: source names round trip.
    #[test]
    fn source_names_round_trip() {
        for name in [
            "files",
            "directories",
            "commands",
            "git-branches",
            "git-tags",
            "git-remotes",
            "ssh-hosts",
            "variables",
        ] {
            assert_eq!(
                Source::parse(name).and_then(|source| source.name()),
                Some(name)
            );
        }
        assert_eq!(Source::parse("nothing"), None);
    }

    /// Covers the case: the name of a program has no directory.
    #[test]
    fn the_name_of_a_program_has_no_directory() {
        assert_eq!(program_name("/usr/bin/git"), "git");
        assert_eq!(program_name("C:\\tools\\rg.exe"), "rg");
        assert_eq!(program_name("git"), "git");
    }

    /// Covers the case: help is read from a program of the search path only.
    #[cfg(unix)]
    #[test]
    fn help_is_read_from_a_program_of_the_search_path_only() {
        use std::os::unix::fs::PermissionsExt;

        let bin = tempfile::tempdir().unwrap();
        let helper = bin.path().join("helper");
        std::fs::write(&helper, "#!/bin/sh\nprintf '%s\\n' \"$*\"\n").unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let source = ProcessHelp {
            search: vec![bin.path().to_path_buf()],
        };
        // A closure keeps the program names out of the scan of help topics.
        let help_of = |program: &str| source.help(program);
        let text = help_of("helper").unwrap();
        assert!(text.contains("--help"));
        assert_eq!(help_of("missing"), None);
        assert_eq!(help_of("/bin/ls"), None);
        assert_eq!(help_of(""), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
