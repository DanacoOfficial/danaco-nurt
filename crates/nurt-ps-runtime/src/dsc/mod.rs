// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::dsc
// Responsibility:   Desired state configuration: the types of a resource, the MOF documents, the resources and the cmdlets.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Desired state configuration.
//!
//! A `configuration` is defined as a function. Calling it runs its body with
//! the keywords `Node` and the resource names (`File`, `Script`, `Log`,
//! `Environment`) collecting resources, and writes one MOF document per node
//! into `-OutputPath`. `Start-DscConfiguration` reads the documents and
//! applies the resources of the local node in the order of `DependsOn`: a
//! resource whose test fails is set.

mod apply;
mod cmdlets;
mod definition;
mod file_resource;
mod mof;

pub(crate) use cmdlets::register;

/// The built-in resources: the name and the class of the MOF instance.
pub(crate) const RESOURCES: &[(&str, &str)] = &[
    ("File", "MSFT_FileDirectoryConfiguration"),
    ("Script", "MSFT_ScriptResource"),
    ("Log", "MSFT_LogResource"),
    ("Environment", "MSFT_EnvironmentResource"),
];

/// The module that holds the built-in resources.
pub(crate) const MODULE_NAME: &str = "PSDesiredStateConfiguration";

/// The version of that module.
pub(crate) const MODULE_VERSION: &str = "1.1";

/// The node a resource belongs to when no `Node` block encloses it.
pub(crate) const DEFAULT_NODE: &str = "localhost";

/// A value of a resource property.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MofValue {
    /// A string.
    Text(String),
    /// A number, kept as written.
    Number(String),
    /// `True` or `False`.
    Bool(bool),
    /// An array.
    List(Vec<MofValue>),
}

impl MofValue {
    /// The value as text; an array joins its items with a comma.
    pub(crate) fn text(&self) -> String {
        match self {
            MofValue::Text(text) | MofValue::Number(text) => text.clone(),
            MofValue::Bool(true) => "True".to_owned(),
            MofValue::Bool(false) => "False".to_owned(),
            MofValue::List(items) => items
                .iter()
                .map(MofValue::text)
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    /// The value as a boolean: `True` or the text `true`, without regard to
    /// case.
    pub(crate) fn truth(&self) -> bool {
        match self {
            MofValue::Bool(value) => *value,
            other => other.text().eq_ignore_ascii_case("true"),
        }
    }
}

/// One resource of a configuration.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Resource {
    /// The resource name, `File`.
    pub(crate) kind: String,
    /// The name of the instance, `F1`.
    pub(crate) name: String,
    /// The properties in the order they were written.
    pub(crate) props: Vec<(String, MofValue)>,
}

impl Resource {
    /// The property `key`, without regard to case.
    pub(crate) fn get(&self, key: &str) -> Option<&MofValue> {
        self.props
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value)
    }

    /// The text of the property `key`.
    pub(crate) fn text(&self, key: &str) -> Option<String> {
        self.get(key).map(MofValue::text)
    }

    /// The identifier other resources name in `DependsOn`: `[File]F1`.
    pub(crate) fn id(&self) -> String {
        format!("[{}]{}", self.kind, self.name)
    }
}

/// What a running configuration has collected.
pub(crate) struct Collector {
    /// The name of the configuration.
    pub(crate) name: String,
    /// The node the statements being run belong to.
    pub(crate) node: String,
    /// The nodes in the order they appeared.
    pub(crate) nodes: Vec<String>,
    /// The resources with the node each belongs to.
    pub(crate) resources: Vec<(String, Resource)>,
}

impl Collector {
    /// An empty collector for the configuration `name`.
    pub(crate) fn new(name: &str) -> Self {
        Collector {
            name: name.to_owned(),
            node: DEFAULT_NODE.to_owned(),
            nodes: Vec::new(),
            resources: Vec::new(),
        }
    }
}

/// The class of the MOF instance of the resource `kind`.
pub(crate) fn class_of(kind: &str) -> Option<&'static str> {
    RESOURCES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(kind))
        .map(|(_, class)| *class)
}

/// The canonical name of the resource `kind`.
pub(crate) fn canonical_kind(kind: &str) -> Option<&'static str> {
    RESOURCES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(kind))
        .map(|(name, _)| *name)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
