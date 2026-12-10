// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::replacement
// Responsibility:   Measures M1 to M3 of the replacement of bash and PowerShell by Danaco Nurt.
// Dependencies:     classify, corpus, driver, measure, render
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Measures M1 to M3 of the replacement of bash and PowerShell by Danaco Nurt.
//!
//! The measures answer three questions about a built `nurt`:
//!
//! | Measure | Question | Target of the release 0.1.6 |
//! |---|---|---|
//! | M1 | Which share of the commands that agents give to the bash and PowerShell tools runs without a shell? | 100 % |
//! | M2 | How many calls and characters do 30 or more reference tasks need in Nurt compared with bash? | Calls not more than bash, characters at most 70 % |
//! | M3 | Which share of the scripts does `nurt migrate` translate in whole, without `run ["bash", ...]` or `run ["pwsh", ...]`? | 100 % of the repository scripts, at least 90 % of the external scripts |
//!
//! Nothing of the corpus is run. A command or a script is translated with
//! `nurt migrate`, and a Nurt solution of a reference task is only checked
//! with `nurt check -e`. The program `shell-replacement` of this crate runs
//! the measures: `cargo run -p nurt-bench --bin shell-replacement -- --corpus
//! tests/corpus --nurt target/debug/nurt`. The rules are in
//! `docs/conventions/shell-replacement-measures.md`.
//!
//! | Module | Content |
//! |---|---|
//! | [`corpus`] | the corpus files: commands, scripts and reference tasks |
//! | [`classify`] | the class of a statement, a command or a script |
//! | [`driver`] | the calls of `nurt migrate` and `nurt check` |
//! | [`measure`] | the computation of M1, M2 and M3 and the report |
//! | [`render`] | the text and JSON forms of the report |

pub mod classify;
pub mod corpus;
pub mod driver;
pub mod measure;
pub mod render;

pub use classify::{Class, Classifier};
pub use measure::{Options, Report, run};
pub use render::{render_json, render_text};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
