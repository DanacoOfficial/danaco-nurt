// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::service_link
// Responsibility:   Link of the schedule commands to the background service, registered by the embedding application.
// Dependencies:     nurt_sched
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Link of the schedule commands to the background service, registered by
//! the embedding application.
//!
//! The schedule commands reach the service of the account through an
//! `Arc<dyn ServiceLink>` in the execution context. The client of the control
//! channel lives in the crate of the service, which the engine does not
//! depend on, so an application that has it registers a factory once with
//! [`register_service_link`]; the engine then adds a link for the state
//! directory of every execution context. The link detects the service as
//! `host` does: a fresh heartbeat file and an answer on the control socket.
//! Without a registered factory the schedule commands see no service.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use nurt_sched::module::ServiceLink;

/// Factory of the link: the state directory and the age after which a
/// heartbeat is stale (`space.heartbeat_max_age_ms`).
type Factory = dyn Fn(&Path, Duration) -> Arc<dyn ServiceLink> + Send + Sync;

static FACTORY: OnceLock<Box<Factory>> = OnceLock::new();

/// Registers the factory of the link to the background service. Only the
/// first registration of a process takes effect; the function returns whether
/// this one did.
pub fn register_service_link<F>(factory: F) -> bool
where
    F: Fn(&Path, Duration) -> Arc<dyn ServiceLink> + Send + Sync + 'static,
{
    FACTORY.set(Box::new(factory)).is_ok()
}

/// The link for `state_dir`, when a factory is registered.
pub(crate) fn link_for(state_dir: &Path, max_age: Duration) -> Option<Arc<dyn ServiceLink>> {
    FACTORY.get().map(|factory| factory(state_dir, max_age))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
