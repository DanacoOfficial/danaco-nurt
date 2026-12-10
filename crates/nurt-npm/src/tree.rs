// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::tree
// Responsibility:   The tree of installed packages, its resolution with hoisting and package-lock.json version 3.
// Dependencies:     serde_json, crate::manifest, crate::registry, crate::semver, crate::spec
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The tree of packages.
//!
//! A node of the tree is identified by its location, the path under the
//! project such as `node_modules/a/node_modules/b`, the key of the section
//! `packages` of `package-lock.json` version 3. The resolution walks the
//! dependencies breadth first. A dependency already visible from the
//! dependent package (in its own `node_modules` or in one of the folders
//! above) is reused when its version satisfies the range; a missing one is
//! placed as high as possible, in the root `node_modules`; a conflicting one
//! is placed in the `node_modules` of the dependent package. The versions of
//! an existing lockfile are preferred when they satisfy the ranges, so an
//! installation does not move packages without a reason.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::manifest::{self, Manifest};
use crate::registry::Registry;
use crate::semver::{Range, Version};
use crate::spec::{self, Target};

/// The fields of a version manifest that the lockfile keeps.
const KEPT: [&str; 12] = [
    "dependencies",
    "optionalDependencies",
    "peerDependencies",
    "peerDependenciesMeta",
    "bin",
    "license",
    "engines",
    "os",
    "cpu",
    "hasInstallScript",
    "deprecated",
    "funding",
];

/// A package of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// The name under `node_modules`.
    pub name: String,
    /// The version.
    pub version: String,
    /// The URL of the tarball, or the path of a linked directory.
    pub resolved: String,
    /// The integrity string.
    pub integrity: Option<String>,
    /// Only the development dependencies need the package.
    pub dev: bool,
    /// Only optional dependencies need the package.
    pub optional: bool,
    /// The package is a link to a directory.
    pub link: bool,
    /// The kept fields of the manifest.
    pub meta: Map<String, Value>,
}

impl Node {
    /// The dependencies to install for the package: the regular, the optional
    /// and the required peer dependencies, as triples name, range and optional.
    #[must_use]
    pub fn edges(&self) -> Vec<(String, String, bool)> {
        let mut out: Vec<(String, String, bool)> = Vec::new();
        let mut seen = HashSet::new();
        for (name, range) in manifest::dependencies_of(&self.meta, "optionalDependencies") {
            seen.insert(name.clone());
            out.push((name, range, true));
        }
        for (name, range) in manifest::dependencies_of(&self.meta, "dependencies") {
            if seen.insert(name.clone()) {
                out.push((name, range, false));
            }
        }
        let peer_meta = self
            .meta
            .get("peerDependenciesMeta")
            .and_then(Value::as_object);
        for (name, range) in manifest::dependencies_of(&self.meta, "peerDependencies") {
            let optional_peer = peer_meta
                .and_then(|meta| meta.get(&name))
                .and_then(|meta| meta.get("optional"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !optional_peer && seen.insert(name.clone()) {
                out.push((name, range, false));
            }
        }
        out
    }

    /// Whether the package declares lifecycle scripts of installation.
    #[must_use]
    pub fn has_install_script(&self) -> bool {
        self.meta
            .get("hasInstallScript")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
}

/// The tree: the nodes by location; the root is not a node.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    /// The nodes by location.
    pub nodes: BTreeMap<String, Node>,
}

/// The location of `name` in the `node_modules` of `parent` (empty for the root).
#[must_use]
pub fn child_location(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        format!("node_modules/{name}")
    } else {
        format!("{parent}/node_modules/{name}")
    }
}

/// The location of the package that holds the `node_modules` of `location`.
#[must_use]
pub fn parent_location(location: &str) -> String {
    match location.rfind("/node_modules/") {
        Some(index) => location[..index].to_owned(),
        None => String::new(),
    }
}

/// Whether the package matches the current platform by its `os` and `cpu`.
#[must_use]
pub fn platform_matches(meta: &Map<String, Value>) -> bool {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let cpu = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        other => other,
    };
    let allowed = |key: &str, current: &str| {
        let Some(list) = meta.get(key).and_then(Value::as_array) else {
            return true;
        };
        let entries: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
        if entries
            .iter()
            .any(|entry| entry.strip_prefix('!') == Some(current))
        {
            return false;
        }
        let positive: Vec<&&str> = entries
            .iter()
            .filter(|entry| !entry.starts_with('!'))
            .collect();
        positive.is_empty() || positive.iter().any(|entry| **entry == current)
    };
    allowed("os", os) && allowed("cpu", cpu)
}

/// Reports whether the version satisfies the wanted range or tag.
fn satisfies(version: &str, wanted: &str) -> bool {
    if wanted.trim().is_empty() || wanted.trim() == "*" || wanted == "latest" {
        return true;
    }
    match (Range::parse(wanted), Version::parse(version)) {
        (Some(range), Some(version)) => range.matches(&version),
        _ => false,
    }
}

impl Tree {
    /// The location of the package `name` visible from the package at `from`.
    #[must_use]
    pub fn visible(&self, from: &str, name: &str) -> Option<String> {
        let mut level = from.to_owned();
        loop {
            let candidate = child_location(&level, name);
            if self.nodes.contains_key(&candidate) {
                return Some(candidate);
            }
            if level.is_empty() {
                return None;
            }
            level = parent_location(&level);
        }
    }

    /// The tree of a lockfile `packages` section.
    #[must_use]
    pub fn from_lock(lock: &Value) -> Tree {
        let mut tree = Tree::default();
        let Some(packages) = lock.get("packages").and_then(Value::as_object) else {
            return tree;
        };
        for (location, entry) in packages {
            if location.is_empty() || !location.contains("node_modules/") {
                continue;
            }
            let Some(entry) = entry.as_object() else {
                continue;
            };
            let name = location
                .rsplit_once("node_modules/")
                .map_or(location.as_str(), |(_, name)| name)
                .to_owned();
            let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
            let flag = |key: &str| entry.get(key).and_then(Value::as_bool).unwrap_or(false);
            let mut meta: Map<String, Value> = KEPT
                .iter()
                .filter_map(|key| {
                    entry
                        .get(*key)
                        .map(|value| ((*key).to_owned(), value.clone()))
                })
                .collect();
            if let Some(real) = entry.get("name").and_then(Value::as_str)
                && real != name
            {
                meta.insert("name".into(), Value::String(real.to_owned()));
            }
            tree.nodes.insert(
                location.clone(),
                Node {
                    name,
                    version: text("version").unwrap_or_default(),
                    resolved: text("resolved").unwrap_or_default(),
                    integrity: text("integrity"),
                    dev: flag("dev"),
                    optional: flag("optional"),
                    link: flag("link"),
                    meta,
                },
            );
        }
        tree
    }

    /// The lockfile version 3 of the tree for the root manifest `root`.
    #[must_use]
    pub fn to_lock(&self, root: &Manifest) -> Value {
        let mut packages = Map::new();
        let mut root_entry = Map::new();
        for key in ["name", "version", "license", "bin", "engines", "workspaces"] {
            if let Some(value) = root.data.get(key) {
                root_entry.insert(key.to_owned(), value.clone());
            }
        }
        for kind in manifest::KINDS
            .iter()
            .chain(["peerDependenciesMeta"].iter())
        {
            if let Some(Value::Object(map)) = root.data.get(*kind)
                && !map.is_empty()
            {
                root_entry.insert((*kind).to_owned(), Value::Object(map.clone()));
            }
        }
        packages.insert(String::new(), Value::Object(root_entry));
        for (location, node) in &self.nodes {
            let mut entry = Map::new();
            if node.link {
                entry.insert("resolved".into(), Value::String(node.resolved.clone()));
                entry.insert("link".into(), Value::Bool(true));
                packages.insert(location.clone(), Value::Object(entry));
                continue;
            }
            if let Some(real) = node.meta.get("name") {
                entry.insert("name".into(), real.clone());
            }
            entry.insert("version".into(), Value::String(node.version.clone()));
            if !node.resolved.is_empty() {
                entry.insert("resolved".into(), Value::String(node.resolved.clone()));
            }
            if let Some(integrity) = &node.integrity {
                entry.insert("integrity".into(), Value::String(integrity.clone()));
            }
            if node.dev {
                entry.insert("dev".into(), Value::Bool(true));
            }
            if node.optional {
                entry.insert("optional".into(), Value::Bool(true));
            }
            for key in KEPT {
                if let Some(value) = node.meta.get(key) {
                    entry.insert(key.to_owned(), value.clone());
                }
            }
            packages.insert(location.clone(), Value::Object(entry));
        }
        json!({
            "name": root.name(),
            "version": root.version(),
            "lockfileVersion": 3,
            "requires": true,
            "packages": Value::Object(packages),
        })
    }

    /// The locations whose packages are missing from `wanted` or differ from it.
    #[must_use]
    pub fn extraneous(&self, wanted: &Tree) -> Vec<String> {
        self.nodes
            .keys()
            .filter(|location| !wanted.nodes.contains_key(*location))
            .cloned()
            .collect()
    }
}

/// Whether the lockfile `lock` describes the dependencies of `root` exactly:
/// the root entry holds the same dependencies and every dependency of every
/// package resolves to a satisfying version.
#[must_use]
pub fn lock_in_sync(lock: &Value, root: &Manifest) -> bool {
    let Some(entry) = lock.pointer("/packages/").and_then(Value::as_object) else {
        return false;
    };
    for kind in ["dependencies", "devDependencies", "optionalDependencies"] {
        let declared: BTreeMap<String, String> = root.dependencies(kind).into_iter().collect();
        let locked: BTreeMap<String, String> =
            manifest::dependencies_of(entry, kind).into_iter().collect();
        if declared != locked {
            return false;
        }
    }
    let tree = Tree::from_lock(lock);
    let root_edges = root_edges(root, true);
    for (name, range, optional, _) in &root_edges {
        match tree.visible("", name) {
            Some(location) => {
                let Some(node) = tree.nodes.get(&location) else {
                    return false;
                };
                if !node.link && !range_or_alias_matches(&node.version, range) {
                    return false;
                }
            }
            None if *optional => {}
            None => return false,
        }
    }
    tree.nodes.iter().all(|(location, node)| {
        node.link
            || node.edges().iter().all(|(name, range, optional)| {
                match tree.visible(location, name) {
                    Some(found) => tree.nodes.get(&found).is_some_and(|found| {
                        found.link || range_or_alias_matches(&found.version, range)
                    }),
                    None => *optional,
                }
            })
    })
}

/// Reports whether the version satisfies the range or the alias given as the value.
fn range_or_alias_matches(version: &str, value: &str) -> bool {
    let spec = spec::from_dependency("x", value);
    match spec.target {
        Target::Range(range) => satisfies(version, &range),
        _ => true,
    }
}

/// The dependencies of the root as quadruples name, value, optional and dev.
#[must_use]
pub fn root_edges(root: &Manifest, include_dev: bool) -> Vec<(String, String, bool, bool)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (name, value) in root.dependencies("optionalDependencies") {
        seen.insert(name.clone());
        out.push((name, value, true, false));
    }
    for (name, value) in root.dependencies("dependencies") {
        if seen.insert(name.clone()) {
            out.push((name, value, false, false));
        }
    }
    if include_dev {
        for (name, value) in root.dependencies("devDependencies") {
            if seen.insert(name.clone()) {
                out.push((name, value, false, true));
            }
        }
    }
    out
}

/// The input of a resolution.
pub struct Resolution<'a> {
    /// The project directory.
    pub project: &'a Path,
    /// The root manifest.
    pub root: &'a Manifest,
    /// The previous tree, whose versions are preferred.
    pub previous: &'a Tree,
    /// Names whose previous versions are ignored (`update`, `install name`).
    pub refresh: &'a HashSet<String>,
    /// Whether every previous version is ignored.
    pub refresh_all: bool,
    /// Whether the development dependencies are resolved.
    pub include_dev: bool,
}

struct Pending {
    parent: String,
    name: String,
    value: String,
    optional: bool,
    dev: bool,
}

/// The messages of a resolution: warnings that do not stop it.
pub type Warnings = Vec<String>;

/// Resolves the dependencies of the root into a tree.
///
/// # Errors
///
/// The message of the first required dependency that cannot be resolved.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Resolves the dependencies of the input into a tree, with warnings.
pub fn resolve(
    input: &Resolution<'_>,
    registry: &mut Registry,
) -> Result<(Tree, Warnings), String> {
    let mut tree = Tree::default();
    let mut warnings = Warnings::new();
    let mut preferred: HashMap<String, Vec<&Node>> = HashMap::new();
    if !input.refresh_all {
        for node in input.previous.nodes.values() {
            if !input.refresh.contains(&node.name) && !node.link {
                preferred.entry(node.name.clone()).or_default().push(node);
            }
        }
    }
    let mut queue: VecDeque<Pending> = root_edges(input.root, input.include_dev)
        .into_iter()
        .map(|(name, value, optional, dev)| Pending {
            parent: String::new(),
            name,
            value,
            optional,
            dev,
        })
        .collect();
    while let Some(pending) = queue.pop_front() {
        let spec = spec::from_dependency(&pending.name, &pending.value);
        let wanted = match &spec.target {
            Target::Range(range) => range.clone(),
            Target::Tag(tag) => tag.clone(),
            _ => String::new(),
        };
        if let Some(found) = tree.visible(&pending.parent, &pending.name)
            && let Some(node) = tree.nodes.get_mut(&found)
        {
            let fits = node.link
                || matches!(spec.target, Target::Tag(_))
                || satisfies(&node.version, &wanted);
            if fits {
                let mut changed = false;
                if !pending.dev && node.dev {
                    node.dev = false;
                    changed = true;
                }
                if !pending.optional && node.optional {
                    node.optional = false;
                    changed = true;
                }
                if changed {
                    requeue_flags(&mut tree, &found, &mut queue);
                }
                continue;
            }
        }
        let location = match tree.visible(&pending.parent, &pending.name) {
            None => child_location("", &pending.name),
            Some(_) => child_location(&pending.parent, &pending.name),
        };
        let node = match make_node(input, registry, &spec, &wanted, &preferred) {
            Ok(node) => node,
            Err(error) if pending.optional => {
                warnings.push(format!(
                    "skipping optional dependency {}: {error}",
                    pending.name
                ));
                continue;
            }
            Err(error) => return Err(error),
        };
        if !node.link && !platform_matches(&node.meta) {
            if pending.optional {
                warnings.push(format!(
                    "skipping optional dependency {}@{}: unsupported platform",
                    node.name, node.version
                ));
                continue;
            }
            return Err(format!(
                "EBADPLATFORM: {}@{} does not support {} {}",
                node.name,
                node.version,
                std::env::consts::OS,
                std::env::consts::ARCH
            ));
        }
        if let Some(message) = node.meta.get("deprecated").and_then(Value::as_str) {
            warnings.push(format!(
                "deprecated {}@{}: {message}",
                node.name, node.version
            ));
        }
        let edges = node.edges();
        let mut node = node;
        node.dev = pending.dev;
        node.optional = pending.optional;
        tree.nodes.insert(location.clone(), node);
        for (name, value, optional) in edges {
            queue.push_back(Pending {
                parent: location.clone(),
                name,
                value,
                optional: optional || pending.optional,
                dev: pending.dev,
            });
        }
    }
    Ok((tree, warnings))
}

/// Clears the flags `dev` and `optional` down the dependencies of a node whose
/// flag changed, by queueing its edges again with the node's flags.
fn requeue_flags(tree: &mut Tree, location: &str, queue: &mut VecDeque<Pending>) {
    let Some(node) = tree.nodes.get(location).cloned() else {
        return;
    };
    for (name, value, optional) in node.edges() {
        queue.push_back(Pending {
            parent: location.to_owned(),
            name,
            value,
            optional: optional || node.optional,
            dev: node.dev,
        });
    }
}

/// Builds the node of the tree for the specification and the wanted version.
fn make_node(
    input: &Resolution<'_>,
    registry: &mut Registry,
    spec: &spec::Spec,
    wanted: &str,
    preferred: &HashMap<String, Vec<&Node>>,
) -> Result<Node, String> {
    match &spec.target {
        Target::Git(reference) => Err(format!(
            "{}: git dependencies ({reference}) are not supported by the npm of Nurt; publish the package or use a tarball URL",
            spec.name
        )),
        Target::Path(path) if !path.ends_with(".tgz") && !path.ends_with(".tar.gz") => {
            let directory = input.project.join(path);
            let target = Manifest::read(&directory)?;
            let meta: Map<String, Value> = KEPT
                .iter()
                .filter_map(|key| {
                    target
                        .data
                        .get(*key)
                        .map(|value| ((*key).to_owned(), value.clone()))
                })
                .collect();
            Ok(Node {
                name: spec.name.clone(),
                version: target.version().to_owned(),
                resolved: path.replace('\\', "/"),
                integrity: None,
                dev: false,
                optional: false,
                link: true,
                meta,
            })
        }
        Target::Path(path) => tarball_node(
            input,
            registry,
            spec,
            &format!("file://{}", input.project.join(path).display()),
        ),
        Target::Url(url) => tarball_node(input, registry, spec, url),
        Target::Range(_) | Target::Tag(_) => {
            if let Some(candidates) = preferred.get(&spec.name)
                && let Some(node) = candidates.iter().find(|node| {
                    matches!(spec.target, Target::Range(_)) && satisfies(&node.version, wanted)
                })
            {
                let mut node = (*node).clone();
                node.name.clone_from(&spec.name);
                return Ok(node);
            }
            let resolved = registry.resolve(&spec.registry_name, wanted)?;
            let mut meta: Map<String, Value> = KEPT
                .iter()
                .filter_map(|key| {
                    resolved
                        .manifest
                        .get(*key)
                        .map(|value| ((*key).to_owned(), value.clone()))
                })
                .collect();
            if resolved.manifest.get("hasInstallScript").is_none()
                && resolved
                    .manifest
                    .get("scripts")
                    .and_then(Value::as_object)
                    .is_some_and(|scripts| {
                        ["preinstall", "install", "postinstall"]
                            .iter()
                            .any(|key| scripts.contains_key(*key))
                    })
            {
                meta.insert("hasInstallScript".into(), Value::Bool(true));
            }
            if spec.registry_name != spec.name {
                meta.insert("name".into(), Value::String(spec.registry_name.clone()));
            }
            Ok(Node {
                name: spec.name.clone(),
                version: resolved.version,
                resolved: resolved.tarball,
                integrity: resolved.integrity.or_else(|| {
                    resolved.shasum.as_deref().and_then(|hex_sum| {
                        use base64::Engine as _;
                        hex::decode(hex_sum).ok().map(|bytes| {
                            format!(
                                "sha1-{}",
                                base64::engine::general_purpose::STANDARD.encode(bytes)
                            )
                        })
                    })
                }),
                dev: false,
                optional: false,
                link: false,
                meta,
            })
        }
    }
}

/// Builds the node of the tree for a package given as a tarball URL.
fn tarball_node(
    _input: &Resolution<'_>,
    registry: &mut Registry,
    spec: &spec::Spec,
    url: &str,
) -> Result<Node, String> {
    let data = registry.tarball(url, None, None)?;
    let package = crate::install::read_tarball_manifest(&data)?;
    let meta: Map<String, Value> = KEPT
        .iter()
        .filter_map(|key| {
            package
                .get(*key)
                .map(|value| ((*key).to_owned(), value.clone()))
        })
        .collect();
    let name = if spec.name.is_empty() {
        package
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    } else {
        spec.name.clone()
    };
    Ok(Node {
        name,
        version: package
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        resolved: url.to_owned(),
        integrity: Some(crate::integrity::sha512(&data)),
        dev: false,
        optional: false,
        link: false,
        meta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds the test node with the name, the version and the dependencies.
    fn node(name: &str, version: &str, deps: Value) -> Node {
        let mut meta = Map::new();
        meta.insert("dependencies".into(), deps);
        Node {
            name: name.into(),
            version: version.into(),
            resolved: String::new(),
            integrity: None,
            dev: false,
            optional: false,
            link: false,
            meta,
        }
    }

    /// Covers the case: locations nest and unnest.
    #[test]
    fn locations_nest_and_unnest() {
        assert_eq!(child_location("", "a"), "node_modules/a");
        assert_eq!(
            child_location("node_modules/a", "@s/b"),
            "node_modules/a/node_modules/@s/b"
        );
        assert_eq!(
            parent_location("node_modules/a/node_modules/@s/b"),
            "node_modules/a"
        );
        assert_eq!(parent_location("node_modules/a"), "");
    }

    /// Covers the case: visibility walks up the folders.
    #[test]
    fn visibility_walks_up_the_folders() {
        let mut tree = Tree::default();
        tree.nodes
            .insert("node_modules/b".into(), node("b", "1.0.0", json!({})));
        tree.nodes.insert(
            "node_modules/a".into(),
            node("a", "1.0.0", json!({"b": "^2"})),
        );
        tree.nodes.insert(
            "node_modules/a/node_modules/b".into(),
            node("b", "2.0.0", json!({})),
        );
        assert_eq!(
            tree.visible("node_modules/a", "b").unwrap(),
            "node_modules/a/node_modules/b"
        );
        assert_eq!(tree.visible("", "b").unwrap(), "node_modules/b");
        assert_eq!(
            tree.visible("node_modules/c", "b").unwrap(),
            "node_modules/b"
        );
    }

    /// Covers the case: a lock round trips and is in sync.
    #[test]
    fn a_lock_round_trips_and_is_in_sync() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"name":"app","version":"1.0.0","dependencies":{"a":"^1.0.0"}}"#,
        )
        .unwrap();
        let root = Manifest::read(directory.path()).unwrap();
        let mut tree = Tree::default();
        tree.nodes.insert(
            "node_modules/a".into(),
            node("a", "1.2.0", json!({"b": "^2"})),
        );
        tree.nodes
            .insert("node_modules/b".into(), node("b", "2.1.0", json!({})));
        let lock = tree.to_lock(&root);
        assert_eq!(lock["lockfileVersion"], 3);
        assert!(lock_in_sync(&lock, &root));
        let again = Tree::from_lock(&lock);
        assert_eq!(again.nodes, tree.nodes);
        let mut broken = tree.clone();
        broken.nodes.get_mut("node_modules/b").unwrap().version = "3.0.0".into();
        assert!(!lock_in_sync(&broken.to_lock(&root), &root));
    }

    /// Covers the case: platforms are filtered.
    #[test]
    fn platforms_are_filtered() {
        let any: Map<String, Value> = Map::new();
        assert!(platform_matches(&any));
        let mut none = Map::new();
        none.insert("os".into(), json!(["aix-only-test"]));
        assert!(!platform_matches(&none));
        let mut negated = Map::new();
        negated.insert("os".into(), json!(["!aix-only-test"]));
        assert!(platform_matches(&negated));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
