// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::suite
// Responsibility:   Timing suites that compare JavaScript engines, Node.js layers and package managers.
// Dependencies:     definition, expand, steps, measure, compare
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Timing suites that compare JavaScript engines, Node.js layers and package
//! managers.
//!
//! The agent benchmark of this crate measures the success of a tool in an
//! agent loop. A suite measures time: it starts the same command line with
//! several programs (the subjects), repeats it, and compares the median times
//! with limits (the gates). The suites `js-startup`, `js-compute` and
//! `npm-install` are in `bench/suites/`; the procedure that uses them is in
//! `docs/guides/node-engine-benchmark.md`.
//!
//! | Module | Content |
//! |---|---|
//! | [`definition`] | suite files `nurt-bench-suite/1` and subject files `nurt-bench-subjects/1` |
//! | [`expand`] | placeholders of command lines and paths |
//! | [`steps`] | preparation steps: run, download with SHA-256, remove, copy, assemble |
//! | [`measure`] | timed runs and result files `nurt-bench-suite-result/1` |
//! | [`compare`] | gate files `nurt-bench-gates/1`, fact files `nurt-bench-facts/1` and the report |

pub mod compare;
pub mod definition;
pub mod expand;
pub mod measure;
pub mod steps;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
