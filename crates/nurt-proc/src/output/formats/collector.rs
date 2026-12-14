// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::collector
// Responsibility:   Offers each line of the output to the recognisers of the known tools and chooses the tool with the most findings.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Offers each line of the output to the recognisers of the known tools.

use nurt_contracts::record::ExecDiagnostics;

use super::{Tally, cargo, cargo_tests, eslint, gcc, git, go, make, mypy, npm, pytest, ruff, tsc};

/// Counts of the known tools, one tally for each.
#[derive(Debug, Default)]
struct Tallies {
    cargo: Tally,
    pytest: Tally,
    mypy: Tally,
    ruff: Tally,
    tsc: Tally,
    eslint: Tally,
    npm: Tally,
    gcc: Tally,
    make: Tally,
    git: Tally,
    go: Tally,
}

impl Tallies {
    /// The tallies with the names of their tools, in the order in which a tie
    /// of findings is decided.
    fn named(self) -> [(&'static str, Tally); 11] {
        [
            ("cargo", self.cargo),
            ("pytest", self.pytest),
            ("mypy", self.mypy),
            ("ruff", self.ruff),
            ("tsc", self.tsc),
            ("eslint", self.eslint),
            ("npm", self.npm),
            ("gcc", self.gcc),
            ("make", self.make),
            ("git", self.git),
            ("go", self.go),
        ]
    }
}

/// Collects errors and warnings from the lines of the output.
#[derive(Debug, Default)]
pub(in super::super) struct Collector {
    tallies: Tallies,
    cargo: cargo::State,
    cargo_tests: cargo_tests::State,
    pytest: pytest::State,
    eslint: eslint::State,
    npm: npm::State,
    make: make::State,
    go: go::State,
}

impl Collector {
    /// Looks at one cleaned line.
    pub(in super::super) fn observe(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        let tallies = &mut self.tallies;
        let _ = git::observe(&mut tallies.git, line)
            || cargo::observe(&mut self.cargo, &mut tallies.cargo, line)
            || cargo_tests::observe(&mut self.cargo_tests, &mut tallies.cargo, line)
            || mypy::observe(&mut tallies.mypy, line)
            || ruff::observe(&mut tallies.ruff, line)
            || pytest::observe(&mut self.pytest, &mut tallies.pytest, line)
            || tsc::observe(&mut tallies.tsc, line)
            || eslint::observe(&mut self.eslint, &mut tallies.eslint, line)
            || npm::observe(&mut self.npm, &mut tallies.npm, line)
            || gcc::observe(&mut tallies.gcc, line)
            || make::observe(&mut self.make, &mut tallies.make, line)
            || go::observe(&mut self.go, &mut tallies.go, line);
    }

    /// The numbers and the first errors of the tool with the most findings,
    /// or `None` when no known format was seen.
    pub(in super::super) fn finish(mut self) -> Option<ExecDiagnostics> {
        cargo::finish(&mut self.cargo, &mut self.tallies.cargo);
        cargo_tests::finish(&mut self.cargo_tests, &mut self.tallies.cargo);
        pytest::finish(&mut self.pytest, &mut self.tallies.pytest);
        npm::finish(&mut self.npm, &mut self.tallies.npm);
        make::finish(&mut self.make, &mut self.tallies.make);
        go::finish(&mut self.go, &mut self.tallies.go);
        let mut best: Option<(&'static str, Tally)> = None;
        for (name, tally) in self.tallies.named() {
            let better = best.as_ref().is_none_or(|(_, held)| {
                tally.errors + tally.warnings > held.errors + held.warnings
            });
            if tally.seen && better {
                best = Some((name, tally));
            }
        }
        best.map(|(name, tally)| tally.into_diagnostics(name))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
