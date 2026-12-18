// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::critical
// Responsibility:   The commands that need an approval whatever their targets.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands that need an approval whatever their targets.
//!
//! An approval is kept only for the six commands of the list approved by
//! Danaco Official. The list names each command with the condition on its
//! arguments; every other command, also one that the catalog marks external
//! or irreversible, runs without an approval and its result shows what cannot
//! be undone.

use nurt_contracts::bound::{BoundExpr, BoundStage};

/// The condition on the bound arguments of a command that needs an approval.
type Condition = fn(&BoundStage) -> bool;

/// The commands that need an approval, each with the condition on its bound
/// arguments.
const CRITICAL: &[(&str, Condition)] = &[
    ("git.push", rewrites_the_remote),
    ("disks.format", always),
    ("disks.partition", always),
    ("directory.remove", always),
    ("power.shutdown", always),
    ("erase", always),
];

/// The name of the command of `stage` when the list holds it and its
/// arguments meet the condition of the list.
pub(crate) fn command_of(stage: &BoundStage) -> Option<&str> {
    CRITICAL
        .iter()
        .find(|(name, condition)| *name == stage.name && condition(stage))
        .map(|_| stage.name.as_str())
}

/// The condition of a command that needs an approval in every call.
fn always(_: &BoundStage) -> bool {
    true
}

/// Whether a push overwrites or deletes history of the remote: `force` set to
/// `true`, `yes` or `lease`, `force_with_lease` given, `delete: true`, or a
/// refspec of `branch` that forces (`+main`) or deletes (`:main`).
fn rewrites_the_remote(stage: &BoundStage) -> bool {
    stage
        .args
        .iter()
        .any(|arg| match (arg.name.as_str(), &arg.value) {
            ("force" | "delete", BoundExpr::Bool { v }) => *v,
            ("force", BoundExpr::Enum { v }) => v != "no",
            ("force_with_lease", value) => !arg.default && *value != BoundExpr::Null,
            ("branch", value) => rewriting_refspec(value),
            _ => false,
        })
}

/// Whether a refspec, or one refspec of a list, forces an update (`+src` or
/// `+src:dst`) or deletes a remote reference (`:dst`).
fn rewriting_refspec(value: &BoundExpr) -> bool {
    match value {
        BoundExpr::Text { v } => {
            let refspec = v.trim();
            refspec.starts_with('+') || refspec.starts_with(':')
        }
        BoundExpr::List { items } => items.iter().any(rewriting_refspec),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::bound::{BoundArg, Phase};
    use nurt_contracts::kinds::EffectKind;

    use super::*;

    /// A bound stage of `name` with the arguments `args`.
    fn stage(name: &str, args: Vec<(&str, BoundExpr)>) -> BoundStage {
        let args = args
            .into_iter()
            .map(|(name, value)| BoundArg {
                name: name.to_owned(),
                value,
                default: false,
                span: None,
            })
            .collect();
        BoundStage {
            name: name.to_owned(),
            effect: EffectKind::External,
            phase: Phase::Mutate,
            waits: false,
            args,
            span: None,
        }
    }

    /// A command of the list without a condition needs an approval in every
    /// call; a command outside the list needs none.
    #[test]
    fn a_listed_command_needs_an_approval_always() {
        assert_eq!(
            command_of(&stage("disks.format", vec![])),
            Some("disks.format")
        );
        assert_eq!(
            command_of(&stage("power.shutdown", vec![])),
            Some("power.shutdown")
        );
        assert_eq!(command_of(&stage("erase", vec![])), Some("erase"));
        assert_eq!(command_of(&stage("remove", vec![])), None);
        assert_eq!(command_of(&stage("power.restart", vec![])), None);
        assert_eq!(command_of(&stage("trash.purge", vec![])), None);
    }

    /// A push needs an approval only with `force`, `force_with_lease`,
    /// `delete` or a refspec that forces or deletes.
    #[test]
    fn a_push_needs_an_approval_only_when_it_rewrites_the_remote() {
        let push = |args| command_of(&stage("git.push", args)).is_some();
        assert!(!push(vec![("force", BoundExpr::Bool { v: false })]));
        assert!(!push(vec![(
            "force",
            BoundExpr::Enum { v: "no".to_owned() }
        )]));
        assert!(push(vec![("force", BoundExpr::Bool { v: true })]));
        assert!(push(vec![(
            "force",
            BoundExpr::Enum {
                v: "lease".to_owned()
            }
        )]));
        assert!(push(vec![("delete", BoundExpr::Bool { v: true })]));
        assert!(push(vec![(
            "force_with_lease",
            BoundExpr::Text {
                v: "abc".to_owned()
            }
        )]));
        let branch = |refspec: &str| {
            push(vec![(
                "branch",
                BoundExpr::Text {
                    v: refspec.to_owned(),
                },
            )])
        };
        assert!(branch("+main"));
        assert!(branch(":main"));
        assert!(branch("+main:release"));
        assert!(!branch("main"));
        assert!(!branch("main:release"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
