// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core
// Responsibility:   Engine facade of Danaco Nurt.
// Dependencies:     elevation, engine, error, events, frontend, language, nurt_catalog, nurt_plan
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Engine facade of Danaco Nurt.
//!
//! [`Engine`] is the single Rust interface of the program: the C interface,
//! the protocol server, the command line interface and the integrations call
//! it. The engine owns the configuration assembled from seven levels
//! ([`config`]), the sessions of callers ([`session`]), kept pages of results
//! ([`cursor`]), correction candidates ([`candidates`]), the read cache
//! ([`readcache`]) and the state directory ([`state`]). It plans programs
//! against the command registry ([`registry`]), reaches the language through
//! [`Frontend`] and delivers execution events through [`EventListener`].

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod answer;
mod ask;
mod auto_accept;
mod builtin;
pub mod candidates;
pub mod config;
pub mod context;
mod context_fill;
mod context_stage;
pub mod continuation;
pub mod cursor;
mod defaults;
mod elevated;
pub mod elevation;
pub mod engine;
pub mod error;
pub mod events;
#[cfg(feature = "extensions")]
mod extensions;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod form_candidates;
pub mod frontend;
mod imports;
mod insight;
pub mod intent;
pub mod inverse;
#[cfg(feature = "language")]
pub mod language;
mod log_setup;
mod natural_language;
pub mod paths;
pub mod readcache;
mod recipe;
mod refusal;
pub mod registry;
mod scope_notice;
#[cfg(feature = "schedule")]
pub mod service_link;
pub mod session;
mod shell_notice;
pub mod state;
pub mod system;
mod system_services;
pub mod timing;

pub use elevation::{AccountLog, ElevatedEnvelope, ElevatedOwner, parse_envelope, verify_owner};
#[cfg(feature = "schedule")]
pub use engine::ScheduledRuns;
pub use engine::{CheckReport, Engine, EngineConfig, EngineInfo, ExecHandle, Formats};
pub use error::EngineError;
pub use events::{DeliveredEvent, EventBody, EventListener, Lifecycle};
pub use frontend::{Compiled, Corrected, Frontend, UnavailableFrontend};
#[cfg(feature = "language")]
pub use language::LanguageFrontend;
pub use nurt_catalog::CatalogQuery;
pub use nurt_plan::CheckSummary;
pub use nurt_proc::interrupts::{Listener as SignalListener, listen as listen_for_signals};
pub use nurt_proc::{
    Replacement, Supervision, SupervisorCommand, allow_replacement, take_replacement, terminal,
};
pub use nurt_sys::stdin::reserve_for_protocol as reserve_standard_input;
#[cfg(feature = "schedule")]
pub use service_link::register_service_link;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
