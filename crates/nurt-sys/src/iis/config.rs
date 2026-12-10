// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::iis::config
// Responsibility:   Reading and editing sites, application pools, bindings, applications and virtual directories in applicationHost.config.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading and editing sites, application pools, bindings, applications and
//! virtual directories in `applicationHost.config`.
//!
//! The functions take the text of the file and return the new text, changed
//! only where the change is: IIS reads the file again when it changes.
//!
//! ```text
//! configuration
//!   system.applicationHost
//!     applicationPools   add name managedRuntimeVersion managedPipelineMode
//!     sites              site name id serverAutoStart
//!       application      path applicationPool
//!         virtualDirectory   path physicalPath
//!       bindings
//!         binding        protocol bindingInformation   (address:port:host)
//! ```

use nurt_contracts::error::{Error, ErrorCode, Result};

use super::xml::{Doc, encode};

/// The file that holds the configuration of IIS.
pub(crate) const CONFIG_FILE: &str = "C:/Windows/System32/inetsrv/config/applicationHost.config";

const ROOT: &str = "configuration";
const HOST: &str = "system.applicationHost";

/// A binding of a site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Binding {
    /// `http` or `https`.
    pub(crate) protocol: String,
    /// `address:port:host` as IIS writes it.
    pub(crate) information: String,
}

impl Binding {
    /// A binding from its parts; `address` `*` is every address.
    pub(crate) fn new(protocol: &str, address: &str, port: u16, host: &str) -> Self {
        let address = if address.contains(':') && !address.starts_with('[') {
            format!("[{address}]")
        } else {
            address.to_owned()
        };
        Self {
            protocol: protocol.to_owned(),
            information: format!("{address}:{port}:{host}"),
        }
    }

    /// The address, the port and the host name of the binding.
    pub(crate) fn parts(&self) -> (String, String, String) {
        let info = self.information.as_str();
        let (address, rest) = if info.starts_with('[') {
            match info.find("]:") {
                Some(at) => (&info[..=at], &info[at + 2..]),
                None => (info, ""),
            }
        } else {
            info.split_once(':').unwrap_or((info, ""))
        };
        let (port, host) = rest.split_once(':').unwrap_or((rest, ""));
        (address.to_owned(), port.to_owned(), host.to_owned())
    }

    /// Reports whether two bindings are the same.
    fn same(&self, other: &Self) -> bool {
        self.protocol.eq_ignore_ascii_case(&other.protocol)
            && self.information.eq_ignore_ascii_case(&other.information)
    }

    /// The text of the binding for a state and a message.
    pub(crate) fn text(&self) -> String {
        format!("{}/{}", self.protocol, self.information)
    }
}

/// A virtual directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Vdir {
    /// Path in the application.
    pub(crate) path: String,
    /// Directory on disk.
    pub(crate) physical_path: String,
}

/// An application of a site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Application {
    /// Path in the site.
    pub(crate) path: String,
    /// Application pool; the default of the server when absent.
    pub(crate) pool: Option<String>,
    /// Virtual directories.
    pub(crate) vdirs: Vec<Vdir>,
}

/// A site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Site {
    /// Name.
    pub(crate) name: String,
    /// Numeric identifier.
    pub(crate) id: Option<u64>,
    /// The site starts with the service.
    pub(crate) auto_start: bool,
    /// Bindings.
    pub(crate) bindings: Vec<Binding>,
    /// Applications.
    pub(crate) applications: Vec<Application>,
}

/// An application pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pool {
    /// Name.
    pub(crate) name: String,
    /// Version of the runtime; empty for no managed code; absent for the
    /// default of the server.
    pub(crate) runtime: Option<String>,
    /// `Integrated` or `Classic`; absent for the default.
    pub(crate) pipeline: Option<String>,
    /// The pool starts with the service.
    pub(crate) auto_start: bool,
}

/// Builds the error of an invalid argument.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// Builds the error of an item that does not exist.
fn not_found(what: &str, name: &str, fix: &str) -> Error {
    Error::new(ErrorCode::NotFound, format!("there is no {what} `{name}`"))
        .with_found(name)
        .with_fix(fix)
}

/// Builds the error of an item that already exists.
fn exists(what: &str, name: &str) -> Error {
    Error::new(ErrorCode::Exists, format!("{what} `{name}` exists already")).with_found(name)
}

/// Parses the text of the configuration.
fn parse(text: &str) -> Result<Doc> {
    Doc::parse(text)
}

/// Returns the index of the host element.
fn host_of(doc: &Doc) -> Result<usize> {
    doc.path(&[ROOT, HOST]).ok_or_else(|| {
        invalid(
            "the file has no section `system.applicationHost`; it is not applicationHost.config",
        )
    })
}

/// Returns the flag attribute of the element.
fn flag(doc: &Doc, index: usize, name: &str, default: bool) -> bool {
    doc.attr(index, name)
        .map_or(default, |value| value.eq_ignore_ascii_case("true"))
}

/// Checks the name of a site or a pool.
///
/// # Errors
///
/// `E_INVALID_VALUE` for an empty name, a name with a control character or
/// with one of `/ \ ? * : < > | "`, and a name longer than 128 characters.
pub(crate) fn check_name(what: &str, name: &str) -> Result<()> {
    let bad = name.trim().is_empty()
        || name != name.trim()
        || name.chars().count() > 128
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | '?' | '*' | ':' | '<' | '>' | '|' | '"')
        });
    if bad {
        return Err(invalid(format!("`{name}` is not a valid name of {what}")).with_found(name));
    }
    Ok(())
}

/// Checks a directory on disk.
///
/// # Errors
///
/// `E_INVALID_VALUE` for an empty path or one with a control character.
pub(crate) fn check_physical(path: &str) -> Result<()> {
    if path.trim().is_empty() || path.chars().any(char::is_control) {
        return Err(invalid(format!("`{path}` is not a directory")).with_found(path));
    }
    Ok(())
}

/// A path in a site: starts with `/`, has no empty part and no backslash; a
/// trailing `/` is dropped.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a path that is not valid.
pub(crate) fn normalize_path(path: &str) -> Result<String> {
    let bad = !path.starts_with('/')
        || path.contains('\\')
        || path.contains("//")
        || path.chars().any(char::is_control);
    if bad {
        return Err(invalid(format!(
            "`{path}` is not a path in a site; write it as `/app` or `/app/content`"
        ))
        .with_found(path));
    }
    if path.len() > 1 {
        return Ok(path.trim_end_matches('/').to_owned());
    }
    Ok(path.to_owned())
}

/// The sites of the configuration.
///
/// # Errors
///
/// `E_INVALID_VALUE` when the text is not well-formed or is not
/// `applicationHost.config`.
pub(crate) fn sites(text: &str) -> Result<Vec<Site>> {
    let doc = parse(text)?;
    sites_of(&doc)
}

/// Returns the sites of the configuration.
fn sites_of(doc: &Doc) -> Result<Vec<Site>> {
    let host = host_of(doc)?;
    let Some(container) = doc.child(host, "sites") else {
        return Ok(Vec::new());
    };
    Ok(doc
        .children(container, "site")
        .into_iter()
        .map(|site| Site {
            name: doc.attr(site, "name").unwrap_or_default().to_owned(),
            id: doc.attr(site, "id").and_then(|id| id.parse().ok()),
            auto_start: flag(doc, site, "serverAutoStart", true),
            bindings: doc
                .child(site, "bindings")
                .map(|bindings| {
                    doc.children(bindings, "binding")
                        .into_iter()
                        .map(|binding| Binding {
                            protocol: doc.attr(binding, "protocol").unwrap_or_default().to_owned(),
                            information: doc
                                .attr(binding, "bindingInformation")
                                .unwrap_or_default()
                                .to_owned(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            applications: doc
                .children(site, "application")
                .into_iter()
                .map(|application| Application {
                    path: doc.attr(application, "path").unwrap_or("/").to_owned(),
                    pool: doc.attr(application, "applicationPool").map(str::to_owned),
                    vdirs: doc
                        .children(application, "virtualDirectory")
                        .into_iter()
                        .map(|vdir| Vdir {
                            path: doc.attr(vdir, "path").unwrap_or("/").to_owned(),
                            physical_path: doc
                                .attr(vdir, "physicalPath")
                                .unwrap_or_default()
                                .to_owned(),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect())
}

/// The application pools of the configuration.
///
/// # Errors
///
/// `E_INVALID_VALUE` when the text is not well-formed or is not
/// `applicationHost.config`.
pub(crate) fn pools(text: &str) -> Result<Vec<Pool>> {
    let doc = parse(text)?;
    pools_of(&doc)
}

/// Returns the pools of the configuration.
fn pools_of(doc: &Doc) -> Result<Vec<Pool>> {
    let host = host_of(doc)?;
    let Some(container) = doc.child(host, "applicationPools") else {
        return Ok(Vec::new());
    };
    Ok(doc
        .children(container, "add")
        .into_iter()
        .map(|pool| Pool {
            name: doc.attr(pool, "name").unwrap_or_default().to_owned(),
            runtime: doc.attr(pool, "managedRuntimeVersion").map(str::to_owned),
            pipeline: doc.attr(pool, "managedPipelineMode").map(str::to_owned),
            auto_start: flag(doc, pool, "autoStart", true),
        })
        .collect())
}

/// The pool that applications use when they name none.
fn default_pool(doc: &Doc) -> Option<String> {
    let host = host_of(doc).ok()?;
    let container = doc.child(host, "sites")?;
    let defaults = doc.child(container, "applicationDefaults")?;
    doc.attr(defaults, "applicationPool").map(str::to_owned)
}

/// Returns the indexes of the site with the name.
fn find_site(doc: &Doc, name: &str) -> Result<(usize, usize)> {
    let host = host_of(doc)?;
    let container = doc
        .child(host, "sites")
        .ok_or_else(|| not_found("site", name, "iis.list kind: site"))?;
    doc.children(container, "site")
        .into_iter()
        .find(|site| {
            doc.attr(*site, "name")
                .is_some_and(|found| found.eq_ignore_ascii_case(name))
        })
        .map(|site| (container, site))
        .ok_or_else(|| not_found("site", name, "iis.list kind: site"))
}

/// Returns the index of the application with the path.
fn find_application(doc: &Doc, site: usize, path: &str) -> Result<usize> {
    doc.children(site, "application")
        .into_iter()
        .find(|application| {
            doc.attr(*application, "path")
                .is_some_and(|found| found.eq_ignore_ascii_case(path))
        })
        .ok_or_else(|| not_found("application", path, "iis.list kind: application"))
}

/// Checks that the pool exists.
fn require_pool(doc: &Doc, pool: &str) -> Result<()> {
    let known = pools_of(doc)?
        .iter()
        .any(|item| item.name.eq_ignore_ascii_case(pool));
    if known {
        Ok(())
    } else {
        Err(not_found("application pool", pool, "iis.list kind: pool"))
    }
}

/// The parameters of a new site.
#[derive(Debug, Clone)]
pub(crate) struct NewSite {
    /// Name.
    pub(crate) name: String,
    /// Identifier; the next free one when absent.
    pub(crate) id: Option<u64>,
    /// The first binding.
    pub(crate) binding: Binding,
    /// Directory of the root application.
    pub(crate) physical_path: String,
    /// Pool of the root application.
    pub(crate) pool: Option<String>,
    /// The site starts with the service.
    pub(crate) auto_start: bool,
}

/// Returns the value quoted for the configuration.
fn quote(value: &str) -> String {
    encode(value)
}

/// Returns the lines of an application element.
fn application_lines(
    path: &str,
    pool: Option<&str>,
    vdir_path: &str,
    physical: &str,
) -> Vec<String> {
    let pool = pool.map_or_else(String::new, |pool| {
        format!(" applicationPool=\"{}\"", quote(pool))
    });
    vec![
        format!("<application path=\"{}\"{pool}>", quote(path)),
        format!(
            "    <virtualDirectory path=\"{}\" physicalPath=\"{}\" />",
            quote(vdir_path),
            quote(physical)
        ),
        "</application>".to_owned(),
    ]
}

/// Returns the line of a binding element.
fn binding_line(binding: &Binding) -> String {
    format!(
        "<binding protocol=\"{}\" bindingInformation=\"{}\" />",
        quote(&binding.protocol),
        quote(&binding.information)
    )
}

/// Indents the lines.
fn indented(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .map(|line| format!("    {line}"))
        .collect()
}

/// Returns the name of the site that already uses the binding.
fn taken(sites: &[Site], binding: &Binding) -> Option<String> {
    sites
        .iter()
        .find(|site| site.bindings.iter().any(|held| held.same(binding)))
        .map(|site| site.name.clone())
}

/// Adds a site; returns the new text and the identifier of the site.
///
/// # Errors
///
/// `E_EXISTS` for a name, an identifier or a binding that a site has,
/// `E_NOT_FOUND` for a pool that does not exist, and `E_INVALID_VALUE` for a
/// text that is not `applicationHost.config`.
pub(crate) fn add_site(text: &str, new: &NewSite) -> Result<(String, u64)> {
    let doc = parse(text)?;
    let host = host_of(&doc)?;
    let container = doc
        .child(host, "sites")
        .ok_or_else(|| invalid("the file has no section `sites`"))?;
    let existing = sites_of(&doc)?;
    if existing
        .iter()
        .any(|site| site.name.eq_ignore_ascii_case(&new.name))
    {
        return Err(exists("the site", &new.name));
    }
    let id = match new.id {
        Some(id) => {
            if existing.iter().any(|site| site.id == Some(id)) {
                return Err(exists("the site with the identifier", &id.to_string()));
            }
            id
        }
        None => {
            existing
                .iter()
                .filter_map(|site| site.id)
                .max()
                .unwrap_or(0)
                + 1
        }
    };
    if let Some(owner) = taken(&existing, &new.binding) {
        return Err(Error::new(
            ErrorCode::Exists,
            format!(
                "the binding `{}` belongs to the site `{owner}`",
                new.binding.text()
            ),
        )
        .with_found(new.binding.text()));
    }
    if let Some(pool) = &new.pool {
        require_pool(&doc, pool)?;
    }
    let auto = if new.auto_start {
        String::new()
    } else {
        " serverAutoStart=\"false\"".to_owned()
    };
    let mut lines = vec![format!(
        "<site name=\"{}\" id=\"{id}\"{auto}>",
        quote(&new.name)
    )];
    lines.extend(indented(application_lines(
        "/",
        new.pool.as_deref(),
        "/",
        &new.physical_path,
    )));
    lines.push("    <bindings>".to_owned());
    lines.push(format!("        {}", binding_line(&new.binding)));
    lines.push("    </bindings>".to_owned());
    lines.push("</site>".to_owned());
    let edited = if let Some(last) = doc.children(container, "site").last() {
        doc.insert_after(*last, &lines)
    } else if let Some(defaults) = doc.child(container, "siteDefaults") {
        doc.insert_before(defaults, &lines)
    } else {
        doc.append_child(container, &lines)
    };
    Ok((edited, id))
}

/// Removes a site.
///
/// # Errors
///
/// `E_NOT_FOUND` when no site has the name.
pub(crate) fn remove_site(text: &str, name: &str) -> Result<String> {
    let doc = parse(text)?;
    let (_, site) = find_site(&doc, name)?;
    Ok(doc.remove(site))
}

/// Adds an application pool.
///
/// # Errors
///
/// `E_EXISTS` when a pool has the name.
pub(crate) fn add_pool(text: &str, name: &str, runtime: &str, classic: bool) -> Result<String> {
    let doc = parse(text)?;
    let host = host_of(&doc)?;
    let container = doc
        .child(host, "applicationPools")
        .ok_or_else(|| invalid("the file has no section `applicationPools`"))?;
    if pools_of(&doc)?
        .iter()
        .any(|pool| pool.name.eq_ignore_ascii_case(name))
    {
        return Err(exists("the application pool", name));
    }
    let pipeline = if classic {
        " managedPipelineMode=\"Classic\""
    } else {
        ""
    };
    let lines = vec![format!(
        "<add name=\"{}\" managedRuntimeVersion=\"{}\"{pipeline} />",
        quote(name),
        quote(runtime)
    )];
    Ok(if let Some(last) = doc.children(container, "add").last() {
        doc.insert_after(*last, &lines)
    } else if let Some(defaults) = doc.child(container, "applicationPoolDefaults") {
        doc.insert_before(defaults, &lines)
    } else {
        doc.append_child(container, &lines)
    })
}

/// Removes an application pool.
///
/// # Errors
///
/// `E_NOT_FOUND` when no pool has the name and `E_INVALID_VALUE` when an
/// application or the defaults of the sites use the pool.
pub(crate) fn remove_pool(text: &str, name: &str) -> Result<String> {
    let doc = parse(text)?;
    let host = host_of(&doc)?;
    let container = doc
        .child(host, "applicationPools")
        .ok_or_else(|| not_found("application pool", name, "iis.list kind: pool"))?;
    let pool = doc
        .children(container, "add")
        .into_iter()
        .find(|pool| {
            doc.attr(*pool, "name")
                .is_some_and(|found| found.eq_ignore_ascii_case(name))
        })
        .ok_or_else(|| not_found("application pool", name, "iis.list kind: pool"))?;
    let users: Vec<String> = sites_of(&doc)?
        .iter()
        .flat_map(|site| {
            site.applications
                .iter()
                .filter(|application| {
                    application
                        .pool
                        .as_deref()
                        .is_some_and(|used| used.eq_ignore_ascii_case(name))
                })
                .map(|application| format!("{}{}", site.name, application.path))
                .collect::<Vec<_>>()
        })
        .collect();
    let is_default = default_pool(&doc).is_some_and(|used| used.eq_ignore_ascii_case(name));
    if !users.is_empty() || is_default {
        let mut who = users;
        if is_default {
            who.push("the default of the sites".to_owned());
        }
        return Err(invalid(format!(
            "the application pool `{name}` is in use by {}",
            who.join(", ")
        ))
        .with_found(name));
    }
    Ok(doc.remove(pool))
}

/// Adds a binding to a site.
///
/// # Errors
///
/// `E_NOT_FOUND` when no site has the name and `E_EXISTS` when a site has the
/// binding.
pub(crate) fn add_binding(text: &str, site: &str, binding: &Binding) -> Result<String> {
    let doc = parse(text)?;
    let (_, element) = find_site(&doc, site)?;
    if let Some(owner) = taken(&sites_of(&doc)?, binding) {
        return Err(Error::new(
            ErrorCode::Exists,
            format!(
                "the binding `{}` belongs to the site `{owner}`",
                binding.text()
            ),
        )
        .with_found(binding.text()));
    }
    Ok(match doc.child(element, "bindings") {
        Some(bindings) => doc.append_child(bindings, &[binding_line(binding)]),
        None => doc.append_child(
            element,
            &[
                "<bindings>".to_owned(),
                format!("    {}", binding_line(binding)),
                "</bindings>".to_owned(),
            ],
        ),
    })
}

/// Removes a binding from a site.
///
/// # Errors
///
/// `E_NOT_FOUND` when no site has the name or the site has no such binding.
pub(crate) fn remove_binding(text: &str, site: &str, binding: &Binding) -> Result<String> {
    let doc = parse(text)?;
    let (_, element) = find_site(&doc, site)?;
    let found = doc
        .child(element, "bindings")
        .into_iter()
        .flat_map(|bindings| doc.children(bindings, "binding"))
        .find(|candidate| {
            let held = Binding {
                protocol: doc
                    .attr(*candidate, "protocol")
                    .unwrap_or_default()
                    .to_owned(),
                information: doc
                    .attr(*candidate, "bindingInformation")
                    .unwrap_or_default()
                    .to_owned(),
            };
            held.same(binding)
        })
        .ok_or_else(|| not_found("binding", &binding.text(), "iis.list kind: binding"))?;
    Ok(doc.remove(found))
}

/// Adds an application to a site.
///
/// # Errors
///
/// `E_NOT_FOUND` for a site or a pool that does not exist and `E_EXISTS` when
/// the site has the application.
pub(crate) fn add_application(
    text: &str,
    site: &str,
    path: &str,
    physical_path: &str,
    pool: Option<&str>,
) -> Result<String> {
    let doc = parse(text)?;
    let (_, element) = find_site(&doc, site)?;
    if find_application(&doc, element, path).is_ok() {
        return Err(exists("the application", path));
    }
    if let Some(pool) = pool {
        require_pool(&doc, pool)?;
    }
    let lines = application_lines(path, pool, "/", physical_path);
    Ok(
        if let Some(last) = doc.children(element, "application").last() {
            doc.insert_after(*last, &lines)
        } else if let Some(bindings) = doc.child(element, "bindings") {
            doc.insert_before(bindings, &lines)
        } else {
            doc.append_child(element, &lines)
        },
    )
}

/// Removes an application from a site.
///
/// # Errors
///
/// `E_INVALID_VALUE` for the root application, which belongs to the site, and
/// `E_NOT_FOUND` when the site or the application does not exist.
pub(crate) fn remove_application(text: &str, site: &str, path: &str) -> Result<String> {
    let doc = parse(text)?;
    let (_, element) = find_site(&doc, site)?;
    if path == "/" {
        return Err(invalid(
            "the root application belongs to the site; remove the site with `iis.site`",
        )
        .with_found(path));
    }
    let application = find_application(&doc, element, path)?;
    Ok(doc.remove(application))
}

/// Adds a virtual directory to an application.
///
/// # Errors
///
/// `E_NOT_FOUND` when the site or the application does not exist and
/// `E_EXISTS` when the application has the directory.
pub(crate) fn add_vdir(
    text: &str,
    site: &str,
    application: &str,
    path: &str,
    physical_path: &str,
) -> Result<String> {
    let doc = parse(text)?;
    let (_, element) = find_site(&doc, site)?;
    let app = find_application(&doc, element, application)?;
    let duplicate = doc
        .children(app, "virtualDirectory")
        .into_iter()
        .any(|vdir| {
            doc.attr(vdir, "path")
                .is_some_and(|found| found.eq_ignore_ascii_case(path))
        });
    if duplicate {
        return Err(exists("the virtual directory", path));
    }
    let line = format!(
        "<virtualDirectory path=\"{}\" physicalPath=\"{}\" />",
        quote(path),
        quote(physical_path)
    );
    Ok(
        if let Some(last) = doc.children(app, "virtualDirectory").last() {
            doc.insert_after(*last, &[line])
        } else {
            doc.append_child(app, &[line])
        },
    )
}

/// Removes a virtual directory from an application.
///
/// # Errors
///
/// `E_INVALID_VALUE` for the root directory of the application and
/// `E_NOT_FOUND` when the site, the application or the directory does not
/// exist.
pub(crate) fn remove_vdir(text: &str, site: &str, application: &str, path: &str) -> Result<String> {
    let doc = parse(text)?;
    let (_, element) = find_site(&doc, site)?;
    let app = find_application(&doc, element, application)?;
    if path == "/" {
        return Err(invalid(
            "the root directory belongs to the application; remove the application",
        )
        .with_found(path));
    }
    let vdir = doc
        .children(app, "virtualDirectory")
        .into_iter()
        .find(|vdir| {
            doc.attr(*vdir, "path")
                .is_some_and(|found| found.eq_ignore_ascii_case(path))
        })
        .ok_or_else(|| not_found("virtual directory", path, "iis.list kind: vdir"))?;
    Ok(doc.remove(vdir))
}

#[cfg(test)]
pub(crate) const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<configuration>
    <system.applicationHost>
        <applicationPools>
            <add name="DefaultAppPool" managedRuntimeVersion="v4.0" />
            <add name="Legacy" managedRuntimeVersion="v2.0" managedPipelineMode="Classic" />
            <applicationPoolDefaults managedRuntimeVersion="v4.0" />
        </applicationPools>
        <sites>
            <site name="Default Web Site" id="1">
                <application path="/">
                    <virtualDirectory path="/" physicalPath="%SystemDrive%\inetpub\wwwroot" />
                </application>
                <bindings>
                    <binding protocol="http" bindingInformation="*:80:" />
                </bindings>
            </site>
            <siteDefaults>
                <logFile logFormat="W3C" />
            </siteDefaults>
            <applicationDefaults applicationPool="DefaultAppPool" />
            <virtualDirectoryDefaults allowSubDirConfig="true" />
        </sites>
    </system.applicationHost>
</configuration>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a request of a new site for the tests.
    fn new_site(name: &str) -> NewSite {
        NewSite {
            name: name.to_owned(),
            id: None,
            binding: Binding::new("http", "*", 8080, "shop.example.com"),
            physical_path: "D:\\sites\\shop".to_owned(),
            pool: Some("Legacy".to_owned()),
            auto_start: true,
        }
    }

    /// Covers the case: reads sites pools and their parts.
    #[test]
    fn reads_sites_pools_and_their_parts() {
        let found = sites(SAMPLE).unwrap();
        assert_eq!(found.len(), 1);
        let site = &found[0];
        assert_eq!(
            (site.name.as_str(), site.id, site.auto_start),
            ("Default Web Site", Some(1), true)
        );
        assert_eq!(
            site.bindings[0].parts(),
            ("*".to_owned(), "80".to_owned(), String::new())
        );
        assert_eq!(
            site.applications[0].vdirs[0].physical_path,
            "%SystemDrive%\\inetpub\\wwwroot"
        );
        let found = pools(SAMPLE).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].pipeline.as_deref(), Some("Classic"));
    }

    /// Covers the case: rejects a file that is not application host config.
    #[test]
    fn rejects_a_file_that_is_not_application_host_config() {
        let error = sites("<configuration><other/></configuration>").unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: splits a binding with an address of version 6.
    #[test]
    fn splits_a_binding_with_an_address_of_version_6() {
        let binding = Binding::new("https", "::1", 443, "a.example");
        assert_eq!(binding.information, "[::1]:443:a.example");
        assert_eq!(
            binding.parts(),
            ("[::1]".to_owned(), "443".to_owned(), "a.example".to_owned())
        );
    }

    /// Covers the case: adds a site after the last one with the next identifier.
    #[test]
    fn adds_a_site_after_the_last_one_with_the_next_identifier() {
        let (text, id) = add_site(SAMPLE, &new_site("Shop")).unwrap();
        assert_eq!(id, 2);
        assert!(text.contains(
            "            </site>\n            <site name=\"Shop\" id=\"2\">\n                <application path=\"/\" applicationPool=\"Legacy\">\n                    <virtualDirectory path=\"/\" physicalPath=\"D:\\sites\\shop\" />\n                </application>\n                <bindings>\n                    <binding protocol=\"http\" bindingInformation=\"*:8080:shop.example.com\" />\n                </bindings>\n            </site>\n            <siteDefaults>"
        ));
        let found = sites(&text).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].applications[0].pool.as_deref(), Some("Legacy"));
        assert!(text.contains("<logFile logFormat=\"W3C\" />"));
    }

    /// Covers the case: a site is refused for a name an id a binding or a pool that does not fit.
    #[test]
    fn a_site_is_refused_for_a_name_an_id_a_binding_or_a_pool_that_does_not_fit() {
        let mut same_name = new_site("default web site");
        same_name.binding = Binding::new("http", "*", 81, "");
        assert_eq!(
            add_site(SAMPLE, &same_name).unwrap_err().code(),
            ErrorCode::Exists
        );
        let mut same_id = new_site("B");
        same_id.id = Some(1);
        assert_eq!(
            add_site(SAMPLE, &same_id).unwrap_err().code(),
            ErrorCode::Exists
        );
        let mut same_binding = new_site("C");
        same_binding.binding = Binding::new("HTTP", "*", 80, "");
        assert_eq!(
            add_site(SAMPLE, &same_binding).unwrap_err().code(),
            ErrorCode::Exists
        );
        let mut no_pool = new_site("D");
        no_pool.pool = Some("Missing".to_owned());
        let error = add_site(SAMPLE, &no_pool).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Covers the case: removes a site and leaves the rest.
    #[test]
    fn removes_a_site_and_leaves_the_rest() {
        let text = remove_site(SAMPLE, "Default Web Site").unwrap();
        assert!(sites(&text).unwrap().is_empty());
        assert!(text.contains("<siteDefaults>"));
        assert_eq!(
            remove_site(SAMPLE, "Nope").unwrap_err().code(),
            ErrorCode::NotFound
        );
    }

    /// Covers the case: adds and removes a pool and protects one in use.
    #[test]
    fn adds_and_removes_a_pool_and_protects_one_in_use() {
        let text = add_pool(SAMPLE, "Shop", "v4.0", true).unwrap();
        assert!(text.contains(
            "            <add name=\"Legacy\" managedRuntimeVersion=\"v2.0\" managedPipelineMode=\"Classic\" />\n            <add name=\"Shop\" managedRuntimeVersion=\"v4.0\" managedPipelineMode=\"Classic\" />\n            <applicationPoolDefaults"
        ));
        assert_eq!(
            add_pool(&text, "shop", "", false).unwrap_err().code(),
            ErrorCode::Exists
        );
        let removed = remove_pool(&text, "Shop").unwrap();
        assert_eq!(pools(&removed).unwrap().len(), 2);
        let error = remove_pool(SAMPLE, "DefaultAppPool").unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        let (with_site, _) = add_site(SAMPLE, &new_site("Shop")).unwrap();
        assert_eq!(
            remove_pool(&with_site, "Legacy").unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: adds and removes a binding.
    #[test]
    fn adds_and_removes_a_binding() {
        let binding = Binding::new("https", "*", 443, "www.example.com");
        let text = add_binding(SAMPLE, "Default Web Site", &binding).unwrap();
        assert_eq!(sites(&text).unwrap()[0].bindings.len(), 2);
        assert_eq!(
            add_binding(&text, "Default Web Site", &binding)
                .unwrap_err()
                .code(),
            ErrorCode::Exists
        );
        let back = remove_binding(&text, "Default Web Site", &binding).unwrap();
        assert_eq!(back, SAMPLE);
        let error = remove_binding(SAMPLE, "Default Web Site", &binding).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Covers the case: adds and removes an application and a directory.
    #[test]
    fn adds_and_removes_an_application_and_a_directory() {
        let text = add_application(
            SAMPLE,
            "Default Web Site",
            "/api",
            "D:\\api",
            Some("Legacy"),
        )
        .unwrap();
        let found = &sites(&text).unwrap()[0];
        assert_eq!(found.applications.len(), 2);
        assert_eq!(found.applications[1].pool.as_deref(), Some("Legacy"));
        let with_dir =
            add_vdir(&text, "Default Web Site", "/api", "/static", "D:\\static").unwrap();
        assert_eq!(sites(&with_dir).unwrap()[0].applications[1].vdirs.len(), 2);
        let without_dir = remove_vdir(&with_dir, "Default Web Site", "/api", "/static").unwrap();
        assert_eq!(without_dir, text);
        let without_app = remove_application(&without_dir, "Default Web Site", "/api").unwrap();
        assert_eq!(without_app, SAMPLE);
        assert_eq!(
            remove_application(SAMPLE, "Default Web Site", "/")
                .unwrap_err()
                .code(),
            ErrorCode::InvalidValue
        );
        assert_eq!(
            remove_vdir(SAMPLE, "Default Web Site", "/", "/")
                .unwrap_err()
                .code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: checks names and paths.
    #[test]
    fn checks_names_and_paths() {
        assert!(check_name("a site", "Shop 2").is_ok());
        for bad in ["", " x", "a/b", "a|b", "a\u{7}"] {
            assert!(check_name("a site", bad).is_err(), "{bad:?}");
        }
        assert_eq!(normalize_path("/app/").unwrap(), "/app");
        assert_eq!(normalize_path("/").unwrap(), "/");
        for bad in ["app", "/a//b", "/a\\b"] {
            assert!(normalize_path(bad).is_err(), "{bad}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
