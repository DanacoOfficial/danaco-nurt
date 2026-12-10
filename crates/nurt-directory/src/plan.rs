// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::plan
// Responsibility:   The plan of a changing directory command: operations, recorded states and the application of the operations.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The plan of a changing directory command: operations, recorded states and
//! the application of the operations.
//!
//! A command reads the directory, decides which operations are needed and
//! returns a [`Plan`]; a preview shows the plan, an execution applies it
//! with [`apply`]. The plan also carries the states that the log records
//! (`before` and `after` of every target), from which [`crate::undo`] derives
//! the program that undoes the change.

use nurt_contracts::error::Result;

use crate::model::{Directory, Modification};

/// Prefix of the targets of the changes that directory commands record.
pub const TARGET_PREFIX: &str = "directory:";

/// One operation on the directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    /// Creates an object.
    Add {
        /// Distinguished name of the new object.
        dn: String,
        /// Attributes with their values.
        attributes: Vec<(String, Vec<Vec<u8>>)>,
    },
    /// Changes attributes of an object.
    Modify {
        /// Distinguished name of the object.
        dn: String,
        /// The changes, applied all or none.
        changes: Vec<Modification>,
    },
    /// Renames or moves an object.
    Rename {
        /// Distinguished name of the object.
        dn: String,
        /// New relative name, such as `CN=Alice`.
        rdn: String,
        /// New parent when the object moves.
        parent: Option<String>,
    },
    /// Deletes an object.
    Delete {
        /// Distinguished name of the object.
        dn: String,
        /// Delete the objects below it too.
        subtree: bool,
    },
}

impl Operation {
    /// A short description for a preview: `add <dn>`, `modify <dn>`.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Add { dn, .. } => format!("add {dn}"),
            Self::Modify { dn, changes } => {
                let names: Vec<&str> = changes.iter().map(Modification::attribute).collect();
                format!("modify {dn}: {}", names.join(", "))
            }
            Self::Rename { dn, rdn, parent } => match parent {
                Some(parent) => format!("move {dn} to {rdn},{parent}"),
                None => format!("rename {dn} to {rdn}"),
            },
            Self::Delete { dn, subtree } => {
                if *subtree {
                    format!("delete {dn} and everything below it")
                } else {
                    format!("delete {dn}")
                }
            }
        }
    }
}

/// State of one target before and after the change; `None` stands for a
/// target that does not exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    /// Target, such as `directory:CN=Alice,DC=corp`.
    pub target: String,
    /// State before the change.
    pub before: Option<String>,
    /// State after the change.
    pub after: Option<String>,
}

impl State {
    /// A state change of `target`.
    #[must_use]
    pub fn new(target: impl Into<String>, before: Option<String>, after: Option<String>) -> Self {
        Self {
            target: target.into(),
            before,
            after,
        }
    }
}

/// What a changing command will do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Operations, applied in order.
    pub operations: Vec<Operation>,
    /// States that the log records.
    pub states: Vec<State>,
    /// The reason when the change cannot be undone.
    pub irreversible: Option<String>,
    /// The directory already has the requested state; nothing runs.
    pub unchanged: Option<String>,
    /// Remarks for the preview, such as the number of objects below an
    /// object that is deleted.
    pub notes: Vec<String>,
}

impl Plan {
    /// A plan that does nothing because the directory already has the
    /// requested state.
    #[must_use]
    pub fn unchanged(reason: impl Into<String>) -> Self {
        Self {
            unchanged: Some(reason.into()),
            ..Self::default()
        }
    }
}

/// Applies the operations of the plan in order.
///
/// # Errors
///
/// The error of the first operation that fails; it states whether an earlier
/// operation of the plan was already applied.
pub fn apply(directory: &mut dyn Directory, plan: &Plan) -> Result<()> {
    for (done, operation) in plan.operations.iter().enumerate() {
        let result = match operation {
            Operation::Add { dn, attributes } => directory.add(dn, attributes),
            Operation::Modify { dn, changes } => directory.modify(dn, changes),
            Operation::Rename { dn, rdn, parent } => directory.rename(dn, rdn, parent.as_deref()),
            Operation::Delete { dn, subtree } => directory.delete(dn, *subtree),
        };
        result.map_err(|error| error.with_effect_applied(done > 0))?;
    }
    Ok(())
}

/// The state document of the attributes of an object: the distinguished name
/// and the values of the attributes, `null` for an attribute without value.
///
/// ```
/// use nurt_directory::plan::attributes_state;
///
/// let text = attributes_state(
///     "CN=a,DC=b",
///     &[
///         ("mail".to_owned(), Some(vec!["a@b".to_owned()])),
///         ("title".to_owned(), None),
///     ],
/// );
/// assert_eq!(text, r#"{"dn":"CN=a,DC=b","attributes":{"mail":["a@b"],"title":null}}"#);
/// ```
/// The example shows the use of `attributes_state`.
#[must_use]
pub fn attributes_state(dn: &str, attributes: &[(String, Option<Vec<String>>)]) -> String {
    let mut map = serde_json::Map::new();
    for (name, values) in attributes {
        let value = values.as_ref().map_or(serde_json::Value::Null, |items| {
            serde_json::Value::from(items.clone())
        });
        map.insert(name.clone(), value);
    }
    let mut document = serde_json::Map::new();
    document.insert("dn".to_owned(), serde_json::Value::from(dn));
    document.insert("attributes".to_owned(), serde_json::Value::Object(map));
    serde_json::Value::Object(document).to_string()
}

/// The target of the change of an object: `directory:<dn>`.
///
/// ```
/// use nurt_directory::plan::object_target;
///
/// assert_eq!(object_target("CN=a,DC=b"), "directory:CN=a,DC=b");
/// ```
/// The example shows the use of `object_target`.
#[must_use]
pub fn object_target(dn: &str) -> String {
    format!("{TARGET_PREFIX}{dn}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryDirectory;
    use crate::model::Entry;
    use nurt_contracts::error::ErrorCode;

    /// Covers the case: operations describe themselves.
    #[test]
    fn operations_describe_themselves() {
        let add = Operation::Add {
            dn: "CN=a,DC=b".to_owned(),
            attributes: Vec::new(),
        };
        assert_eq!(add.describe(), "add CN=a,DC=b");
        let moved = Operation::Rename {
            dn: "CN=a,DC=b".to_owned(),
            rdn: "CN=c".to_owned(),
            parent: Some("OU=d,DC=b".to_owned()),
        };
        assert_eq!(moved.describe(), "move CN=a,DC=b to CN=c,OU=d,DC=b");
    }

    /// Covers the case: a failure after a first operation says the change was applied.
    #[test]
    fn a_failure_after_a_first_operation_says_the_change_was_applied() {
        let mut directory = MemoryDirectory::new("DC=b");
        directory.insert(Entry::new("CN=a,DC=b"));
        let plan = Plan {
            operations: vec![
                Operation::Modify {
                    dn: "CN=a,DC=b".to_owned(),
                    changes: vec![Modification::Replace(
                        "title".to_owned(),
                        vec![b"x".to_vec()],
                    )],
                },
                Operation::Delete {
                    dn: "CN=missing,DC=b".to_owned(),
                    subtree: false,
                },
            ],
            ..Plan::default()
        };
        let error = apply(&mut directory, &plan).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
        assert!(error.data().effect_applied);
        assert_eq!(
            directory.get("CN=a,DC=b").unwrap().text("title").unwrap(),
            "x"
        );
    }

    /// Covers the case: the state document keeps the order of the attributes.
    #[test]
    fn the_state_document_keeps_the_order_of_the_attributes() {
        let text = attributes_state(
            "CN=a,DC=b",
            &[("z".to_owned(), None), ("a".to_owned(), Some(Vec::new()))],
        );
        assert_eq!(text, r#"{"dn":"CN=a,DC=b","attributes":{"z":null,"a":[]}}"#);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
