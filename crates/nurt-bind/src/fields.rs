// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bind::fields
// Responsibility:   Fields of the typed record kinds, with their types.
// Dependencies:     nurt_contracts, nurt_types
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Fields of the typed record kinds, with their types.
//!
//! Names and types are read from the typed record structures of the
//! contract (`TypedRecord::field_types`), so there is no second list to keep
//! in step. A kind whose structure is not typed has no list, and its fields
//! are not checked.

use std::collections::HashMap;

use nurt_contracts::record::{FieldTypes as KindFields, TypedRecord};
use nurt_contracts::spec::IoSpec;
use nurt_contracts::value::RecordKind;
use nurt_types::ValueType;

use crate::binder::Flow;

/// Types of the fields of the records of a flow, by field name; a field whose
/// type is not one language type, or differs between the kinds of the flow,
/// is absent.
pub(crate) type FieldTypes = HashMap<&'static str, ValueType>;

/// Returns the fields of a record kind with the names of their types, or
/// `None` for a kind without a typed structure.
fn record_fields(kind: &str) -> Option<KindFields> {
    kind.parse::<RecordKind>()
        .ok()
        .and_then(TypedRecord::field_types)
}

/// Returns the fields of every kind of a flow, or `None` when the flow is not
/// a stream of records of typed kinds.
fn flow_kinds(flow: &Flow) -> Option<Vec<KindFields>> {
    let Flow::Records(kinds) = flow else {
        return None;
    };
    kinds
        .iter()
        .map(|kind| match kind {
            IoSpec::Record(name) => record_fields(name),
            _ => None,
        })
        .collect()
}

/// Whether a kind of the flow has fields named by the data, such as the
/// cells of a `row`; its field names are checked when the stage runs.
fn has_open_fields(flow: &Flow) -> bool {
    let Flow::Records(kinds) = flow else {
        return false;
    };
    kinds
        .iter()
        .any(|kind| matches!(kind, IoSpec::Record(name) if name == "row"))
}

/// Returns the fields of the records of a flow: the union of the fields of
/// its kinds, or `None` when one of the kinds has no known fields or has
/// fields named by the data (`row`).
pub(crate) fn flow_fields(flow: &Flow) -> Option<Vec<&'static str>> {
    if has_open_fields(flow) {
        return None;
    }
    let mut fields: Vec<&'static str> = Vec::new();
    for &(name, _) in flow_kinds(flow)?.into_iter().flatten() {
        if !fields.contains(&name) {
            fields.push(name);
        }
    }
    (!fields.is_empty()).then_some(fields)
}

/// Returns the types of the fields of the records of a flow; empty when the
/// kinds of the flow are not known.
pub(crate) fn flow_field_types(flow: &Flow) -> FieldTypes {
    let mut types: HashMap<&'static str, Option<ValueType>> = HashMap::new();
    for &(name, type_name) in flow_kinds(flow).into_iter().flatten().flatten() {
        let ty = type_name.parse::<ValueType>().ok();
        types
            .entry(name)
            .and_modify(|known| {
                if *known != ty {
                    *known = None;
                }
            })
            .or_insert(ty);
    }
    types
        .into_iter()
        .filter_map(|(name, ty)| ty.map(|ty| (name, ty)))
        .collect()
}

/// Fields that a stage adds to the records it passes on without changing
/// their kind, by the canonical name of the stage.
fn added_by(stage: &str) -> &'static [&'static str] {
    match stage {
        "distinct" => &["count"],
        _ => &[],
    }
}

/// Returns the fields added to the records after a stage: the added fields
/// of the stages before it while the kind of the records stays the same, and
/// the fields that the stage itself adds.
pub(crate) fn added_after(
    stage: &str,
    input: &Flow,
    output: &Flow,
    before: &[&'static str],
) -> Vec<&'static str> {
    let mut added: Vec<&'static str> = if input == output {
        before.to_vec()
    } else {
        Vec::new()
    };
    for field in added_by(stage) {
        if !added.contains(field) {
            added.push(field);
        }
    }
    added
}

/// Adds the fields that earlier stages added to the known fields of a flow
/// and their types; a flow without known fields stays unchecked.
pub(crate) fn with_added(
    fields: &mut Option<Vec<&'static str>>,
    types: &mut FieldTypes,
    added: &[&'static str],
) {
    let Some(fields) = fields.as_mut() else {
        return;
    };
    for &field in added {
        if !fields.contains(&field) {
            fields.push(field);
        }
        if field == "count"
            && let Ok(ty) = "int".parse::<ValueType>()
        {
            types.entry(field).or_insert(ty);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates the flow of records of the kinds.
    fn records(kinds: &[&str]) -> Flow {
        Flow::Records(
            kinds
                .iter()
                .map(|kind| IoSpec::Record((*kind).to_owned()))
                .collect(),
        )
    }

    /// Covers the case: reads the fields of an entry.
    #[test]
    fn reads_the_fields_of_an_entry() {
        let fields = record_fields("entry").unwrap();
        for name in ["path", "name", "extension", "type", "size", "modified"] {
            assert!(fields.iter().any(|(field, _)| *field == name), "{name}");
        }
    }

    /// Covers the case: reads the fields of processes and jobs.
    #[test]
    fn reads_the_fields_of_processes_and_jobs() {
        let has = |kind: &str, name: &str| {
            record_fields(kind)
                .unwrap()
                .iter()
                .any(|(field, _)| *field == name)
        };
        assert!(has("process", "memory"));
        assert!(has("job", "exit_code"));
    }

    /// Covers the case: has no fields for an unknown kind.
    #[test]
    fn has_no_fields_for_an_unknown_kind() {
        assert!(record_fields("nothing").is_none());
    }

    /// Covers the case: joins the fields of a flow.
    #[test]
    fn joins_the_fields_of_a_flow() {
        let fields = flow_fields(&records(&["line", "entry"])).unwrap();
        assert!(fields.contains(&"text"));
        assert!(fields.contains(&"size"));
        assert!(flow_fields(&Flow::any()).is_none());
        assert!(flow_fields(&Flow::Start).is_none());
    }

    /// Covers the case: reads the types of the fields of a flow.
    #[test]
    fn reads_the_types_of_the_fields_of_a_flow() {
        let types = flow_field_types(&records(&["entry"]));
        assert_eq!(types["size"], ValueType::Size);
        assert_eq!(types["modified"], ValueType::Instant);
        assert_eq!(types["path"], ValueType::Path);
        assert_eq!(types["name"], ValueType::Text);
    }

    /// Covers the case: omits the fields whose type differs between kinds.
    #[test]
    fn omits_the_fields_whose_type_differs_between_kinds() {
        let entry = flow_field_types(&records(&["entry"]));
        let process = flow_field_types(&records(&["process"]));
        let joined = flow_field_types(&records(&["entry", "process"]));
        for (name, ty) in &entry {
            match process.get(name) {
                Some(other) if other != ty => assert!(!joined.contains_key(name), "{name}"),
                _ => assert_eq!(joined.get(name), Some(ty), "{name}"),
            }
        }
    }

    /// Covers the case: has no checked fields for rows whose cells are named by the data.
    #[test]
    fn has_no_checked_fields_for_rows_whose_cells_are_named_by_the_data() {
        assert!(flow_fields(&records(&["row"])).is_none());
        assert!(flow_fields(&records(&["line", "row"])).is_none());
        assert!(flow_fields(&records(&["line"])).is_some());
    }

    /// Covers the case: has no types without known kinds.
    #[test]
    fn has_no_types_without_known_kinds() {
        assert!(flow_field_types(&Flow::any()).is_empty());
        assert!(flow_field_types(&Flow::Start).is_empty());
        assert!(flow_field_types(&records(&["entry", "nothing"])).is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
