// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::dsc::apply
// Responsibility:   Reading the documents, ordering the resources and applying them: Get, Test and Set.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Applying a configuration. The resources of the documents are ordered by
//! `DependsOn`; every resource is tested and set when the test fails.

use super::{Resource, file_resource, mof};
use crate::context::{HostStream, Platform};
use crate::error::RuntimeError;
use crate::interp::{Flow, Interp, R};
use crate::value::Value;

/// An error of the configuration engine.
pub(super) fn dsc_error(message: impl Into<String>) -> Flow {
    Flow::from(RuntimeError::runtime(message.into()).with_id("DscError"))
}

/// The text of a property the resource needs.
pub(super) fn required(resource: &Resource, key: &str) -> R<String> {
    resource.text(key).ok_or_else(|| {
        dsc_error(format!(
            "The resource {} needs the property {key}.",
            resource.id()
        ))
    })
}

/// The resources in an order that follows `DependsOn`.
pub(super) fn order(resources: Vec<Resource>) -> R<Vec<Resource>> {
    let ids: Vec<String> = resources.iter().map(Resource::id).collect();
    for resource in &resources {
        for wanted in resource
            .get("DependsOn")
            .map(depends_on)
            .unwrap_or_default()
        {
            if !ids.iter().any(|id| id.eq_ignore_ascii_case(&wanted)) {
                return Err(dsc_error(format!(
                    "The resource {} depends on {wanted}, which is not in the configuration.",
                    resource.id()
                )));
            }
        }
    }
    let mut pending = resources;
    let mut done: Vec<Resource> = Vec::new();
    while !pending.is_empty() {
        let ready = pending.iter().position(|resource| {
            resource
                .get("DependsOn")
                .map(depends_on)
                .unwrap_or_default()
                .iter()
                .all(|wanted| done.iter().any(|d| d.id().eq_ignore_ascii_case(wanted)))
        });
        match ready {
            Some(index) => done.push(pending.remove(index)),
            None => return Err(dsc_error("The resources depend on each other in a cycle.")),
        }
    }
    Ok(done)
}

/// The identifiers a `DependsOn` property names.
fn depends_on(value: &super::MofValue) -> Vec<String> {
    match value {
        super::MofValue::List(items) => items.iter().map(super::MofValue::text).collect(),
        other => vec![other.text()],
    }
}

impl Interp {
    /// The resources of the documents at `path`, a file or a directory of
    /// `.mof` files, each with its node.
    pub(crate) fn dsc_read(&mut self, path: &str) -> R<Vec<(String, Resource)>> {
        let location = self.resolve_fs_path(path);
        let mut files = Vec::new();
        if location.is_dir() {
            let entries = std::fs::read_dir(&location)
                .map_err(|error| dsc_error(format!("{}: {error}", location.display())))?;
            files.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|file| file.extension().is_some_and(|e| e == "mof")),
            );
            files.sort();
        } else {
            files.push(location.clone());
        }
        if files.is_empty() {
            return Err(dsc_error(format!(
                "No configuration document is in {}.",
                location.display()
            )));
        }
        let mut found = Vec::new();
        for file in files {
            let text = std::fs::read_to_string(&file)
                .map_err(|error| dsc_error(format!("{}: {error}", file.display())))?;
            let node = mof::target_node(&text);
            let resources = mof::parse(&text)
                .map_err(|message| dsc_error(format!("{}: {message}", file.display())))?;
            found.extend(
                resources
                    .into_iter()
                    .map(|resource| (node.clone(), resource)),
            );
        }
        Ok(found)
    }

    /// Whether `node` names this computer.
    fn is_local_node(&self, node: &str) -> bool {
        let local = ["localhost", ".", "127.0.0.1", "::1"];
        local.iter().any(|name| node.eq_ignore_ascii_case(name))
            || ["COMPUTERNAME", "HOSTNAME"].iter().any(|key| {
                self.env
                    .get(*key)
                    .is_some_and(|name| name.eq_ignore_ascii_case(node))
            })
    }

    /// Applies the resources: each is tested and set when it is not in the
    /// desired state. Only the local computer is configured.
    pub(crate) fn dsc_apply(&mut self, items: Vec<(String, Resource)>) -> R<()> {
        if let Some((node, _)) = items.iter().find(|(node, _)| !self.is_local_node(node)) {
            return Err(dsc_error(format!(
                "The node {node} is not this computer; only the local computer is configured."
            )));
        }
        let resources = order(items.into_iter().map(|(_, resource)| resource).collect())?;
        for resource in &resources {
            if self.dsc_test(resource)? {
                self.dsc_verbose(&format!("{} is in the desired state.", resource.id()));
            } else {
                self.dsc_verbose(&format!("Setting {}.", resource.id()));
                self.dsc_set(resource)?;
            }
        }
        self.dsc_applied = resources;
        Ok(())
    }

    /// Writes a verbose message when `$VerbosePreference` shows them.
    fn dsc_verbose(&mut self, text: &str) {
        let shown = match self.lookup_var("VerbosePreference") {
            Some(value) => !self
                .text_of(&value)
                .eq_ignore_ascii_case("SilentlyContinue"),
            None => false,
        };
        if shown {
            self.host.write(HostStream::Verbose, text);
        }
    }

    /// Whether the resource is in the desired state.
    pub(crate) fn dsc_test(&mut self, resource: &Resource) -> R<bool> {
        match resource.kind.as_str() {
            "File" => file_resource::test(self, resource),
            "Script" => {
                let output = self.dsc_script(resource, "TestScript")?;
                Ok(match output.last() {
                    Some(value) => self.truth(value),
                    None => false,
                })
            }
            "Log" => Ok(false),
            "Environment" => self.environment_test(resource),
            other => Err(dsc_error(format!("The resource {other} is not available."))),
        }
    }

    /// Makes the resource as the configuration describes it.
    pub(crate) fn dsc_set(&mut self, resource: &Resource) -> R<()> {
        match resource.kind.as_str() {
            "File" => file_resource::set(self, resource),
            "Script" => self.dsc_script(resource, "SetScript").map(|_| ()),
            "Log" => {
                let message = resource.text("Message").unwrap_or_default();
                self.dsc_verbose(&message);
                Ok(())
            }
            "Environment" => self.environment_set(resource),
            other => Err(dsc_error(format!("The resource {other} is not available."))),
        }
    }

    /// The current state of the resource as properties.
    pub(crate) fn dsc_get(&mut self, resource: &Resource) -> R<Vec<(String, Value)>> {
        match resource.kind.as_str() {
            "File" => file_resource::get(self, resource),
            "Script" => {
                let output = self.dsc_script(resource, "GetScript")?;
                Ok(match output.last() {
                    Some(Value::Hashtable(table)) => table
                        .entries()
                        .into_iter()
                        .map(|(key, value)| (self.text_of(&key), value))
                        .collect(),
                    _ => Vec::new(),
                })
            }
            "Log" => Ok(vec![(
                "Message".to_owned(),
                Value::from(resource.text("Message").unwrap_or_default().as_str()),
            )]),
            "Environment" => {
                let name = required(resource, "Name")?;
                let value = self.env.get(&name).cloned();
                let ensure = if value.is_some() { "Present" } else { "Absent" };
                Ok(vec![
                    ("Name".to_owned(), Value::from(name.as_str())),
                    ("Ensure".to_owned(), Value::from(ensure)),
                    (
                        "Value".to_owned(),
                        Value::from(value.unwrap_or_default().as_str()),
                    ),
                ])
            }
            other => Err(dsc_error(format!("The resource {other} is not available."))),
        }
    }

    /// Runs the script the property `key` holds.
    fn dsc_script(&mut self, resource: &Resource, key: &str) -> R<Vec<Value>> {
        let text = required(resource, key)?;
        self.run_text_in_scope(&text)
    }

    /// The separator of the entries of a path variable.
    fn path_separator(&self) -> char {
        if self.shared.platform == Platform::Windows {
            ';'
        } else {
            ':'
        }
    }

    /// Whether the variable is as the `Environment` resource describes it.
    fn environment_test(&mut self, resource: &Resource) -> R<bool> {
        let name = required(resource, "Name")?;
        let value = resource.text("Value").unwrap_or_default();
        let absent = resource
            .text("Ensure")
            .is_some_and(|ensure| ensure.eq_ignore_ascii_case("Absent"));
        let current = self.env.get(&name).cloned();
        let path_mode = resource.get("Path").is_some_and(super::MofValue::truth);
        let exists = match &current {
            None => false,
            Some(text) if path_mode => text.split(self.path_separator()).any(|e| e == value),
            Some(_) if absent => true,
            Some(text) => *text == value,
        };
        Ok(exists != absent)
    }

    /// Sets or removes the variable the `Environment` resource describes.
    fn environment_set(&mut self, resource: &Resource) -> R<()> {
        let name = required(resource, "Name")?;
        let value = resource.text("Value").unwrap_or_default();
        let absent = resource
            .text("Ensure")
            .is_some_and(|ensure| ensure.eq_ignore_ascii_case("Absent"));
        let path_mode = resource.get("Path").is_some_and(super::MofValue::truth);
        let separator = self.path_separator();
        if !path_mode {
            if absent {
                self.env.shift_remove(&name);
            } else {
                self.env.insert(name, value);
            }
            return Ok(());
        }
        let mut entries: Vec<String> = self
            .env
            .get(&name)
            .map(|text| text.split(separator).map(str::to_owned).collect())
            .unwrap_or_default();
        entries.retain(|entry| !entry.is_empty() && !(absent && *entry == value));
        if !absent && !entries.contains(&value) {
            entries.push(value);
        }
        if entries.is_empty() {
            self.env.shift_remove(&name);
        } else {
            self.env.insert(name, entries.join(&separator.to_string()));
        }
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
