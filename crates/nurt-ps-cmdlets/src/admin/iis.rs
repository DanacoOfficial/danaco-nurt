// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::iis
// Responsibility:   The cmdlets of IISAdministration and WebAdministration and the helpers of the IIS: provider.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of `IISAdministration` and `WebAdministration` and the
//! helpers of the `IIS:` provider.
//!
//! The commands are those of package P9 (branch `feat/iis-config`):
//!
//! | Command | Meaning |
//! |---|---|
//! | `iis.list [<name>] kind: site\|pool\|binding\|application\|vdir site:` | read sites, application pools and bindings |
//! | `iis.site create\|remove <name> path: protocol: address: port: host: pool:` | change a site |
//! | `iis.pool create\|remove <name> runtime: pipeline:` | change an application pool |
//! | `iis.binding add\|remove <site> protocol: address: port: host:` | change the bindings of a site |
//! | `iis.state start\|stop\|recycle <name> kind: site\|pool` | start, stop or recycle |
//!
//! P9 has no command that sets one property of the configuration;
//! [`set_item_property`] sends `iis.config <kind>/<item>/<name> value:` and
//! reports `E_NOT_IMPLEMENTED` with that name while the engine does not know
//! it.
//!
//! The provider `IIS:` is registered by the runtime; [`get_item`] and
//! [`set_item_property`] are the functions that the provider calls for
//! `Get-Item IIS:\Sites\Default` and `Set-ItemProperty IIS:\Sites\Default
//! -Name physicalPath -Value …`.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Field, Kind, Prog, add_all, change, emit, execute, f, int, invalid_parameters, list,
    matches_any, p, record_text, records, shape, text, value_text,
};

const SITE_TYPES: &[&str] = &[
    "Microsoft.Web.Administration.Site",
    "Microsoft.IIs.PowerShell.Framework.ConfigurationElement",
];
const POOL_TYPES: &[&str] = &[
    "Microsoft.Web.Administration.ApplicationPool",
    "Microsoft.IIs.PowerShell.Framework.ConfigurationElement",
];
const BINDING_TYPES: &[&str] = &[
    "Microsoft.Web.Administration.Binding",
    "Microsoft.IIs.PowerShell.Framework.ConfigurationElement",
];

const POOL_STATES: &[(&str, &str)] = &[
    ("started", "Started"),
    ("running", "Started"),
    ("stopped", "Stopped"),
];

const SITE_FIELDS: &[Field] = &[
    f("Name", &["name"], Kind::Text),
    f("ID", &["id"], Kind::Int),
    f("State", &["state"], Kind::Title),
    f("PhysicalPath", &["physical_path", "path"], Kind::Text),
    f("Bindings", &["bindings"], Kind::Join),
    f("ApplicationPool", &["pool", "app_pool"], Kind::Text),
];

const POOL_FIELDS: &[Field] = &[
    f("Name", &["name"], Kind::Text),
    f("State", &["state"], Kind::Map(POOL_STATES)),
    f(
        "ManagedRuntimeVersion",
        &["runtime", "runtime_version"],
        Kind::Text,
    ),
    f(
        "ManagedPipelineMode",
        &["pipeline", "pipeline_mode"],
        Kind::Title,
    ),
];

const BINDING_FIELDS: &[Field] = &[
    f("protocol", &["protocol"], Kind::Text),
    f(
        "bindingInformation",
        &["binding_information", "binding"],
        Kind::Text,
    ),
    f("sslFlags", &["ssl_flags"], Kind::Int),
];

/// Registers the cmdlets of the modules.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    let site_selector = || vec![p("Name", "string[]").position(0).from_property()];
    let defs = vec![
        Def::new(
            "Get-IISSite",
            "IISAdministration",
            "Gets the configuration of one or more IIS sites.",
            get_site,
        )
        .params(site_selector())
        .windows(),
        Def::new(
            "New-IISSite",
            "IISAdministration",
            "Creates a new IIS site.",
            new_site,
        )
        .params(vec![
            p("Name", "string").position(0).mandatory(),
            p("PhysicalPath", "string").position(1).mandatory(),
            p("BindingInformation", "string").position(2).mandatory(),
            p("Protocol", "string").position(3),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Remove-IISSite",
            "IISAdministration",
            "Removes an IIS site.",
            remove_site,
        )
        .params(site_selector())
        .changes(ConfirmImpact::High)
        .windows(),
        Def::new(
            "Start-IISSite",
            "IISAdministration",
            "Starts an IIS site.",
            start_site,
        )
        .params(site_selector())
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Stop-IISSite",
            "IISAdministration",
            "Stops an IIS site.",
            stop_site,
        )
        .params(site_selector())
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Get-IISAppPool",
            "IISAdministration",
            "Gets the configuration of one or more application pools.",
            get_app_pool,
        )
        .params(site_selector())
        .windows(),
        Def::new(
            "New-IISSiteBinding",
            "IISAdministration",
            "Adds a binding to an IIS site.",
            new_site_binding,
        )
        .params(vec![
            p("Name", "string").position(0).mandatory(),
            p("BindingInformation", "string").position(1).mandatory(),
            p("Protocol", "string").position(2).mandatory(),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Get-Website",
            "WebAdministration",
            "Gets configuration information for an IIS website.",
            get_site,
        )
        .params(vec![p("Name", "string").position(0)])
        .windows(),
        Def::new(
            "New-Website",
            "WebAdministration",
            "Creates a new IIS website.",
            new_website,
        )
        .params(vec![
            p("Name", "string").position(0).mandatory(),
            p("PhysicalPath", "string"),
            p("Port", "int"),
            p("IPAddress", "string"),
            p("HostHeader", "string"),
            p("ApplicationPool", "string"),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Get-WebBinding",
            "WebAdministration",
            "Gets information for IIS bindings.",
            get_web_binding,
        )
        .params(vec![
            p("Name", "string").position(0),
            p("Port", "int"),
            p("Protocol", "string"),
            p("HostHeader", "string"),
        ])
        .windows(),
        Def::new(
            "New-WebBinding",
            "WebAdministration",
            "Creates a new IIS binding for an existing website.",
            new_web_binding,
        )
        .params(vec![
            p("Name", "string").position(0).mandatory(),
            p("Port", "int"),
            p("IPAddress", "string"),
            p("HostHeader", "string"),
            p("Protocol", "string"),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Get-WebAppPool",
            "WebAdministration",
            "Gets information for an application pool.",
            get_app_pool,
        )
        .params(vec![p("Name", "string").position(0)])
        .windows(),
        Def::new(
            "Start-WebAppPool",
            "WebAdministration",
            "Starts an application pool.",
            start_app_pool,
        )
        .params(vec![p("Name", "string").position(0).mandatory()])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Stop-WebAppPool",
            "WebAdministration",
            "Stops an application pool.",
            stop_app_pool,
        )
        .params(vec![p("Name", "string").position(0).mandatory()])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Restart-WebAppPool",
            "WebAdministration",
            "Restarts an application pool.",
            restart_app_pool,
        )
        .params(vec![p("Name", "string").position(0).mandatory()])
        .changes(ConfirmImpact::Medium)
        .windows(),
    ];
    add_all(registry, platform, defs);
}

/// Runs `iis.list` for `kind` (`site`, `pool` or `binding`), by name or, for
/// the bindings, by site.
fn read_kind(
    cx: &mut dyn CmdletContext,
    kind: &str,
    name: Option<&str>,
    site: Option<&str>,
) -> Result<Vec<serde_json::Value>, RuntimeError> {
    let mut program = Prog::new("iis.list");
    if let Some(name) = name {
        program = program.pos(name);
    }
    program = program.word("kind", kind).opt("site", site);
    let result = execute(cx, "iis.list", &program.build(), false)?;
    Ok(records(&result).to_vec())
}

/// Implements the Get-Website cmdlet.
fn get_site(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    let mut out = Vec::new();
    for record in read_kind(cx, "site", None, None)? {
        if matches_any(&names, &record_text(&record, &["name"])) {
            out.push(shape(&record, SITE_FIELDS, SITE_TYPES));
        }
    }
    emit(cx, out)
}

/// Implements the Get-IISAppPool cmdlet.
fn get_app_pool(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    let mut out = Vec::new();
    for record in read_kind(cx, "pool", None, None)? {
        if matches_any(&names, &record_text(&record, &["name"])) {
            out.push(shape(&record, POOL_FIELDS, POOL_TYPES));
        }
    }
    emit(cx, out)
}

/// Implements the Get-WebBinding cmdlet.
fn get_web_binding(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let site = text(cx, "Name");
    let port = int(cx, "Port");
    let protocol = text(cx, "Protocol");
    let host = text(cx, "HostHeader");
    let mut out = Vec::new();
    for record in read_kind(cx, "binding", None, site.as_deref())? {
        let information = record_text(&record, &["binding_information", "binding"]);
        let parts: Vec<&str> = information.split(':').collect();
        if let Some(wanted) = port
            && parts.get(1).and_then(|part| part.parse::<i64>().ok()) != Some(wanted)
        {
            continue;
        }
        if let Some(wanted) = &host
            && parts
                .get(2)
                .is_none_or(|part| !part.eq_ignore_ascii_case(wanted))
        {
            continue;
        }
        if let Some(wanted) = &protocol
            && !record_text(&record, &["protocol"]).eq_ignore_ascii_case(wanted)
        {
            continue;
        }
        out.push(shape(&record, BINDING_FIELDS, BINDING_TYPES));
    }
    emit(cx, out)
}

/// The names given by `-Name`; an error when there is none.
fn required_names(cx: &mut dyn CmdletContext) -> Result<Vec<String>, RuntimeError> {
    let names = list(cx, "Name");
    if names.is_empty() {
        return Err(invalid_parameters("-Name is required."));
    }
    Ok(names)
}

/// Runs the state action of the cmdlet on the named items.
fn state_action(
    cx: &mut dyn CmdletContext,
    cmdlet: &str,
    action: &str,
    kind: &str,
) -> Result<(), RuntimeError> {
    for name in required_names(cx)? {
        let program = Prog::new(&format!("iis.state {action}"))
            .pos(&name)
            .word("kind", kind)
            .build();
        change(cx, &name, cmdlet, "iis.state", &program)?;
    }
    Ok(())
}

/// Implements the Remove-Website cmdlet.
fn remove_site(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    for name in required_names(cx)? {
        let program = Prog::new("iis.site remove").pos(&name).build();
        change(cx, &name, "Remove-IISSite", "iis.site", &program)?;
    }
    Ok(())
}

/// Implements the Start-Website cmdlet.
fn start_site(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    state_action(cx, "Start-IISSite", "start", "site")
}

/// Implements the Stop-Website cmdlet.
fn stop_site(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    state_action(cx, "Stop-IISSite", "stop", "site")
}

/// Implements the Start-WebAppPool cmdlet.
fn start_app_pool(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    state_action(cx, "Start-WebAppPool", "start", "pool")
}

/// Implements the Stop-WebAppPool cmdlet.
fn stop_app_pool(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    state_action(cx, "Stop-WebAppPool", "stop", "pool")
}

/// Implements the Restart-WebAppPool cmdlet.
fn restart_app_pool(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    state_action(cx, "Restart-WebAppPool", "recycle", "pool")
}

/// The parts of a binding as IIS writes it: `address:port:host`.
fn split_binding(information: &str) -> Result<(String, i64, String), RuntimeError> {
    let mut parts = information.splitn(3, ':');
    let address = parts.next().unwrap_or("*").to_owned();
    let port = parts
        .next()
        .and_then(|part| part.trim().parse::<i64>().ok())
        .ok_or_else(|| {
            invalid_parameters(format!(
                "The binding '{information}' is not of the form address:port:host."
            ))
        })?;
    let host = parts.next().unwrap_or("").to_owned();
    Ok((address, port, host))
}

/// Returns the validated protocol word.
fn protocol_word(protocol: &str) -> Result<String, RuntimeError> {
    let lower = protocol.to_ascii_lowercase();
    if lower == "http" || lower == "https" {
        Ok(lower)
    } else {
        Err(invalid_parameters(format!(
            "The protocol '{protocol}' is not http or https."
        )))
    }
}

/// Adds the binding arguments to the program.
fn binding_arguments(program: Prog, address: &str, port: i64, host: &str) -> Prog {
    let program = if address == "*" {
        program
    } else {
        program.str("address", address)
    };
    let program = program.int("port", port);
    if host.is_empty() {
        program
    } else {
        program.str("host", host)
    }
}

/// The parts of a site to create.
struct NewSite<'a> {
    cmdlet: &'a str,
    name: &'a str,
    path: Option<&'a str>,
    protocol: &'a str,
    address: &'a str,
    port: i64,
    host: &'a str,
    pool: Option<&'a str>,
}

/// Creates the site from the description.
fn create_site(cx: &mut dyn CmdletContext, site: &NewSite<'_>) -> Result<(), RuntimeError> {
    let program = Prog::new("iis.site create")
        .pos(site.name)
        .opt("path", site.path)
        .word("protocol", &protocol_word(site.protocol)?);
    let built = binding_arguments(program, site.address, site.port, site.host)
        .opt("pool", site.pool)
        .build();
    change(cx, site.name, site.cmdlet, "iis.site", &built)?;
    Ok(())
}

/// Implements the New-IISSite cmdlet.
fn new_site(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "Name").unwrap_or_default();
    let path = text(cx, "PhysicalPath");
    let information = text(cx, "BindingInformation").unwrap_or_default();
    let protocol = text(cx, "Protocol").unwrap_or_else(|| "http".to_owned());
    let (address, port, host) = split_binding(&information)?;
    create_site(
        cx,
        &NewSite {
            cmdlet: "New-IISSite",
            name: &name,
            path: path.as_deref(),
            protocol: &protocol,
            address: &address,
            port,
            host: &host,
            pool: None,
        },
    )
}

/// Implements the New-Website cmdlet.
fn new_website(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "Name").unwrap_or_default();
    let path = text(cx, "PhysicalPath");
    let port = int(cx, "Port").unwrap_or(80);
    let address = text(cx, "IPAddress").unwrap_or_else(|| "*".to_owned());
    let host = text(cx, "HostHeader").unwrap_or_default();
    let pool = text(cx, "ApplicationPool");
    create_site(
        cx,
        &NewSite {
            cmdlet: "New-Website",
            name: &name,
            path: path.as_deref(),
            protocol: "http",
            address: &address,
            port,
            host: &host,
            pool: pool.as_deref(),
        },
    )
}

/// Adds the binding to the site with the cmdlet.
fn add_binding(
    cx: &mut dyn CmdletContext,
    cmdlet: &str,
    site: &str,
    protocol: &str,
    binding: (&str, i64, &str),
) -> Result<(), RuntimeError> {
    let program = Prog::new("iis.binding add")
        .pos(site)
        .word("protocol", &protocol_word(protocol)?);
    let built = binding_arguments(program, binding.0, binding.1, binding.2).build();
    change(cx, site, cmdlet, "iis.binding", &built)?;
    Ok(())
}

/// Implements the New-IISSiteBinding cmdlet.
fn new_site_binding(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let site = text(cx, "Name").unwrap_or_default();
    let information = text(cx, "BindingInformation").unwrap_or_default();
    let protocol = text(cx, "Protocol").unwrap_or_else(|| "http".to_owned());
    let (address, port, host) = split_binding(&information)?;
    add_binding(
        cx,
        "New-IISSiteBinding",
        &site,
        &protocol,
        (&address, port, &host),
    )
}

/// Implements the New-WebBinding cmdlet.
fn new_web_binding(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let site = text(cx, "Name").unwrap_or_default();
    let port = int(cx, "Port").unwrap_or(80);
    let address = text(cx, "IPAddress").unwrap_or_else(|| "*".to_owned());
    let host = text(cx, "HostHeader").unwrap_or_default();
    let protocol = text(cx, "Protocol").unwrap_or_else(|| "http".to_owned());
    add_binding(
        cx,
        "New-WebBinding",
        &site,
        &protocol,
        (&address, port, &host),
    )
}

/// The kind and name selected by a path of the provider `IIS:`:
/// `IIS:\Sites\Default` is `("site", Some("Default"))`, `IIS:\AppPools` is
/// `("pool", None)`.
#[must_use]
pub fn parse_provider_path(path: &str) -> Option<(&'static str, Option<String>)> {
    let trimmed = path
        .strip_prefix("IIS:")
        .or_else(|| path.strip_prefix("iis:"))?
        .trim_matches(['\\', '/']);
    let mut parts = trimmed.split(['\\', '/']).filter(|part| !part.is_empty());
    let kind = match parts.next()?.to_ascii_lowercase().as_str() {
        "sites" => "site",
        "apppools" => "pool",
        _ => return None,
    };
    let name = parts.next().map(str::to_owned);
    Some((kind, name))
}

/// `Get-Item IIS:\Sites\Default`, `Get-ChildItem IIS:\AppPools`: the items
/// at a path of the provider `IIS:`.
///
/// # Errors
///
/// An invalid parameter error for a path outside `Sites` and `AppPools`, and
/// the error of the engine.
pub fn get_item(cx: &mut dyn CmdletContext, path: &str) -> Result<Vec<Value>, RuntimeError> {
    let (kind, name) = parse_provider_path(path).ok_or_else(|| {
        invalid_parameters(format!(
            "The path '{path}' is not under IIS:\\Sites or IIS:\\AppPools."
        ))
    })?;
    let (fields, types) = if kind == "site" {
        (SITE_FIELDS, SITE_TYPES)
    } else {
        (POOL_FIELDS, POOL_TYPES)
    };
    let mut out = Vec::new();
    for record in read_kind(cx, kind, name.as_deref(), None)? {
        out.push(shape(&record, fields, types));
    }
    Ok(out)
}

/// `Set-ItemProperty IIS:\Sites\Default -Name physicalPath -Value …`: sets
/// one property of the item at a path of the provider `IIS:`.
///
/// # Errors
///
/// An invalid parameter error for a path that names no item, the error of
/// the engine, and `E_NOT_IMPLEMENTED` while the engine has no `iis.config`.
pub fn set_item_property(
    cx: &mut dyn CmdletContext,
    path: &str,
    name: &str,
    value: &Value,
) -> Result<(), RuntimeError> {
    let (kind, item) = parse_provider_path(path).ok_or_else(|| {
        invalid_parameters(format!(
            "The path '{path}' is not under IIS:\\Sites or IIS:\\AppPools."
        ))
    })?;
    let item =
        item.ok_or_else(|| invalid_parameters(format!("The path '{path}' names no item.")))?;
    let rendered = value_text(cx, value);
    let program = Prog::new("iis.config")
        .pos(&format!("{kind}/{item}/{name}"))
        .str("value", &rendered)
        .build();
    change(
        cx,
        &format!("{path}\\{name}"),
        "Set-ItemProperty",
        "iis.config",
        &program,
    )?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
