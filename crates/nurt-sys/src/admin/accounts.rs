// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::accounts
// Responsibility:   `accounts.create`, `accounts.modify`, `accounts.remove` and `accounts.password`.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `accounts.create`, `accounts.modify`, `accounts.remove` and
//! `accounts.password`.
//!
//! | System | Read | Change |
//! |---|---|---|
//! | Linux | `getent passwd`, `id`, `passwd -S` | `useradd`, `usermod`, `userdel`, `chpasswd` |
//! | macOS | `dscl`, `id` | `sysadminctl`, `dseditgroup`, `pwpolicy`, `dscl` |
//! | Windows | `NetUserGetInfo`, `NetUserGetLocalGroups`; `net user` as the fallback | `net user`, `net localgroup`, `NetUserSetInfo` |
//!
//! `net user` prints its labels in the display language of the system. The
//! fields of an account are therefore read through the network management
//! interface of Windows, whose answer is the same in every display language;
//! the listing of `net user` is the fallback, and a listing that is not in
//! English then only proves that the account exists. A password is set through
//! `NetUserSetInfo`, so that it does not appear on a command line.
//!
//! The home directory of a removed account is not deleted by the system
//! program: it is removed through the log, so that `undo` restores it.
//!
//! The state of a created account is read from the system after the programs
//! ran, so the log records the values that the system chose and whether the
//! creation made the home directory. The undo of the creation removes the
//! home directory only when the creation made it.

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::FileOp;
use nurt_contracts::stage::BoundArgs;
use serde::{Deserialize, Serialize};

use super::native::{NativeOp, Secret};
use super::sys::{Call, PathKind, Sys, attempt};
use super::{Plan, StateChange, args};

/// State of an account as recorded in the log.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct AccountState {
    /// Numeric identifier; absent on Windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<u32>,
    /// Login shell; absent on Windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// Home directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// Groups other than the primary one.
    #[serde(default)]
    pub groups: Vec<String>,
    /// Comment or full name.
    #[serde(default)]
    pub comment: String,
    /// The account is locked.
    #[serde(default)]
    pub locked: bool,
    /// The creation of the account made its home directory, so the undo of
    /// the creation removes the directory with the account.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub home_made: bool,
}

impl AccountState {
    /// The JSON document kept as `before` or `after`.
    pub(crate) fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The state from its JSON document.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}

/// The area of the target of the change of an account, with its separator.
const TARGET_AREA: &str = "account:";

/// The directory of the home directories of macOS.
const HOMES_MACOS: &str = "/Users";

/// The key of the directory of the home directories in the output of
/// `useradd -D`.
const USERADD_HOME_KEY: &str = "HOME=";

/// Target of the change of an account.
pub(crate) fn target(name: &str) -> String {
    format!("{TARGET_AREA}{name}")
}

/// Plans the administration of an account.
pub(crate) fn plan(sys: &dyn Sys, args: &BoundArgs) -> Result<Plan> {
    let name = args::required(args, "name")?;
    args::name("account name", &name, sys.os() == Os::Windows)?;
    match args.command() {
        "accounts.create" => create(sys, args, &name),
        "accounts.modify" => modify(sys, args, &name),
        "accounts.remove" => remove(sys, args, &name),
        _ => password(sys, args, &name),
    }
}

/// Reads the text arguments of the account.
fn texts(args: &BoundArgs) -> Result<(Option<String>, Option<String>, Option<String>)> {
    let shell = args::text(args, "shell")?;
    let home = args::text(args, "home")?;
    let comment = args::text(args, "comment")?;
    if let Some(shell) = &shell {
        args::operand("shell", shell)?;
    }
    if let Some(home) = &home {
        args::operand("home directory", home)?;
    }
    if let Some(comment) = &comment
        && (comment.chars().any(char::is_control) || comment.contains(':'))
    {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "`comment` must not hold a control character or `:`",
        ));
    }
    Ok((shell, home, comment))
}

/// Reads the list of groups from the arguments.
fn groups_arg(args: &BoundArgs) -> Result<Option<Vec<String>>> {
    let groups = args::list(args, "groups")?;
    if let Some(groups) = &groups {
        for group in groups {
            args::name("group name", group, true)?;
        }
    }
    Ok(groups)
}

/// The values of an account to create.
struct Wanted<'a> {
    name: &'a str,
    uid: Option<i64>,
    shell: Option<&'a str>,
    home: Option<&'a str>,
    comment: Option<&'a str>,
    groups: &'a [String],
    system: bool,
    create_home: bool,
}

/// Returns the calls that create an account on Windows.
fn create_windows(w: &Wanted<'_>) -> Vec<Call> {
    let mut call = Call::new("net", ["user", w.name, "/add"]);
    if let Some(comment) = w.comment {
        call.args.push(format!("/fullname:{comment}"));
    }
    if let Some(home) = w.home {
        call.args.push(format!("/homedir:{home}"));
    }
    let mut calls = vec![call];
    for group in w.groups {
        calls.push(Call::new("net", ["localgroup", group, w.name, "/add"]));
    }
    calls
}

/// Returns the calls that create an account on macOS.
fn create_macos(w: &Wanted<'_>) -> Vec<Call> {
    let mut call = Call::new("sysadminctl", ["-addUser", w.name]);
    if let Some(uid) = w.uid {
        call.args.extend(["-UID".to_owned(), uid.to_string()]);
    }
    for (flag, value) in [
        ("-shell", w.shell),
        ("-home", w.home),
        ("-fullName", w.comment),
    ] {
        if let Some(value) = value {
            call.args.extend([flag.to_owned(), value.to_owned()]);
        }
    }
    let mut calls = vec![call];
    for group in w.groups {
        calls.push(Call::new(
            "dseditgroup",
            ["-o", "edit", "-a", w.name, "-t", "user", group],
        ));
    }
    calls
}

/// Returns the calls that create an account on Linux.
fn create_linux(w: &Wanted<'_>) -> Vec<Call> {
    let mut call = Call::new("useradd", Vec::<String>::new());
    if let Some(uid) = w.uid {
        call.args.extend(["-u".to_owned(), uid.to_string()]);
    }
    for (flag, value) in [("-s", w.shell), ("-d", w.home)] {
        if let Some(value) = value {
            call.args.extend([flag.to_owned(), value.to_owned()]);
        }
    }
    call.args.push(
        if w.create_home && !w.system {
            "-m"
        } else {
            "-M"
        }
        .to_owned(),
    );
    if let Some(comment) = w.comment {
        call.args.extend(["-c".to_owned(), comment.to_owned()]);
    }
    if !w.groups.is_empty() {
        call.args.extend(["-G".to_owned(), w.groups.join(",")]);
    }
    if w.system {
        call.args.push("-r".to_owned());
    }
    call.args.push(w.name.to_owned());
    vec![call]
}

/// Plans the creation of the account.
fn create(sys: &dyn Sys, args: &BoundArgs, name: &str) -> Result<Plan> {
    let (shell, home, comment) = texts(args)?;
    let groups = groups_arg(args)?.unwrap_or_default();
    let uid = args::number(args, "uid", i64::from(u32::MAX) - 2)?;
    let system = args::flag(args, "system", false)?;
    let create_home = args::flag(args, "create_home", true)?;
    if read(sys, name)?.is_some() {
        return Err(
            Error::new(ErrorCode::Exists, format!("the account `{name}` exists"))
                .with_fix(format!("accounts.modify name: \"{name}\"")),
        );
    }
    let wanted = Wanted {
        name,
        uid,
        shell: shell.as_deref(),
        home: home.as_deref(),
        comment: comment.as_deref(),
        groups: &groups,
        system,
        create_home,
    };
    let calls = match sys.os() {
        Os::Windows => create_windows(&wanted),
        Os::Macos => create_macos(&wanted),
        _ => create_linux(&wanted),
    };
    let home_absent =
        expected_home(sys, &wanted).filter(|path| sys.path_kind(path) == Some(PathKind::Missing));
    let after = AccountState {
        uid: uid.and_then(|uid| u32::try_from(uid).ok()),
        shell,
        home,
        groups,
        comment: comment.unwrap_or_default(),
        locked: false,
        home_made: false,
    };
    Ok(Plan {
        calls,
        changes: vec![StateChange::new(target(name), None, Some(after.to_text()))],
        home_absent,
        ..Plan::default()
    })
}

/// The path at which the system program makes the home directory of the new
/// account: the given one, otherwise the directory named after the account in
/// the directory of the home directories (`/Users` on macOS, the default of
/// `useradd` on Linux). `None` when the program is not asked for a home
/// directory, when the default of `useradd` cannot be read, and on Windows,
/// which makes the profile at the first logon of the account.
fn expected_home(sys: &dyn Sys, w: &Wanted<'_>) -> Option<String> {
    let homes = match sys.os() {
        Os::Windows => return None,
        Os::Macos => HOMES_MACOS.to_owned(),
        _ if w.create_home && !w.system => match w.home {
            Some(home) => return Some(home.to_owned()),
            None => useradd_homes(sys)?,
        },
        _ => return None,
    };
    Some(
        w.home
            .map_or_else(|| format!("{homes}/{}", w.name), str::to_owned),
    )
}

/// The directory in which `useradd` makes the home directory of a new account,
/// the value `HOME=` of `useradd -D` (read from `/etc/default/useradd` by the
/// program); `None` when the program fails or gives no absolute directory.
fn useradd_homes(sys: &dyn Sys) -> Option<String> {
    let defaults = sys.run(&Call::new("useradd", ["-D"])).ok()?;
    if !defaults.ok() {
        return None;
    }
    defaults
        .stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix(USERADD_HOME_KEY))
        .map(|home| home.trim().trim_end_matches('/').to_owned())
        .filter(|home| home.starts_with('/'))
}

/// The changes of `planned` as the system holds them after its programs ran.
/// The state of a created account is read back, so that the log records the
/// values that the system chose (identifier, shell, home directory, lock) and
/// whether the creation made the home directory. A state that cannot be read
/// stays as planned.
pub(crate) fn observed(sys: &dyn Sys, planned: &Plan) -> Vec<StateChange> {
    planned
        .changes
        .iter()
        .map(|change| {
            created(sys, change, planned.home_absent.as_deref()).unwrap_or_else(|| change.clone())
        })
        .collect()
}

/// The change of a created account with the state read from the system;
/// `None` when `change` is not the creation of an account or the account
/// cannot be read. The creation made the home directory when no entry stood
/// at `home_absent` before and the home directory of the account is a
/// directory at that path now.
fn created(sys: &dyn Sys, change: &StateChange, home_absent: Option<&str>) -> Option<StateChange> {
    let name = change.target.strip_prefix(TARGET_AREA)?;
    if change.before.is_some() || change.after.is_none() {
        return None;
    }
    let mut state = read(sys, name).ok()??;
    let made = home_absent.is_some_and(|path| {
        state.home.as_deref() == Some(path) && sys.path_kind(path) == Some(PathKind::Directory)
    });
    state.home_made = made;
    Some(StateChange::new(
        change.target.clone(),
        None,
        Some(state.to_text()),
    ))
}

/// The fields of an account to change.
struct Change<'a> {
    name: &'a str,
    shell: Option<&'a str>,
    home: Option<&'a str>,
    comment: Option<&'a str>,
    groups: Option<&'a [String]>,
    lock: Option<bool>,
    before: &'a AccountState,
}

/// Returns the calls that modify an account on Windows.
fn modify_windows(c: &Change<'_>) -> Vec<Call> {
    let mut calls = Vec::new();
    let mut call = Call::new("net", ["user", c.name]);
    if let Some(comment) = c.comment {
        call.args.push(format!("/fullname:{comment}"));
    }
    if let Some(home) = c.home {
        call.args.push(format!("/homedir:{home}"));
    }
    if let Some(lock) = c.lock {
        call.args
            .push(format!("/active:{}", if lock { "no" } else { "yes" }));
    }
    if call.args.len() > 2 {
        calls.push(call);
    }
    if let Some(wanted) = c.groups {
        for group in c.before.groups.iter().filter(|g| !wanted.contains(g)) {
            calls.push(Call::new("net", ["localgroup", group, c.name, "/delete"]));
        }
        for group in wanted.iter().filter(|g| !c.before.groups.contains(g)) {
            calls.push(Call::new("net", ["localgroup", group, c.name, "/add"]));
        }
    }
    calls
}

/// Returns the calls that modify an account on macOS.
fn modify_macos(c: &Change<'_>) -> Vec<Call> {
    let mut calls = Vec::new();
    let record = format!("/Users/{}", c.name);
    for (key, value) in [
        ("UserShell", c.shell),
        ("NFSHomeDirectory", c.home),
        ("RealName", c.comment),
    ] {
        if let Some(value) = value {
            calls.push(Call::new("dscl", [".", "-create", &record, key, value]));
        }
    }
    if let Some(wanted) = c.groups {
        for group in c.before.groups.iter().filter(|g| !wanted.contains(g)) {
            calls.push(Call::new(
                "dseditgroup",
                ["-o", "edit", "-d", c.name, "-t", "user", group],
            ));
        }
        for group in wanted.iter().filter(|g| !c.before.groups.contains(g)) {
            calls.push(Call::new(
                "dseditgroup",
                ["-o", "edit", "-a", c.name, "-t", "user", group],
            ));
        }
    }
    if let Some(lock) = c.lock {
        let flag = if lock { "-disableuser" } else { "-enableuser" };
        calls.push(Call::new("pwpolicy", ["-u", c.name, flag]));
    }
    calls
}

/// Returns the calls that modify an account on Linux.
fn modify_linux(c: &Change<'_>) -> Vec<Call> {
    let mut call = Call::new("usermod", Vec::<String>::new());
    for (flag, value) in [("-s", c.shell), ("-d", c.home), ("-c", c.comment)] {
        if let Some(value) = value {
            call.args.extend([flag.to_owned(), value.to_owned()]);
        }
    }
    if let Some(groups) = c.groups {
        call.args.extend(["-G".to_owned(), groups.join(",")]);
    }
    if let Some(lock) = c.lock {
        call.args.push(if lock { "-L" } else { "-U" }.to_owned());
    }
    call.args.push(c.name.to_owned());
    vec![call]
}

/// Plans the modification of the account.
fn modify(sys: &dyn Sys, args: &BoundArgs, name: &str) -> Result<Plan> {
    let (shell, home, comment) = texts(args)?;
    let groups = groups_arg(args)?;
    let lock = args.bool("lock")?;
    if shell.is_none() && home.is_none() && comment.is_none() && groups.is_none() && lock.is_none()
    {
        return Err(Error::new(
            ErrorCode::MissingParam,
            "`accounts.modify` needs at least one of `shell`, `home`, `groups`, `comment`, `lock`",
        ));
    }
    let before = read(sys, name)?.ok_or_else(|| not_found(name))?;
    let mut after = before.clone();
    if let Some(shell) = shell.clone() {
        after.shell = Some(shell);
    }
    if let Some(home) = home.clone() {
        after.home = Some(home);
    }
    if let Some(comment) = comment.clone() {
        after.comment = comment;
    }
    if let Some(mut groups) = groups.clone() {
        groups.sort();
        groups.dedup();
        after.groups = groups;
    }
    if let Some(lock) = lock {
        after.locked = lock;
    }
    if after == before {
        return Ok(Plan {
            unchanged: Some(format!("the account `{name}` already has these values")),
            ..Plan::default()
        });
    }
    let change = Change {
        name,
        shell: shell.as_deref(),
        home: home.as_deref(),
        comment: comment.as_deref(),
        groups: groups.as_deref(),
        lock,
        before: &before,
    };
    let calls = match sys.os() {
        Os::Windows => modify_windows(&change),
        Os::Macos => modify_macos(&change),
        _ => modify_linux(&change),
    };
    Ok(Plan {
        calls,
        changes: vec![StateChange::new(
            target(name),
            Some(before.to_text()),
            Some(after.to_text()),
        )],
        ..Plan::default()
    })
}

/// Plans the removal of the account.
fn remove(sys: &dyn Sys, args: &BoundArgs, name: &str) -> Result<Plan> {
    let keep_home = args::flag(args, "keep_home", false)?;
    let before = read(sys, name)?.ok_or_else(|| not_found(name))?;
    if before.uid == Some(0) || name == "root" {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "the account with identifier 0 is never removed",
        ));
    }
    let calls = match sys.os() {
        Os::Windows => vec![Call::new("net", ["user", name, "/delete"])],
        Os::Macos => vec![Call::new("sysadminctl", ["-deleteUser", name, "-keepHome"])],
        _ => vec![Call::new("userdel", [name])],
    };
    let mut files = Vec::new();
    if !keep_home && let Some(home) = removable_home(before.home.as_deref(), sys) {
        files.push(FileOp::remove(home));
    }
    Ok(Plan {
        calls,
        files,
        changes: vec![StateChange::new(target(name), Some(before.to_text()), None)],
        ..Plan::default()
    })
}

/// The home directory when it may be removed with the account: absolute, at
/// least two components deep and existing.
fn removable_home(home: Option<&str>, sys: &dyn Sys) -> Option<AbsPath> {
    let home = home?;
    let path = AbsPath::new(home).ok()?;
    let depth = path.as_path().components().count();
    let floor = if sys.os() == Os::Windows { 4 } else { 3 };
    (depth >= floor && path.as_path().is_dir()).then_some(path)
}

/// Plans the change of the password of the account.
fn password(sys: &dyn Sys, args: &BoundArgs, name: &str) -> Result<Plan> {
    let value = args::required(args, "value")?;
    if value.chars().any(char::is_control) {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "the password must not hold a control character",
        ));
    }
    let before = read(sys, name)?.ok_or_else(|| not_found(name))?;
    let call = match sys.os() {
        Os::Windows => Call::new("net", ["user", name, "*"])
            .with_stdin(format!("{value}\n{value}\n"))
            .with_native(NativeOp::PasswordSet {
                account: name.to_owned(),
                secret: Secret(value.clone()),
            }),
        Os::Macos => Call::new("dscl", [".", "-passwd", &format!("/Users/{name}"), &value]),
        _ => Call::new("chpasswd", Vec::<String>::new()).with_stdin(format!("{name}:{value}\n")),
    };
    Ok(Plan {
        calls: vec![call],
        changes: vec![StateChange::new(
            target(name),
            Some(before.to_text()),
            Some(before.to_text()),
        )],
        irreversible: Some("the previous password is not recorded".to_owned()),
        ..Plan::default()
    })
}

/// Builds the error of an account that does not exist.
fn not_found(name: &str) -> Error {
    Error::new(ErrorCode::NotFound, format!("there is no account `{name}`"))
}

/// Reads the account `name`; `None` when it does not exist.
pub(crate) fn read(sys: &dyn Sys, name: &str) -> Result<Option<AccountState>> {
    match sys.os() {
        Os::Windows => read_windows(sys, name),
        Os::Macos => read_macos(sys, name),
        _ => read_unix(sys, name),
    }
}

/// Reads the state of the account on Unix.
fn read_unix(sys: &dyn Sys, name: &str) -> Result<Option<AccountState>> {
    let passwd = sys.run(&Call::new("getent", ["passwd", name]))?;
    if !passwd.ok() {
        return Ok(None);
    }
    let Some(mut state) = parse_passwd(passwd.stdout.trim()) else {
        return Ok(None);
    };
    let primary = sys.run(&Call::new("id", ["-gn", name]))?;
    let all = sys.run(&Call::new("id", ["-Gn", name]))?;
    if all.ok() {
        let primary = primary.stdout.trim().to_owned();
        state.groups = all
            .stdout
            .split_whitespace()
            .filter(|group| *group != primary)
            .map(str::to_owned)
            .collect();
        state.groups.sort();
    }
    let status = sys.run(&Call::new("passwd", ["-S", name]))?;
    state.locked = status.ok() && parse_locked(&status.stdout);
    Ok(Some(state))
}

/// Fields of a line of `getent passwd`. The shell is the last field and the
/// home directory is the sixth field up to the shell, so that a home directory
/// with a drive letter keeps its colon.
pub(crate) fn parse_passwd(line: &str) -> Option<AccountState> {
    let (head, shell) = line.rsplit_once(':')?;
    let fields: Vec<&str> = head.splitn(6, ':').collect();
    let [_, _, uid, _, comment, home] = fields.as_slice() else {
        return None;
    };
    Some(AccountState {
        uid: uid.parse().ok(),
        // The whole comment field, commas included: `usermod -c` replaces the
        // whole field, so the recorded value must be the whole field for the
        // preview to show it and for `undo` to restore it. Only the empty
        // trailing parts that `adduser` writes (`Ann,,,`) are left out.
        comment: comment.trim_end_matches(',').to_owned(),
        home: Some((*home).to_owned()),
        shell: Some(shell.to_owned()),
        groups: Vec::new(),
        locked: false,
        home_made: false,
    })
}

/// The account is locked according to the output of `passwd -S`.
pub(crate) fn parse_locked(output: &str) -> bool {
    output
        .split_whitespace()
        .nth(1)
        .is_some_and(|state| state == "L" || state == "LK")
}

/// Reads the state of the account on macOS.
fn read_macos(sys: &dyn Sys, name: &str) -> Result<Option<AccountState>> {
    let record = format!("/Users/{name}");
    let output = sys.run(&Call::new(
        "dscl",
        [
            ".",
            "-read",
            &record,
            "UniqueID",
            "UserShell",
            "NFSHomeDirectory",
            "RealName",
        ],
    ))?;
    if !output.ok() {
        return Ok(None);
    }
    let mut state = parse_dscl(&output.stdout);
    let all = sys.run(&Call::new("id", ["-Gn", name]))?;
    let primary = sys.run(&Call::new("id", ["-gn", name]))?;
    if all.ok() {
        let primary = primary.stdout.trim().to_owned();
        state.groups = all
            .stdout
            .split_whitespace()
            .filter(|group| *group != primary)
            .map(str::to_owned)
            .collect();
        state.groups.sort();
    }
    let policy = sys.run(&Call::new(
        "dscl",
        [".", "-read", &record, "AuthenticationAuthority"],
    ))?;
    state.locked = policy.ok() && policy.stdout.contains(";DisabledUser;");
    Ok(Some(state))
}

/// Fields of the output of `dscl . -read`: `Key: value`, with the value of
/// `RealName` on the next line.
pub(crate) fn parse_dscl(output: &str) -> AccountState {
    let mut state = AccountState::default();
    let mut lines = output.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let mut value = value.trim().to_owned();
        if value.is_empty()
            && let Some(next) = lines.peek()
            && next.starts_with(' ')
        {
            value = next.trim().to_owned();
            lines.next();
        }
        match key {
            "UniqueID" => state.uid = value.parse().ok(),
            "UserShell" => state.shell = Some(value),
            "NFSHomeDirectory" => state.home = Some(value),
            "RealName" => state.comment = value,
            _ => {}
        }
    }
    state
}

/// Reads the state of the account on Windows.
fn read_windows(sys: &dyn Sys, name: &str) -> Result<Option<AccountState>> {
    if let Some(found) = attempt(sys, &target(name), |native| native.account(name))? {
        return Ok(found);
    }
    let output = sys.run(&Call::new("net", ["user", name]))?;
    if !output.ok() {
        return Ok(None);
    }
    Ok(Some(parse_net_user(&output.stdout)))
}

/// Fields of the output of `net user NAME`.
pub(crate) fn parse_net_user(output: &str) -> AccountState {
    let mut state = AccountState::default();
    let mut in_groups = false;
    for line in output.lines() {
        if in_groups && (line.trim().is_empty() || line.starts_with("The command")) {
            in_groups = false;
            continue;
        }
        let field = |label: &str| line.strip_prefix(label).map(|rest| rest.trim().to_owned());
        if let Some(value) = field("Full Name") {
            state.comment = value;
        } else if let Some(value) = field("Home directory") {
            if !value.is_empty() {
                state.home = Some(value);
            }
        } else if let Some(value) = field("Account active") {
            state.locked = value.eq_ignore_ascii_case("No");
        } else if let Some(rest) = line.strip_prefix("Local Group Memberships") {
            in_groups = true;
            state.groups = star_names(rest);
        } else if in_groups && line.starts_with(' ') {
            state.groups.extend(star_names(line));
        }
    }
    state.groups.retain(|group| group != "Users");
    state.groups.sort();
    state
}

/// Returns the names that the text separates with asterisks.
fn star_names(text: &str) -> Vec<String> {
    text.split('*')
        .skip(1)
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
