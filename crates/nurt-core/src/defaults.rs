// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::defaults
// Responsibility:   Parameters of changing commands that took their default and whose default decides the effect.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parameters of changing commands that took their default and whose default
//! decides the effect.
//!
//! The catalog marks such a parameter with `report_default` (`write mode`,
//! `run cwd`, `copy on_conflict`). When a program does not give it, the report
//! lists the value it took, so that a caller who did not write `mode:` learns
//! that `write` created the file and would not have replaced it.

use nurt_contracts::bound::{BoundArg, BoundDocument, BoundExpr, BoundHead, BoundStage};
use nurt_contracts::kinds::EffectKind;
use nurt_contracts::report::DefaultedParam;

use crate::engine::{Engine, nested_pipelines};

impl Engine {
    /// The parameters of the changing commands of a bound program that took a
    /// default which decides the effect, in program order, without repeats.
    pub(crate) fn defaulted_params(&self, bound: &BoundDocument) -> Vec<DefaultedParam> {
        let mut pipelines = Vec::new();
        nested_pipelines(&bound.program.statements, &mut pipelines);
        let mut found: Vec<DefaultedParam> = Vec::new();
        for pipeline in pipelines {
            let head = match &pipeline.head {
                BoundHead::Stage(stage) => Some(stage),
                _ => None,
            };
            for stage in head.into_iter().chain(&pipeline.stages) {
                self.defaulted_in(stage, &mut found);
            }
        }
        found
    }

    /// Collects the parameters of the stage that took their default value.
    fn defaulted_in(&self, stage: &BoundStage, found: &mut Vec<DefaultedParam>) {
        if stage.effect == EffectKind::Read {
            return;
        }
        let Some(spec) = self.inner.registry.command(&stage.name) else {
            return;
        };
        for arg in stage.args.iter().filter(|arg| arg.default) {
            let reported = spec
                .param(&arg.name)
                .is_some_and(|param| param.report_default);
            let Some(value) = value_text(arg).filter(|_| reported) else {
                continue;
            };
            let given = DefaultedParam {
                command: stage.name.clone(),
                param: arg.name.clone(),
                value,
            };
            if !found.contains(&given) {
                found.push(given);
            }
        }
    }
}

/// Text of the value of a bound argument; `None` for a value that is not
/// plain text.
pub(crate) fn value_text(arg: &BoundArg) -> Option<String> {
    match &arg.value {
        BoundExpr::Enum { v } | BoundExpr::Text { v } | BoundExpr::Path { v } => Some(v.clone()),
        BoundExpr::Bool { v } => Some(v.to_string()),
        BoundExpr::Int { v } => Some(v.to_string()),
        _ => None,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
