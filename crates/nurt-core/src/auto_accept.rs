// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::auto_accept
// Responsibility:   Ambiguous programs that run on their own when only the letter case of command names differs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Ambiguous programs that run on their own when only the letter case of
//! command names differs.
//!
//! With `correction.auto_accept = case_only`, an `E_AMBIGUOUS` whose only
//! candidate differs from the program by the letter case of command names
//! runs as that candidate, and the report names the correction.

use nurt_contracts::config::AutoAccept;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_contracts::report::Correction;

use crate::engine::{Engine, Prepared, request_config};
use crate::frontend::Compiled;

/// Rule of the correction that writes a name in lower case.
const CASE_RULE: &str = "L03";

impl Engine {
    /// Compiles the only candidate of an `E_AMBIGUOUS` when
    /// `correction.auto_accept` is `case_only` and the candidate differs from
    /// the program by the letter case of command names and by nothing else.
    /// Returns `None` otherwise, and the error stands.
    pub(crate) fn auto_accept_case(
        &self,
        error: &Error,
        text: &str,
        variant: Option<SyntaxVariant>,
        prepared: &Prepared,
    ) -> Option<Compiled> {
        let config = request_config(prepared);
        if config.correction.auto_accept != AutoAccept::CaseOnly
            || error.code() != ErrorCode::Ambiguous
        {
            return None;
        }
        let [only] = error.candidates.as_slice() else {
            return None;
        };
        let candidate = only.program.as_str();
        let corrections = self.case_corrections(text, candidate, variant, &config)?;
        let mut compiled = self
            .inner
            .frontend
            .compile(candidate, variant, &config)
            .ok()?;
        if !compiled.corrections.is_empty() {
            return None;
        }
        compiled.corrections = corrections;
        compiled.ran = Some(candidate.to_owned());
        Some(compiled)
    }

    /// The corrections of `text` when they are all case changes of command
    /// names and the corrected program is `candidate`.
    fn case_corrections(
        &self,
        text: &str,
        candidate: &str,
        variant: Option<SyntaxVariant>,
        config: &nurt_contracts::config::Config,
    ) -> Option<Vec<Correction>> {
        let mut loose = config.clone();
        loose.correction.max_read = u32::MAX;
        loose.correction.max_effect = u32::MAX;
        let corrected = self.inner.frontend.correct(text, variant, &loose).ok()?;
        let only_case = !corrected.corrections.is_empty()
            && corrected.corrections.iter().all(|correction| {
                correction.rule == CASE_RULE && correction.kind.as_deref() == Some("command")
            });
        (only_case && corrected.ran.as_deref() == Some(candidate)).then_some(corrected.corrections)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
