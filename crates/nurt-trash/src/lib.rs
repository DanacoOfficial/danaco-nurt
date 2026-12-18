// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash
// Responsibility:   Operation log of Danaco Nurt.
// Dependencies:     commands, retention, store
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Operation log of Danaco Nurt.
//!
//! Every changing operation is recorded in the log before it takes effect,
//! so that it can be undone individually. The crate implements the log
//! interface defined in `nurt_contracts`: entry manifests, the recording
//! protocol, preservation of previous content, crash recovery, integrity
//! checks, undo and redo, conflict detection and retention by operation count,
//! age and size.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

#[cfg(test)]
#[cfg(unix)]
#[path = "account_test.rs"]
mod account_tests;
pub(crate) mod blob;
pub(crate) mod catalog;
mod commands;
pub(crate) mod conflict;
pub(crate) mod forecast;
pub(crate) mod history;
pub(crate) mod integrity;
pub mod layout;
#[cfg(test)]
#[path = "log_test.rs"]
mod log_tests;
pub mod manifest;
pub(crate) mod merge;
pub(crate) mod overwrite;
pub(crate) mod pin;
pub(crate) mod recovery;
pub mod rescue;
#[cfg(test)]
#[path = "rescue_test.rs"]
mod rescue_tests;
pub(crate) mod retention;
pub mod salvage;
pub(crate) mod seq;
pub(crate) mod session;
pub(crate) mod staging;
pub(crate) mod standing;
pub mod store;
/// Serves only the performance tests.
#[cfg(feature = "testing")]
#[doc(hidden)]
#[path = "support_test.rs"]
pub mod testing;
pub(crate) mod tx;
pub(crate) mod undo;
pub mod volumes;

pub use commands::register;
pub use rescue::RescuedItem;
pub use retention::resolve::ConfiguredLimits;
pub use store::{Log, LogBuilder};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
