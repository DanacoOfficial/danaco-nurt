// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::memory
// Responsibility:   In-memory directory for the tests of the planning of the directory commands.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! In-memory directory for the tests of the planning of the directory
//! commands.
//!
//! The directory evaluates the filters that the commands build, keeps the
//! group membership in the `member` attribute and derives `memberOf`,
//! `objectCategory` and `name` the way Active Directory does, and refuses
//! the operations that the real server refuses: an existing name, a missing
//! parent, a delete of an object that has children.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::dn::{is_within, join, parent, rdn, unescape};
use crate::filter::{self, BIT_AND, IN_CHAIN, Node};
use crate::model::{Directory, Entry, Modification, Scope, SearchRequest};

/// A directory held in memory.
#[derive(Debug, Default)]
pub(crate) struct MemoryDirectory {
    base: String,
    entries: Vec<Entry>,
    /// Operations that changed the directory, in order.
    pub(crate) log: Vec<String>,
}

/// Reports whether the two distinguished names denote the same object.
fn same_dn(left: &str, right: &str) -> bool {
    is_within(left, right) && is_within(right, left)
}

/// Reports whether the two values are equal, ignoring case.
fn same_value(left: &[u8], right: &[u8]) -> bool {
    left.eq_ignore_ascii_case(right)
}

/// Parses the bytes as an integer.
fn number(bytes: &[u8]) -> Option<i64> {
    std::str::from_utf8(bytes).ok()?.trim().parse().ok()
}

/// Compares the values numerically when both are numbers, otherwise as text.
fn compare(left: &[u8], right: &[u8]) -> Ordering {
    match (number(left), number(right)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => String::from_utf8_lossy(left)
            .to_lowercase()
            .cmp(&String::from_utf8_lossy(right).to_lowercase()),
    }
}

/// Reports whether the value matches the segments of a substring filter.
fn substring(value: &[u8], segments: &[Vec<u8>]) -> bool {
    let text = String::from_utf8_lossy(value).to_lowercase();
    let parts: Vec<String> = segments
        .iter()
        .map(|part| String::from_utf8_lossy(part).to_lowercase())
        .collect();
    let Some((first, rest)) = parts.split_first() else {
        return false;
    };
    let Some(mut remaining) = text.strip_prefix(first.as_str()) else {
        return false;
    };
    let Some((last, middle)) = rest.split_last() else {
        return remaining.is_empty();
    };
    for part in middle {
        let Some(at) = remaining.find(part.as_str()) else {
            return false;
        };
        remaining = &remaining[at + part.len()..];
    }
    remaining.ends_with(last.as_str())
}

impl MemoryDirectory {
    /// An empty directory whose default naming context is `base`; the root
    /// entry of the context exists.
    pub(crate) fn new(base: &str) -> Self {
        let mut directory = Self {
            base: base.to_owned(),
            entries: Vec::new(),
            log: Vec::new(),
        };
        directory.insert(Entry::new(base).with("objectClass", &["top", "domainDNS"]));
        directory
    }

    /// Adds an entry without the checks of [`Directory::add`].
    pub(crate) fn insert(&mut self, entry: Entry) {
        self.entries.push(entry);
    }

    /// The stored entry with the name, if any.
    pub(crate) fn get(&self, dn: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| same_dn(&entry.dn, dn))
    }

    /// Returns the position of the entry with the distinguished name.
    fn position(&self, dn: &str) -> Option<usize> {
        self.entries.iter().position(|entry| same_dn(&entry.dn, dn))
    }

    /// Returns the groups that the object belongs to, optionally nested.
    fn groups_of(&self, dn: &str, recursive: bool) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let mut queue = vec![dn.to_owned()];
        let mut seen: BTreeSet<String> = BTreeSet::new();
        while let Some(current) = queue.pop() {
            for entry in &self.entries {
                let holds = entry
                    .texts("member")
                    .iter()
                    .any(|member| same_dn(member, &current));
                if holds && seen.insert(entry.dn.to_lowercase()) {
                    found.push(entry.dn.clone());
                    if recursive {
                        queue.push(entry.dn.clone());
                    }
                }
            }
        }
        found
    }

    /// Returns the values of the attribute of the entry, including computed ones.
    fn values_of(&self, entry: &Entry, attribute: &str) -> Vec<Vec<u8>> {
        match attribute.to_ascii_lowercase().as_str() {
            "distinguishedname" => vec![entry.dn.clone().into_bytes()],
            ranged if ranged.starts_with("member;range=") => {
                entry.values("member").cloned().unwrap_or_default()
            }
            "memberof" => self
                .groups_of(&entry.dn, false)
                .into_iter()
                .map(String::into_bytes)
                .collect(),
            "objectcategory" => {
                let classes = entry.texts("objectClass");
                let has = |name: &str| classes.iter().any(|class| class.eq_ignore_ascii_case(name));
                let category = if has("computer") {
                    "computer"
                } else if has("group") {
                    "group"
                } else if has("user") {
                    "person"
                } else if has("organizationalUnit") {
                    "organizationalUnit"
                } else {
                    return Vec::new();
                };
                vec![category.as_bytes().to_vec()]
            }
            derived @ ("name" | "cn" | "ou") => {
                entry.values(attribute).cloned().unwrap_or_else(|| {
                    rdn(&entry.dn)
                        .ok()
                        .filter(|(held, _)| derived == "name" || held.eq_ignore_ascii_case(derived))
                        .map(|(_, value)| vec![unescape(&value).into_bytes()])
                        .unwrap_or_default()
                })
            }
            _ => entry.values(attribute).cloned().unwrap_or_default(),
        }
    }

    /// Evaluates the filter node against the entry.
    fn evaluate(&self, entry: &Entry, node: &Node) -> bool {
        let any = |attribute: &str, test: &dyn Fn(&[u8]) -> bool| {
            self.values_of(entry, attribute)
                .iter()
                .any(|value| test(value.as_slice()))
        };
        match node {
            Node::And(parts) => parts.iter().all(|part| self.evaluate(entry, part)),
            Node::Or(parts) => parts.iter().any(|part| self.evaluate(entry, part)),
            Node::Not(inner) => !self.evaluate(entry, inner),
            Node::Present(attribute) => !self.values_of(entry, attribute).is_empty(),
            Node::Equal(attribute, expected) | Node::Approximate(attribute, expected) => {
                any(attribute.as_str(), &|value| same_value(value, expected))
            }
            Node::Substring(attribute, segments) => {
                any(attribute.as_str(), &|value| substring(value, segments))
            }
            Node::GreaterOrEqual(attribute, expected) => any(attribute.as_str(), &|value| {
                compare(value, expected) != Ordering::Less
            }),
            Node::LessOrEqual(attribute, expected) => any(attribute.as_str(), &|value| {
                compare(value, expected) != Ordering::Greater
            }),
            Node::Extensible {
                attribute,
                rule,
                value,
                ..
            } => {
                let operand = String::from_utf8_lossy(value).into_owned();
                match (attribute.as_deref(), rule.as_deref()) {
                    (Some(attribute), Some(BIT_AND)) => {
                        let Ok(mask) = operand.trim().parse::<i64>() else {
                            return false;
                        };
                        any(attribute, &|bytes| {
                            number(bytes).is_some_and(|flags| flags & mask == mask)
                        })
                    }
                    (Some(attribute), Some(IN_CHAIN))
                        if attribute.eq_ignore_ascii_case("memberOf") =>
                    {
                        self.groups_of(&entry.dn, true)
                            .iter()
                            .any(|group| same_dn(group, &operand))
                    }
                    (Some(attribute), None) => any(attribute, &|bytes| same_value(bytes, value)),
                    _ => false,
                }
            }
        }
    }

    /// Returns the entry reduced to the requested attributes.
    fn project(&self, entry: &Entry, attributes: &[String]) -> Entry {
        if attributes.is_empty() || attributes.iter().any(|name| name == "*") {
            return entry.clone();
        }
        let mut shown = Entry::new(entry.dn.clone());
        for name in attributes {
            let values = self.values_of(entry, name);
            if !values.is_empty() {
                shown.attributes.insert(name.clone(), values);
            }
        }
        shown
    }

    /// Creates the error of an object that does not exist.
    fn not_found(dn: &str) -> Error {
        Error::new(ErrorCode::NotFound, format!("no object `{dn}`")).with_found(dn)
    }
}

impl Directory for MemoryDirectory {
    /// Returns the naming context of the directory.
    fn naming_context(&mut self) -> Result<String> {
        Ok(self.base.clone())
    }

    /// Searches the directory with the request.
    fn search(&mut self, request: &SearchRequest) -> Result<Vec<Entry>> {
        if !request.base.is_empty() && self.position(&request.base).is_none() {
            return Err(Self::not_found(&request.base));
        }
        let node = filter::parse(&request.filter)?;
        let mut found = Vec::new();
        for entry in &self.entries {
            let in_scope = match request.scope {
                Scope::Base => same_dn(&entry.dn, &request.base),
                Scope::OneLevel => {
                    parent(&entry.dn).is_ok_and(|above| same_dn(&above, &request.base))
                }
                Scope::Subtree => request.base.is_empty() || is_within(&entry.dn, &request.base),
            };
            if in_scope && self.evaluate(entry, &node) {
                found.push(self.project(entry, &request.attributes));
            }
            if request
                .limit
                .is_some_and(|limit| u64::try_from(found.len()).is_ok_and(|count| count >= limit))
            {
                break;
            }
        }
        Ok(found)
    }

    /// Adds the object with the attributes.
    fn add(&mut self, dn: &str, attributes: &[(String, Vec<Vec<u8>>)]) -> Result<()> {
        if self.position(dn).is_some() {
            return Err(Error::new(ErrorCode::Exists, format!("`{dn}` exists")).with_found(dn));
        }
        let above = parent(dn)?;
        if !above.is_empty() && self.position(&above).is_none() {
            return Err(Self::not_found(&above));
        }
        let mut entry = Entry::new(dn);
        for (name, values) in attributes {
            entry.attributes.insert(name.clone(), values.clone());
        }
        self.log.push(format!("add {dn}"));
        self.entries.push(entry);
        Ok(())
    }

    /// Modifies the object with the changes.
    fn modify(&mut self, dn: &str, changes: &[Modification]) -> Result<()> {
        let Some(index) = self.position(dn) else {
            return Err(Self::not_found(dn));
        };
        let mut entry = self.entries[index].clone();
        for change in changes {
            let name = change.attribute().to_owned();
            let key = entry
                .attributes
                .keys()
                .find(|existing| existing.eq_ignore_ascii_case(&name))
                .cloned();
            match change {
                Modification::Add(_, values) => {
                    let slot = entry
                        .attributes
                        .entry(key.unwrap_or_else(|| name.clone()))
                        .or_default();
                    for value in values {
                        if slot.iter().any(|held| same_value(held, value)) {
                            return Err(Error::new(
                                ErrorCode::Exists,
                                format!("`{name}` already has the value"),
                            ));
                        }
                        slot.push(value.clone());
                    }
                }
                Modification::Delete(_, values) => {
                    let Some(key) = key else {
                        return Err(Error::new(
                            ErrorCode::NotFound,
                            format!("`{dn}` has no attribute `{name}`"),
                        ));
                    };
                    if values.is_empty() {
                        entry.attributes.shift_remove(&key);
                    } else if let Some(slot) = entry.attributes.get_mut(&key) {
                        for value in values {
                            let Some(at) = slot.iter().position(|held| same_value(held, value))
                            else {
                                return Err(Error::new(
                                    ErrorCode::NotFound,
                                    format!("`{name}` does not have the value"),
                                ));
                            };
                            slot.remove(at);
                        }
                        if slot.is_empty() {
                            entry.attributes.shift_remove(&key);
                        }
                    }
                }
                Modification::Replace(_, values) => {
                    if let Some(key) = key {
                        entry.attributes.shift_remove(&key);
                    }
                    if !values.is_empty() {
                        entry.attributes.insert(name, values.clone());
                    }
                }
            }
        }
        self.log.push(format!("modify {dn}"));
        self.entries[index] = entry;
        Ok(())
    }

    /// Renames or moves the object.
    fn rename(&mut self, dn: &str, new_rdn: &str, new_parent: Option<&str>) -> Result<()> {
        let Some(index) = self.position(dn) else {
            return Err(Self::not_found(dn));
        };
        let above = match new_parent {
            Some(target) => target.to_owned(),
            None => parent(dn)?,
        };
        if !above.is_empty() && self.position(&above).is_none() {
            return Err(Self::not_found(&above));
        }
        let renamed = join(new_rdn, &above);
        if !same_dn(&renamed, dn) && self.position(&renamed).is_some() {
            return Err(Error::new(ErrorCode::Exists, format!("`{renamed}` exists")));
        }
        let old = self.entries[index].dn.clone();
        for entry in &mut self.entries {
            if is_within(&entry.dn, &old) {
                let tail = entry.dn[..entry.dn.len() - old.len()].to_owned();
                entry.dn = format!("{tail}{renamed}");
            }
            if let Some(members) = entry.attributes.get_mut("member") {
                for member in members {
                    let text = String::from_utf8_lossy(member).into_owned();
                    if is_within(&text, &old) {
                        let tail = text[..text.len() - old.len()].to_owned();
                        *member = format!("{tail}{renamed}").into_bytes();
                    }
                }
            }
        }
        self.log.push(format!("rename {dn} -> {renamed}"));
        Ok(())
    }

    /// Deletes the object, with its subtree when requested.
    fn delete(&mut self, dn: &str, subtree: bool) -> Result<()> {
        if self.position(dn).is_none() {
            return Err(Self::not_found(dn));
        }
        let below = self
            .entries
            .iter()
            .filter(|entry| is_within(&entry.dn, dn) && !same_dn(&entry.dn, dn))
            .count();
        if below > 0 && !subtree {
            return Err(Error::new(
                ErrorCode::InUse,
                format!("`{dn}` has {below} objects below it"),
            ));
        }
        self.entries.retain(|entry| !is_within(&entry.dn, dn));
        for entry in &mut self.entries {
            if let Some(members) = entry.attributes.get_mut("member") {
                members.retain(|member| !is_within(&String::from_utf8_lossy(member), dn));
            }
        }
        self.log.push(format!("delete {dn}"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates the directory used by the tests.
    fn directory() -> MemoryDirectory {
        let mut directory = MemoryDirectory::new("DC=corp,DC=example");
        directory.insert(
            Entry::new("OU=Staff,DC=corp,DC=example")
                .with("objectClass", &["top", "organizationalUnit"]),
        );
        directory.insert(
            Entry::new("CN=Alice,OU=Staff,DC=corp,DC=example")
                .with(
                    "objectClass",
                    &["top", "person", "organizationalPerson", "user"],
                )
                .with("sAMAccountName", &["alice"])
                .with("userAccountControl", &["512"]),
        );
        directory.insert(
            Entry::new("CN=Bob,OU=Staff,DC=corp,DC=example")
                .with(
                    "objectClass",
                    &["top", "person", "organizationalPerson", "user"],
                )
                .with("sAMAccountName", &["bob"])
                .with("userAccountControl", &["514"]),
        );
        directory.insert(
            Entry::new("CN=Ops,OU=Staff,DC=corp,DC=example")
                .with("objectClass", &["top", "group"])
                .with("sAMAccountName", &["ops"])
                .with("member", &["CN=Alice,OU=Staff,DC=corp,DC=example"]),
        );
        directory
    }

    /// Returns the distinguished names found by the filter.
    fn found(directory: &mut MemoryDirectory, filter: &str) -> Vec<String> {
        let request = SearchRequest::subtree("DC=corp,DC=example", filter, &["sAMAccountName"]);
        directory
            .search(&request)
            .unwrap()
            .into_iter()
            .map(|entry| entry.dn)
            .collect()
    }

    /// Covers the case: filters select by kind attribute flag and membership.
    #[test]
    fn filters_select_by_kind_attribute_flag_and_membership() {
        let mut dir = directory();
        assert_eq!(found(&mut dir, "(objectCategory=group)").len(), 1);
        assert_eq!(
            found(&mut dir, "(&(objectCategory=person)(sAMAccountName=a*))").len(),
            1
        );
        assert_eq!(
            found(&mut dir, "(userAccountControl:1.2.840.113556.1.4.803:=2)"),
            ["CN=Bob,OU=Staff,DC=corp,DC=example"]
        );
        assert_eq!(
            found(&mut dir, "(memberOf=CN=Ops,OU=Staff,DC=corp,DC=example)"),
            ["CN=Alice,OU=Staff,DC=corp,DC=example"]
        );
    }

    /// Covers the case: nested membership follows groups of groups.
    #[test]
    fn nested_membership_follows_groups_of_groups() {
        let mut dir = directory();
        dir.insert(
            Entry::new("CN=All,OU=Staff,DC=corp,DC=example")
                .with("objectClass", &["top", "group"])
                .with("member", &["CN=Ops,OU=Staff,DC=corp,DC=example"]),
        );
        let direct = found(&mut dir, "(memberOf=CN=All,OU=Staff,DC=corp,DC=example)");
        assert_eq!(direct, ["CN=Ops,OU=Staff,DC=corp,DC=example"]);
        let nested = found(
            &mut dir,
            "(memberOf:1.2.840.113556.1.4.1941:=CN=All,OU=Staff,DC=corp,DC=example)",
        );
        assert_eq!(nested.len(), 2);
    }

    /// Covers the case: the server refuses what a real server refuses.
    #[test]
    fn the_server_refuses_what_a_real_server_refuses() {
        let mut dir = directory();
        let exists = dir
            .add("CN=Alice,OU=Staff,DC=corp,DC=example", &[])
            .unwrap_err();
        assert_eq!(exists.code(), ErrorCode::Exists);
        let orphan = dir
            .add("CN=X,OU=Nowhere,DC=corp,DC=example", &[])
            .unwrap_err();
        assert_eq!(orphan.code(), ErrorCode::NotFound);
        let busy = dir
            .delete("OU=Staff,DC=corp,DC=example", false)
            .unwrap_err();
        assert_eq!(busy.code(), ErrorCode::InUse);
        assert!(dir.delete("OU=Staff,DC=corp,DC=example", true).is_ok());
        assert!(dir.get("CN=Alice,OU=Staff,DC=corp,DC=example").is_none());
    }

    /// Covers the case: a rename moves the subtree and the membership links.
    #[test]
    fn a_rename_moves_the_subtree_and_the_membership_links() {
        let mut dir = directory();
        dir.rename("OU=Staff,DC=corp,DC=example", "OU=People", None)
            .unwrap();
        assert!(dir.get("CN=Alice,OU=People,DC=corp,DC=example").is_some());
        let ops = dir.get("CN=Ops,OU=People,DC=corp,DC=example").unwrap();
        assert_eq!(
            ops.texts("member"),
            ["CN=Alice,OU=People,DC=corp,DC=example"]
        );
    }

    /// Covers the case: modifications apply all or none.
    #[test]
    fn modifications_apply_all_or_none() {
        let mut dir = directory();
        let changes = [
            Modification::Replace("description".to_owned(), vec![b"x".to_vec()]),
            Modification::Delete("mail".to_owned(), Vec::new()),
        ];
        let error = dir
            .modify("CN=Alice,OU=Staff,DC=corp,DC=example", &changes)
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
        let alice = dir.get("CN=Alice,OU=Staff,DC=corp,DC=example").unwrap();
        assert!(alice.text("description").is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
