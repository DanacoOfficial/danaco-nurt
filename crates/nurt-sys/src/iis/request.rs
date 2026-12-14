// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::iis::request
// Responsibility:   The arguments of the IIS commands, their plans and the records of `iis.list`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The arguments of the IIS commands, their plans and the records of
//! `iis.list`.
//!
//! A command is read into a [`Request`] by the static check and again by the
//! plan; the plan reads the configuration through [`Sys`], edits its text with
//! [`super::config`] and returns the plan of the administration commands: the
//! file to write and the states that change, or the call of `appcmd.exe`.

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::FileOp;
use nurt_contracts::stage::BoundArgs;
use nurt_contracts::value::{Record, RecordKind, Value};

use super::config::{
    self, Binding, CONFIG_FILE, NewSite, Pool, Site, check_name, check_physical, normalize_path,
};
use crate::admin::args as arg;
use crate::admin::sys::{Call, Sys};
use crate::admin::{Plan, StateChange, system_file};

/// Name of the command that lists.
pub(crate) const LIST: &str = "iis.list";
/// Name of the command that creates and removes sites.
pub(crate) const SITE: &str = "iis.site";
/// Name of the command that creates and removes application pools.
pub(crate) const POOL: &str = "iis.pool";
/// Name of the command that adds and removes bindings.
pub(crate) const BINDING: &str = "iis.binding";
/// Name of the command that adds and removes applications and directories.
pub(crate) const APP: &str = "iis.app";
/// Name of the command that starts, stops and recycles.
pub(crate) const STATE: &str = "iis.state";

/// The commands that change the system, in catalog order.
pub(crate) const CHANGING: [&str; 5] = [SITE, POOL, BINDING, APP, STATE];

/// The program of the management of IIS.
pub(crate) const APPCMD: &str = "C:/Windows/System32/inetsrv/appcmd.exe";

/// Why a recycle cannot be undone.
pub(crate) const RECYCLE_REASON: &str =
    "a recycle ends the worker processes of the pool and discards their memory";

/// What `iis.list` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListKind {
    Site,
    Pool,
    Binding,
    Application,
    Vdir,
}

impl ListKind {
    /// Parses the word as a kind of object.
    fn parse(word: &str) -> Option<Self> {
        match word {
            "site" => Some(Self::Site),
            "pool" => Some(Self::Pool),
            "binding" => Some(Self::Binding),
            "application" => Some(Self::Application),
            "vdir" => Some(Self::Vdir),
            _ => None,
        }
    }
}

/// What `iis.state` changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StateKind {
    Site,
    Pool,
}

impl StateKind {
    /// Returns the word of the kind.
    fn word(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Pool => "pool",
        }
    }

    /// Returns the name of the object of the command line tool.
    fn appcmd_object(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Pool => "apppool",
        }
    }
}

/// The change that `iis.state` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StateAction {
    Start,
    Stop,
    Recycle,
}

/// A command read from its arguments.
#[derive(Debug, Clone)]
pub(crate) enum Request {
    List {
        kind: ListKind,
        name: Option<String>,
        site: Option<String>,
        state: bool,
        config: Option<String>,
    },
    SiteCreate {
        site: NewSite,
        config: Option<String>,
    },
    SiteRemove {
        name: String,
        config: Option<String>,
    },
    PoolCreate {
        name: String,
        runtime: String,
        classic: bool,
        config: Option<String>,
    },
    PoolRemove {
        name: String,
        config: Option<String>,
    },
    BindingAdd {
        site: String,
        binding: Binding,
        config: Option<String>,
    },
    BindingRemove {
        site: String,
        binding: Binding,
        config: Option<String>,
    },
    AppAdd {
        site: String,
        path: String,
        physical: String,
        pool: Option<String>,
        config: Option<String>,
    },
    AppRemove {
        site: String,
        path: String,
        config: Option<String>,
    },
    VdirAdd {
        site: String,
        application: String,
        path: String,
        physical: String,
        config: Option<String>,
    },
    VdirRemove {
        site: String,
        application: String,
        path: String,
        config: Option<String>,
    },
    State {
        action: StateAction,
        kind: StateKind,
        name: String,
    },
}

/// Builds the error of an invalid argument.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// Returns the word argument with the name.
fn word(args: &BoundArgs, name: &str) -> Result<Option<String>> {
    arg::text(args, name)
}

/// Returns the word argument, which must be one of the allowed words.
fn one_of(args: &BoundArgs, name: &str, allowed: &[&str]) -> Result<String> {
    let given = arg::required(args, name)?;
    if allowed.contains(&given.as_str()) {
        Ok(given)
    } else {
        Err(invalid(format!(
            "`{given}` is not valid for `{name}`: {}",
            allowed.join(", ")
        ))
        .with_found(given))
    }
}

/// Converts the path to the Windows form.
fn windows_path(path: &str) -> String {
    path.replace('/', "\\")
}

/// Returns the physical path of the argument.
fn physical(args: &BoundArgs, name: &str) -> Result<String> {
    let given = arg::required(args, name)?;
    check_physical(&given)?;
    Ok(windows_path(&given))
}

/// Returns the name of the site of the argument.
fn site_name(args: &BoundArgs, name: &str) -> Result<String> {
    let given = arg::required(args, name)?;
    check_name("a site", &given)?;
    Ok(given)
}

/// Returns the path of the site of the argument.
fn site_path(args: &BoundArgs, name: &str, default: Option<&str>) -> Result<String> {
    match word(args, name)? {
        Some(path) => normalize_path(&path),
        None => default.map(str::to_owned).ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                format!("`{}` needs `{name}`", args.command()),
            )
        }),
    }
}

/// Reports whether the host name is valid.
fn host_ok(host: &str) -> bool {
    host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '*'))
}

/// Builds the binding from the arguments.
fn binding_of(args: &BoundArgs) -> Result<Binding> {
    let protocol = word(args, "protocol")?.unwrap_or_else(|| "http".to_owned());
    if !matches!(protocol.as_str(), "http" | "https") {
        return Err(invalid(format!(
            "`{protocol}` is not valid for `protocol`: http, https"
        ))
        .with_found(protocol));
    }
    let address = word(args, "address")?.unwrap_or_else(|| "*".to_owned());
    if address != "*"
        && address
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_err()
    {
        return Err(invalid(format!(
            "`{address}` is not valid for `address`: `*` or an IP address"
        ))
        .with_found(address));
    }
    let address = address.trim_matches(['[', ']']).to_owned();
    let default_port = if protocol == "https" { 443 } else { 80 };
    let port = arg::number(args, "port", 65_535)?.map_or(default_port, |port| {
        u16::try_from(port).unwrap_or(default_port)
    });
    if port == 0 {
        return Err(invalid("`port` is a number from 1 to 65535"));
    }
    let host = word(args, "host")?.unwrap_or_default();
    if !host_ok(&host) {
        return Err(invalid(format!("`{host}` is not valid for `host`")).with_found(host));
    }
    Ok(Binding::new(&protocol, &address, port, &host))
}

/// Returns the runtime version of the arguments.
fn runtime_of(args: &BoundArgs) -> Result<String> {
    let given = word(args, "runtime")?.unwrap_or_else(|| "v4.0".to_owned());
    if given.is_empty() || given.eq_ignore_ascii_case("none") {
        return Ok(String::new());
    }
    let digits = given.strip_prefix('v').unwrap_or("");
    let good = digits.split_once('.').is_some_and(|(major, minor)| {
        !major.is_empty()
            && !minor.is_empty()
            && major.chars().all(|c| c.is_ascii_digit())
            && minor.chars().all(|c| c.is_ascii_digit())
    });
    if good {
        Ok(given)
    } else {
        Err(invalid(format!(
            "`{given}` is not valid for `runtime`: a version such as v4.0, or none for no managed code"
        ))
        .with_found(given))
    }
}

/// Returns the configuration path of the arguments.
fn config_of(args: &BoundArgs) -> Result<Option<String>> {
    let given = word(args, "config")?;
    if let Some(path) = &given
        && (path.trim().is_empty() || path.chars().any(char::is_control))
    {
        return Err(invalid(format!("`{path}` is not a file")).with_found(path.clone()));
    }
    Ok(given)
}

/// Returns the pool of the arguments.
fn pool_of(args: &BoundArgs) -> Result<Option<String>> {
    let given = word(args, "pool")?;
    if let Some(pool) = &given {
        check_name("an application pool", pool)?;
    }
    Ok(given)
}

/// Reads the arguments of the command.
///
/// # Errors
///
/// `E_MISSING_PARAM`, `E_TYPE` or `E_INVALID_VALUE` for an argument that is
/// missing or not valid.
pub(crate) fn request(args: &BoundArgs) -> Result<Request> {
    let command = args.command();
    let config = config_of(args)?;
    match command {
        LIST => {
            let kind = match word(args, "kind")? {
                Some(given) => ListKind::parse(&given).ok_or_else(|| {
                    invalid(format!("`{given}` is not a kind to list")).with_found(given.clone())
                })?,
                None => ListKind::Site,
            };
            Ok(Request::List {
                kind,
                name: word(args, "name")?,
                site: word(args, "site")?,
                state: arg::flag(args, "state", false)?,
                config,
            })
        }
        SITE => {
            let action = one_of(args, "action", &["create", "remove"])?;
            let name = site_name(args, "name")?;
            if action == "remove" {
                return Ok(Request::SiteRemove { name, config });
            }
            let id = arg::number(args, "id", i64::from(i32::MAX))?
                .map(|id| u64::try_from(id).unwrap_or(0));
            if id == Some(0) {
                return Err(invalid("`id` is a number from 1"));
            }
            Ok(Request::SiteCreate {
                site: NewSite {
                    name,
                    id,
                    binding: binding_of(args)?,
                    physical_path: physical(args, "path")?,
                    pool: pool_of(args)?,
                    auto_start: arg::flag(args, "start", true)?,
                },
                config,
            })
        }
        POOL => {
            let action = one_of(args, "action", &["create", "remove"])?;
            let name = arg::required(args, "name")?;
            check_name("an application pool", &name)?;
            if action == "remove" {
                return Ok(Request::PoolRemove { name, config });
            }
            let pipeline = word(args, "pipeline")?.unwrap_or_else(|| "integrated".to_owned());
            if !matches!(pipeline.as_str(), "integrated" | "classic") {
                return Err(invalid(format!(
                    "`{pipeline}` is not valid for `pipeline`: integrated, classic"
                ))
                .with_found(pipeline));
            }
            Ok(Request::PoolCreate {
                name,
                runtime: runtime_of(args)?,
                classic: pipeline == "classic",
                config,
            })
        }
        BINDING => {
            let action = one_of(args, "action", &["add", "remove"])?;
            let site = site_name(args, "site")?;
            let binding = binding_of(args)?;
            Ok(if action == "add" {
                Request::BindingAdd {
                    site,
                    binding,
                    config,
                }
            } else {
                Request::BindingRemove {
                    site,
                    binding,
                    config,
                }
            })
        }
        APP => {
            let action = one_of(args, "action", &["add", "remove"])?;
            let kind = word(args, "kind")?.unwrap_or_else(|| "application".to_owned());
            let site = site_name(args, "site")?;
            let path = site_path(args, "path", None)?;
            match (kind.as_str(), action.as_str()) {
                ("application", "add") => Ok(Request::AppAdd {
                    site,
                    path,
                    physical: physical(args, "physical_path")?,
                    pool: pool_of(args)?,
                    config,
                }),
                ("application", _) => Ok(Request::AppRemove { site, path, config }),
                ("vdir", "add") => Ok(Request::VdirAdd {
                    site,
                    application: site_path(args, "application", Some("/"))?,
                    path,
                    physical: physical(args, "physical_path")?,
                    config,
                }),
                ("vdir", _) => Ok(Request::VdirRemove {
                    site,
                    application: site_path(args, "application", Some("/"))?,
                    path,
                    config,
                }),
                _ => Err(invalid(format!(
                    "`{kind}` is not valid for `kind`: application, vdir"
                ))
                .with_found(kind)),
            }
        }
        STATE => {
            let action = match one_of(args, "action", &["start", "stop", "recycle"])?.as_str() {
                "start" => StateAction::Start,
                "stop" => StateAction::Stop,
                _ => StateAction::Recycle,
            };
            let kind = match word(args, "kind")?.as_deref() {
                None | Some("site") => StateKind::Site,
                Some("pool") => StateKind::Pool,
                Some(other) => {
                    return Err(
                        invalid(format!("`{other}` is not valid for `kind`: site, pool"))
                            .with_found(other),
                    );
                }
            };
            if action == StateAction::Recycle && kind == StateKind::Site {
                return Err(invalid(
                    "only an application pool is recycled; use `kind: pool`",
                ));
            }
            let name = arg::required(args, "name")?;
            check_name(
                if kind == StateKind::Site {
                    "a site"
                } else {
                    "an application pool"
                },
                &name,
            )?;
            Ok(Request::State { action, kind, name })
        }
        other => Err(Error::new(
            ErrorCode::UnknownCommand,
            format!("`{other}` is not an IIS command"),
        )),
    }
}

/// Returns the path of the configuration file.
fn config_path(sys: &dyn Sys, given: Option<&str>) -> Result<String> {
    if let Some(path) = given {
        return Ok(path.to_owned());
    }
    if sys.os() != Os::Windows {
        return Err(Error::new(
            ErrorCode::OsOnly,
            "IIS is a component of Windows; name another file with `config`, or run the command on the host through `remote.run` or `remote.exec`",
        )
        .with_detail("os", serde_json::json!(["windows"])));
    }
    Ok(CONFIG_FILE.to_owned())
}

/// Reads the configuration file and returns its path and text.
fn read_config(sys: &dyn Sys, given: Option<&str>) -> Result<(String, String)> {
    let path = config_path(sys, given)?;
    let text = sys.read_file(&path)?.ok_or_else(|| {
        Error::new(
            ErrorCode::NotFound,
            format!("the IIS configuration `{path}` does not exist; install the role Web-Server"),
        )
        .with_found(path.clone())
    })?;
    Ok((path, text))
}

/// Plans the edit of the file from the old text to the new text.
fn edit(path: &str, before: &str, after: String) -> Result<Plan> {
    let mut plan = Plan::default();
    if before != after {
        plan.files
            .push(FileOp::write(system_file(path)?, after.into_bytes()));
    }
    Ok(plan)
}

/// Builds the state change of the target.
fn state(target: String, before: Option<&str>, after: Option<&str>) -> StateChange {
    StateChange::new(target, before.map(str::to_owned), after.map(str::to_owned))
}

/// Returns the target of the binding of the site.
fn binding_target(site: &str, binding: &Binding) -> String {
    format!("iis:binding:{site}/{}", binding.text())
}

/// Plans a changing command.
///
/// # Errors
///
/// The error of the configuration or of `appcmd.exe`: `E_OS_ONLY`,
/// `E_NOT_FOUND`, `E_EXISTS` or `E_INVALID_VALUE`.
pub(crate) fn plan(sys: &dyn Sys, request: &Request) -> Result<Plan> {
    match request {
        Request::List { .. } => Err(Error::new(ErrorCode::StageFailed, "`iis.list` only reads")),
        Request::State { action, kind, name } => plan_state(sys, *action, *kind, name),
        Request::SiteCreate { site, config } => {
            let (path, text) = read_config(sys, config.as_deref())?;
            let (after, id) = config::add_site(&text, site)?;
            let mut plan = edit(&path, &text, after)?;
            plan.changes.push(state(
                format!("iis:site:{}", site.name),
                None,
                Some(&format!("id {id}, {}", site.binding.text())),
            ));
            plan.notes
                .push(format!("the root of the site is `{}`", site.physical_path));
            Ok(plan)
        }
        Request::SiteRemove { name, config } => {
            let (path, text) = read_config(sys, config.as_deref())?;
            let found = config::sites(&text)?
                .into_iter()
                .find(|site| site.name.eq_ignore_ascii_case(name));
            let after = config::remove_site(&text, name)?;
            let mut plan = edit(&path, &text, after)?;
            let held = found.map_or_else(String::new, |site| describe(&site));
            plan.changes
                .push(state(format!("iis:site:{name}"), Some(&held), None));
            plan.notes
                .push("the directories of the site stay on disk".to_owned());
            Ok(plan)
        }
        Request::PoolCreate {
            name,
            runtime,
            classic,
            config,
        } => {
            let (path, text) = read_config(sys, config.as_deref())?;
            let after = config::add_pool(&text, name, runtime, *classic)?;
            let mut plan = edit(&path, &text, after)?;
            let pipeline = if *classic { "classic" } else { "integrated" };
            let runtime = if runtime.is_empty() {
                "no managed code"
            } else {
                runtime
            };
            plan.changes.push(state(
                format!("iis:pool:{name}"),
                None,
                Some(&format!("{runtime}, {pipeline}")),
            ));
            Ok(plan)
        }
        Request::PoolRemove { name, config } => {
            let (path, text) = read_config(sys, config.as_deref())?;
            let held = config::pools(&text)?
                .into_iter()
                .find(|pool| pool.name.eq_ignore_ascii_case(name))
                .map(|pool| describe_pool(&pool));
            let after = config::remove_pool(&text, name)?;
            let mut plan = edit(&path, &text, after)?;
            plan.changes.push(state(
                format!("iis:pool:{name}"),
                Some(&held.unwrap_or_default()),
                None,
            ));
            Ok(plan)
        }
        Request::BindingAdd {
            site,
            binding,
            config,
        } => {
            let (path, text) = read_config(sys, config.as_deref())?;
            let after = config::add_binding(&text, site, binding)?;
            let mut plan = edit(&path, &text, after)?;
            plan.changes
                .push(state(binding_target(site, binding), None, Some("present")));
            Ok(plan)
        }
        Request::BindingRemove {
            site,
            binding,
            config,
        } => {
            let (path, text) = read_config(sys, config.as_deref())?;
            let after = config::remove_binding(&text, site, binding)?;
            let mut plan = edit(&path, &text, after)?;
            plan.changes
                .push(state(binding_target(site, binding), Some("present"), None));
            Ok(plan)
        }
        Request::AppAdd {
            site,
            path,
            physical,
            pool,
            config,
        } => {
            let (file, text) = read_config(sys, config.as_deref())?;
            let after = config::add_application(&text, site, path, physical, pool.as_deref())?;
            let mut plan = edit(&file, &text, after)?;
            plan.changes.push(state(
                format!("iis:application:{site}{path}"),
                None,
                Some(physical),
            ));
            Ok(plan)
        }
        Request::AppRemove { site, path, config } => {
            let (file, text) = read_config(sys, config.as_deref())?;
            let held = config::sites(&text)?
                .into_iter()
                .find(|found| found.name.eq_ignore_ascii_case(site))
                .and_then(|found| {
                    found
                        .applications
                        .into_iter()
                        .find(|app| app.path.eq_ignore_ascii_case(path))
                })
                .and_then(|app| app.vdirs.first().map(|vdir| vdir.physical_path.clone()));
            let after = config::remove_application(&text, site, path)?;
            let mut plan = edit(&file, &text, after)?;
            plan.changes.push(state(
                format!("iis:application:{site}{path}"),
                Some(&held.unwrap_or_default()),
                None,
            ));
            plan.notes
                .push("the directories of the application stay on disk".to_owned());
            Ok(plan)
        }
        Request::VdirAdd {
            site,
            application,
            path,
            physical,
            config,
        } => {
            let (file, text) = read_config(sys, config.as_deref())?;
            let after = config::add_vdir(&text, site, application, path, physical)?;
            let mut plan = edit(&file, &text, after)?;
            plan.changes.push(state(
                format!("iis:vdir:{site}{}{path}", join_root(application)),
                None,
                Some(physical),
            ));
            Ok(plan)
        }
        Request::VdirRemove {
            site,
            application,
            path,
            config,
        } => {
            let (file, text) = read_config(sys, config.as_deref())?;
            let after = config::remove_vdir(&text, site, application, path)?;
            let mut plan = edit(&file, &text, after)?;
            plan.changes.push(state(
                format!("iis:vdir:{site}{}{path}", join_root(application)),
                Some("present"),
                None,
            ));
            Ok(plan)
        }
    }
}

/// The text between a site and a path in a target: the application, unless it
/// is the root.
fn join_root(application: &str) -> &str {
    if application == "/" { "" } else { application }
}

/// Returns the description of the site.
fn describe(site: &Site) -> String {
    let bindings: Vec<String> = site.bindings.iter().map(Binding::text).collect();
    format!(
        "id {}, {}",
        site.id.map_or_else(|| "-".to_owned(), |id| id.to_string()),
        bindings.join(" ")
    )
}

/// Returns the description of the pool.
fn describe_pool(pool: &Pool) -> String {
    let runtime = match pool.runtime.as_deref() {
        Some("") => "no managed code",
        Some(version) => version,
        None => "default runtime",
    };
    format!(
        "{runtime}, {}",
        pool.pipeline
            .as_deref()
            .unwrap_or("integrated")
            .to_lowercase()
    )
}

/// Reads the state of the site or the pool.
fn read_state(sys: &dyn Sys, kind: StateKind, name: &str) -> Result<String> {
    let call = Call::new(APPCMD, ["list", kind.appcmd_object(), name, "/text:state"]);
    let output = sys.run(&call)?;
    if !output.ok() {
        let text = format!("{}{}", output.stdout, output.stderr);
        if text.to_lowercase().contains("not found") || output.code == Some(50) {
            return Err(Error::new(
                ErrorCode::NotFound,
                format!("there is no {} `{name}`", kind.word()),
            )
            .with_found(name)
            .with_fix(format!("iis.list kind: {}", kind.word())));
        }
        return Err(crate::admin::sys::failure(&call, &output));
    }
    Ok(output.stdout.trim().to_lowercase())
}

/// Plans the change of the state of the site or the pool.
fn plan_state(sys: &dyn Sys, action: StateAction, kind: StateKind, name: &str) -> Result<Plan> {
    if sys.os() != Os::Windows {
        return Err(Error::new(
            ErrorCode::OsOnly,
            "`iis.state` runs appcmd.exe and needs Windows; run it on the host through `remote.run` or `remote.exec`",
        )
        .with_detail("os", serde_json::json!(["windows"])));
    }
    let current = read_state(sys, kind, name)?;
    let target = format!("iis:{}:{name}", kind.word());
    let verb = match action {
        StateAction::Start => "start",
        StateAction::Stop => "stop",
        StateAction::Recycle => "recycle",
    };
    let wanted = match action {
        StateAction::Start => "started",
        StateAction::Stop => "stopped",
        StateAction::Recycle => "recycled",
    };
    if action != StateAction::Recycle && current == wanted {
        return Ok(Plan {
            unchanged: Some(format!("the {} `{name}` is {wanted} already", kind.word())),
            ..Plan::default()
        });
    }
    if action == StateAction::Recycle && current != "started" {
        return Err(invalid(format!(
            "the application pool `{name}` is {current}; only a started pool is recycled"
        ))
        .with_found(current));
    }
    Ok(Plan {
        calls: vec![Call::new(APPCMD, [verb, kind.appcmd_object(), name])],
        changes: vec![state(target, Some(&current), Some(wanted))],
        irreversible: (action == StateAction::Recycle).then(|| RECYCLE_REASON.to_owned()),
        ..Plan::default()
    })
}

/// Reports whether the name matches the optional pattern.
fn matches_name(pattern: Option<&str>, name: &str) -> bool {
    pattern.is_none_or(|pattern| glob(pattern.as_bytes(), name.as_bytes()))
}

/// Reports whether the text matches the glob pattern.
fn glob(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => {
            (0..=text.len()).any(|skip| glob(rest, text.get(skip..).unwrap_or_default()))
        }
        Some((b'?', rest)) => text.split_first().is_some_and(|(_, tail)| glob(rest, tail)),
        Some((&c, rest)) => text
            .split_first()
            .is_some_and(|(&t, tail)| t.eq_ignore_ascii_case(&c) && glob(rest, tail)),
    }
}

/// Builds a text value.
fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

/// Builds an integer value.
fn int(value: u64) -> Value {
    Value::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

/// The records of `iis.list`.
///
/// # Errors
///
/// The error of the configuration, and of `appcmd.exe` when `state` is asked.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Lists the sites or the pools.
pub(crate) fn list(
    sys: &dyn Sys,
    kind: ListKind,
    name: Option<&str>,
    site: Option<&str>,
    with_state: bool,
    config: Option<&str>,
) -> Result<Vec<Record>> {
    let (_, source) = read_config(sys, config)?;
    let mut records = Vec::new();
    match kind {
        ListKind::Pool => {
            for pool in config::pools(&source)? {
                if !matches_name(name, &pool.name) {
                    continue;
                }
                let mut record = Record::new(RecordKind::Map)
                    .with("name", text(&pool.name))
                    .with("runtime", text(pool.runtime.as_deref().unwrap_or("")))
                    .with(
                        "pipeline",
                        text(pool.pipeline.as_deref().unwrap_or("Integrated")),
                    )
                    .with("auto_start", Value::Bool(pool.auto_start));
                if with_state {
                    record = record.with(
                        "state",
                        text(&read_state(sys, StateKind::Pool, &pool.name)?),
                    );
                }
                records.push(record);
            }
        }
        _ => {
            for found in config::sites(&source)? {
                if kind == ListKind::Site {
                    if !matches_name(name, &found.name) {
                        continue;
                    }
                    records.push(site_record(sys, &found, with_state)?);
                    continue;
                }
                if !matches_name(site, &found.name) {
                    continue;
                }
                match kind {
                    ListKind::Binding => {
                        for binding in &found.bindings {
                            let (address, port, host) = binding.parts();
                            records.push(
                                Record::new(RecordKind::Map)
                                    .with("site", text(&found.name))
                                    .with("protocol", text(&binding.protocol))
                                    .with("address", text(&address))
                                    .with("port", Value::Int(port.parse().unwrap_or(0)))
                                    .with("host", text(&host)),
                            );
                        }
                    }
                    ListKind::Application => {
                        for application in &found.applications {
                            if !matches_name(name, &application.path) {
                                continue;
                            }
                            let root = application
                                .vdirs
                                .iter()
                                .find(|vdir| vdir.path == "/")
                                .map_or("", |vdir| vdir.physical_path.as_str());
                            records.push(
                                Record::new(RecordKind::Map)
                                    .with("site", text(&found.name))
                                    .with("path", text(&application.path))
                                    .with("pool", text(application.pool.as_deref().unwrap_or("")))
                                    .with("physical_path", text(root)),
                            );
                        }
                    }
                    _ => {
                        for application in &found.applications {
                            for vdir in &application.vdirs {
                                if !matches_name(name, &vdir.path) {
                                    continue;
                                }
                                records.push(
                                    Record::new(RecordKind::Map)
                                        .with("site", text(&found.name))
                                        .with("application", text(&application.path))
                                        .with("path", text(&vdir.path))
                                        .with("physical_path", text(&vdir.physical_path)),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(records)
}

/// Builds the record of the site.
fn site_record(sys: &dyn Sys, site: &Site, with_state: bool) -> Result<Record> {
    let root = site
        .applications
        .iter()
        .find(|app| app.path == "/")
        .map(|app| {
            (
                app.pool.clone().unwrap_or_default(),
                app.vdirs
                    .iter()
                    .find(|vdir| vdir.path == "/")
                    .map(|vdir| vdir.physical_path.clone())
                    .unwrap_or_default(),
            )
        })
        .unwrap_or_default();
    let mut record = Record::new(RecordKind::Map)
        .with("name", text(&site.name))
        .with("id", site.id.map_or(Value::Null, int))
        .with("auto_start", Value::Bool(site.auto_start))
        .with("pool", text(&root.0))
        .with("physical_path", text(&root.1))
        .with(
            "bindings",
            Value::List(site.bindings.iter().map(|b| text(&b.text())).collect()),
        )
        .with("applications", int(site.applications.len() as u64));
    if with_state {
        record = record.with(
            "state",
            text(&read_state(sys, StateKind::Site, &site.name)?),
        );
    }
    Ok(record)
}

#[cfg(test)]
#[allow(clippy::panic, reason = "a test fails by panicking")]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use nurt_contracts::log::Mutation;

    use super::*;
    use crate::admin::sys::Output;
    use crate::admin::testing::{args, text as t, word as w};
    use crate::iis::config::SAMPLE;

    const FILE: &str = "/srv/iis/applicationHost.config";

    struct Fake {
        os: Os,
        files: Mutex<BTreeMap<String, String>>,
        states: Mutex<BTreeMap<String, String>>,
        log: Mutex<Vec<String>>,
    }

    impl Fake {
        /// Builds the fake system for the tests.
        fn new(os: Os) -> Self {
            let fake = Self {
                os,
                files: Mutex::new(BTreeMap::new()),
                states: Mutex::new(BTreeMap::new()),
                log: Mutex::new(Vec::new()),
            };
            fake.files
                .lock()
                .unwrap()
                .insert(FILE.to_owned(), SAMPLE.to_owned());
            fake.files
                .lock()
                .unwrap()
                .insert(CONFIG_FILE.to_owned(), SAMPLE.to_owned());
            fake.states
                .lock()
                .unwrap()
                .insert("site:Default Web Site".to_owned(), "Started".to_owned());
            fake.states
                .lock()
                .unwrap()
                .insert("apppool:DefaultAppPool".to_owned(), "Started".to_owned());
            fake
        }

        /// Returns the calls that the fake system recorded.
        fn calls(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }
    }

    impl Sys for Fake {
        /// Returns the operating system of the fake system.
        fn os(&self) -> Os {
            self.os
        }

        /// Records the call and returns the prepared output.
        fn run(&self, call: &Call) -> Result<Output> {
            self.log.lock().unwrap().push(call.line());
            let args = &call.args;
            let key = format!("{}:{}", args[1], args[2]);
            let mut states = self.states.lock().unwrap();
            let reply = |code: i32, out: &str, err: &str| {
                Ok(Output {
                    code: Some(code),
                    stdout: out.to_owned(),
                    stderr: err.to_owned(),
                })
            };
            match args[0].as_str() {
                "list" => match states.get(&key) {
                    Some(state) => reply(0, &format!("{state}\n"), ""),
                    None => reply(50, "", "ERROR ( message:Cannot find object. )"),
                },
                "start" | "stop" | "recycle" => {
                    if !states.contains_key(&key) {
                        return reply(50, "", "not found");
                    }
                    let now = if args[0] == "stop" {
                        "Stopped"
                    } else {
                        "Started"
                    };
                    states.insert(key, now.to_owned());
                    reply(0, "", "")
                }
                _ => reply(1, "", "unknown"),
            }
        }

        /// Reads the text of the file of the fake system.
        fn read_file(&self, path: &str) -> Result<Option<String>> {
            Ok(self.files.lock().unwrap().get(path).cloned())
        }

        /// Returns the fixed time in nanoseconds.
        fn now_nanos(&self) -> i128 {
            0
        }
    }

    /// Returns the text that the plan writes.
    fn written(plan: &Plan) -> String {
        match &plan.files[0].mutation {
            Mutation::WriteBytes(bytes) => String::from_utf8(bytes.clone()).unwrap(),
            other => panic!("expected bytes, got {other:?}"),
        }
    }

    /// Builds the arguments that name a site for the tests.
    fn site_args(name: &str) -> BoundArgs {
        args(
            SITE,
            &[
                ("action", w("create")),
                ("name", t(name)),
                ("path", t("D:/sites/shop")),
                ("port", Value::Int(8080)),
                ("host", t("shop.example.com")),
                ("config", t(FILE)),
            ],
        )
    }

    /// Covers the case: reads the arguments of a site and its binding.
    #[test]
    fn reads_the_arguments_of_a_site_and_its_binding() {
        let Request::SiteCreate { site, .. } = request(&site_args("Shop")).unwrap() else {
            panic!("a site was asked for");
        };
        assert_eq!(site.physical_path, "D:\\sites\\shop");
        assert_eq!(site.binding.information, "*:8080:shop.example.com");
        assert!(site.auto_start);
        let https = args(
            BINDING,
            &[
                ("action", w("add")),
                ("site", t("Shop")),
                ("protocol", w("https")),
            ],
        );
        let Request::BindingAdd { binding, .. } = request(&https).unwrap() else {
            panic!("a binding was asked for");
        };
        assert_eq!(binding.text(), "https/*:443:");
    }

    /// Covers the case: rejects arguments that are not valid.
    #[test]
    fn rejects_arguments_that_are_not_valid() {
        let bad_port = args(
            BINDING,
            &[
                ("action", w("add")),
                ("site", t("S")),
                ("port", Value::Int(0)),
            ],
        );
        assert!(request(&bad_port).is_err());
        let bad_address = args(
            BINDING,
            &[
                ("action", w("add")),
                ("site", t("S")),
                ("address", t("not-an-ip")),
            ],
        );
        assert!(request(&bad_address).is_err());
        let bad_runtime = args(
            POOL,
            &[
                ("action", w("create")),
                ("name", t("P")),
                ("runtime", t("4")),
            ],
        );
        assert!(request(&bad_runtime).is_err());
        let recycle_site = args(STATE, &[("action", w("recycle")), ("name", t("S"))]);
        assert!(request(&recycle_site).is_err());
        let missing = args(SITE, &[("name", t("S"))]);
        assert_eq!(
            request(&missing).unwrap_err().code(),
            ErrorCode::MissingParam
        );
    }

    /// Covers the case: plans a site as one edit of the file and one state.
    #[test]
    fn plans_a_site_as_one_edit_of_the_file_and_one_state() {
        let fake = Fake::new(Os::Linux);
        let plan = plan(&fake, &request(&site_args("Shop")).unwrap()).unwrap();
        assert_eq!(plan.files.len(), 1);
        assert!(written(&plan).contains("<site name=\"Shop\" id=\"2\">"));
        assert_eq!(plan.changes[0].target, "iis:site:Shop");
        assert_eq!(plan.changes[0].before, None);
        assert!(
            plan.changes[0]
                .after
                .as_deref()
                .unwrap()
                .starts_with("id 2")
        );
        assert!(plan.calls.is_empty());
    }

    /// Covers the case: needs windows without a named file.
    #[test]
    fn needs_windows_without_a_named_file() {
        let fake = Fake::new(Os::Linux);
        let mut no_file = site_args("Shop");
        no_file.insert("config", nurt_contracts::stage::ArgValue::Absent, false);
        let error = plan(&fake, &request(&no_file).unwrap()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::OsOnly);
        let windows = Fake::new(Os::Windows);
        assert_eq!(config_path(&windows, None).unwrap(), CONFIG_FILE);
        assert_eq!(config_path(&windows, Some(FILE)).unwrap(), FILE);
    }

    /// Covers the case: plans removals and keeps what was there in the state.
    #[test]
    fn plans_removals_and_keeps_what_was_there_in_the_state() {
        let fake = Fake::new(Os::Linux);
        let remove = args(
            SITE,
            &[
                ("action", w("remove")),
                ("name", t("Default Web Site")),
                ("config", t(FILE)),
            ],
        );
        let planned = plan(&fake, &request(&remove).unwrap()).unwrap();
        assert!(!written(&planned).contains("Default Web Site"));
        assert_eq!(planned.changes[0].after, None);
        assert!(
            planned.changes[0]
                .before
                .as_deref()
                .unwrap()
                .contains("http/*:80:")
        );
        let missing = args(
            SITE,
            &[
                ("action", w("remove")),
                ("name", t("Nope")),
                ("config", t(FILE)),
            ],
        );
        let error = plan(&fake, &request(&missing).unwrap()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Covers the case: plans pools bindings applications and directories.
    #[test]
    fn plans_pools_bindings_applications_and_directories() {
        let fake = Fake::new(Os::Linux);
        let steps = [
            args(
                POOL,
                &[
                    ("action", w("create")),
                    ("name", t("Shop")),
                    ("runtime", t("none")),
                    ("pipeline", w("classic")),
                    ("config", t(FILE)),
                ],
            ),
            args(
                BINDING,
                &[
                    ("action", w("add")),
                    ("site", t("Default Web Site")),
                    ("port", Value::Int(8081)),
                    ("config", t(FILE)),
                ],
            ),
            args(
                APP,
                &[
                    ("action", w("add")),
                    ("site", t("Default Web Site")),
                    ("path", t("/api")),
                    ("physical_path", t("D:/api")),
                    ("pool", t("DefaultAppPool")),
                    ("config", t(FILE)),
                ],
            ),
            args(
                APP,
                &[
                    ("action", w("add")),
                    ("kind", w("vdir")),
                    ("site", t("Default Web Site")),
                    ("path", t("/static")),
                    ("physical_path", t("D:/static")),
                    ("config", t(FILE)),
                ],
            ),
        ];
        let targets = [
            "iis:pool:Shop",
            "iis:binding:Default Web Site/http/*:8081:",
            "iis:application:Default Web Site/api",
            "iis:vdir:Default Web Site/static",
        ];
        for (step, target) in steps.iter().zip(targets) {
            let planned = plan(&fake, &request(step).unwrap()).unwrap();
            assert_eq!(planned.changes[0].target, target);
            assert_eq!(planned.files.len(), 1, "{target}");
        }
    }

    /// Covers the case: plans start stop and recycle through appcmd.
    #[test]
    fn plans_start_stop_and_recycle_through_appcmd() {
        let fake = Fake::new(Os::Windows);
        let stop = args(
            STATE,
            &[("action", w("stop")), ("name", t("Default Web Site"))],
        );
        let planned = plan(&fake, &request(&stop).unwrap()).unwrap();
        assert_eq!(planned.calls[0].args, ["stop", "site", "Default Web Site"]);
        assert_eq!(planned.changes[0].before.as_deref(), Some("started"));
        assert_eq!(planned.changes[0].after.as_deref(), Some("stopped"));
        let start = args(
            STATE,
            &[("action", w("start")), ("name", t("Default Web Site"))],
        );
        let same = plan(&fake, &request(&start).unwrap()).unwrap();
        assert!(same.unchanged.is_some() && same.calls.is_empty());
        let recycle = args(
            STATE,
            &[
                ("action", w("recycle")),
                ("kind", w("pool")),
                ("name", t("DefaultAppPool")),
            ],
        );
        let planned = plan(&fake, &request(&recycle).unwrap()).unwrap();
        assert_eq!(planned.irreversible.as_deref(), Some(RECYCLE_REASON));
        let unknown = args(STATE, &[("action", w("stop")), ("name", t("Nope"))]);
        assert_eq!(
            plan(&fake, &request(&unknown).unwrap()).unwrap_err().code(),
            ErrorCode::NotFound
        );
        let linux = Fake::new(Os::Linux);
        assert_eq!(
            plan(&linux, &request(&stop).unwrap()).unwrap_err().code(),
            ErrorCode::OsOnly
        );
        assert_eq!(
            fake.calls()[0],
            format!("{APPCMD} list site Default Web Site /text:state")
        );
    }

    /// Covers the case: lists sites pools bindings applications and directories.
    #[test]
    fn lists_sites_pools_bindings_applications_and_directories() {
        let fake = Fake::new(Os::Linux);
        let sites = list(&fake, ListKind::Site, None, None, false, Some(FILE)).unwrap();
        assert_eq!(sites.len(), 1);
        assert_eq!(
            sites[0].get("name"),
            Some(&Value::Text("Default Web Site".to_owned()))
        );
        assert_eq!(sites[0].get("id"), Some(&Value::Int(1)));
        let none = list(&fake, ListKind::Site, Some("x*"), None, false, Some(FILE)).unwrap();
        assert!(none.is_empty());
        let pools = list(&fake, ListKind::Pool, Some("def*"), None, false, Some(FILE)).unwrap();
        assert_eq!(pools.len(), 1);
        let bindings = list(&fake, ListKind::Binding, None, None, false, Some(FILE)).unwrap();
        assert_eq!(bindings[0].get("port"), Some(&Value::Int(80)));
        let apps = list(
            &fake,
            ListKind::Application,
            None,
            Some("default*"),
            false,
            Some(FILE),
        )
        .unwrap();
        assert_eq!(apps.len(), 1);
        let vdirs = list(&fake, ListKind::Vdir, None, None, false, Some(FILE)).unwrap();
        assert_eq!(
            vdirs[0].get("physical_path"),
            Some(&Value::Text("%SystemDrive%\\inetpub\\wwwroot".to_owned()))
        );
    }

    /// Covers the case: lists the state with appcmd when asked.
    #[test]
    fn lists_the_state_with_appcmd_when_asked() {
        let fake = Fake::new(Os::Windows);
        let sites = list(&fake, ListKind::Site, None, None, true, None).unwrap();
        assert_eq!(
            sites[0].get("state"),
            Some(&Value::Text("started".to_owned()))
        );
        assert_eq!(fake.calls().len(), 1);
    }

    /// Covers the case: matches names with wildcards without regard to case.
    #[test]
    fn matches_names_with_wildcards_without_regard_to_case() {
        assert!(glob(b"def*site", b"Default Web Site"));
        assert!(glob(b"?hop", b"Shop"));
        assert!(!glob(b"shop", b"shops"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
