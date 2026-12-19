// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::store::retention
// Responsibility:   The retention of the layers: which layers the store removes on its own.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The retention of the layers: which layers the store removes on its own.
//!
//! | Key | Layers removed |
//! |---|---|
//! | `sandbox.retention` | committed, discarded, failed and lost layers that ended longer ago |
//! | `sandbox.pending_max_age` | pending and partly committed layers created longer ago |
//! | `sandbox.max_layers` | the oldest ended layers above the number |
//! | `sandbox.store_max_size` | the oldest ended layers above the size of the store |
//!
//! A layer that a process holds and a damaged layer are never removed here:
//! a damaged layer stays for `sandbox.discard`.

use std::time::Duration;

use nurt_contracts::config::SandboxConfig;
use nurt_contracts::error::Result;

use super::{LayerManifest, LayerState, Store};

/// The limits of the retention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention {
    /// The key `sandbox.retention`.
    pub retention: Duration,
    /// The key `sandbox.pending_max_age`.
    pub pending_max_age: Duration,
    /// The key `sandbox.max_layers`.
    pub max_layers: u32,
    /// The key `sandbox.store_max_size`, in bytes.
    pub store_max_size: u64,
}

impl Retention {
    /// The limits of the configuration `config`.
    #[must_use]
    pub fn from_config(config: &SandboxConfig) -> Self {
        Self {
            retention: Duration::from_millis(config.retention.as_millis()),
            pending_max_age: Duration::from_millis(config.pending_max_age.as_millis()),
            max_layers: config.max_layers,
            store_max_size: config.store_max_size.bytes(),
        }
    }
}

/// Nanoseconds of `duration`, saturated.
fn duration_nanos(duration: Duration) -> i64 {
    i64::try_from(duration.as_nanos()).unwrap_or(i64::MAX)
}

/// A layer that the retention considers.
struct Candidate {
    manifest: LayerManifest,
    state: LayerState,
    bytes: u64,
}

impl Candidate {
    /// The time from which the age of the layer counts.
    fn since(&self) -> i64 {
        self.manifest.finished_ns.unwrap_or(self.manifest.created_ns)
    }

    /// Whether the retention may remove the layer.
    fn ended(&self) -> bool {
        self.state.is_final()
    }
}

/// Removes the layers of `store` that the limits `limits` no longer keep at
/// the time `now_ns` and returns their identifiers, the oldest first.
///
/// Fails with `E_IO` or `E_PERMISSION` when the store cannot be read or a
/// layer cannot be removed.
pub fn prune(store: &Store, limits: &Retention, now_ns: i64) -> Result<Vec<String>> {
    let mut candidates: Vec<Candidate> = Vec::new();
    for id in store.ids()? {
        let Ok(manifest) = store.read(&id) else {
            continue;
        };
        let state = store.effective_state(&manifest);
        if state.is_active() {
            continue;
        }
        let bytes = store.size(&id);
        candidates.push(Candidate {
            manifest,
            state,
            bytes,
        });
    }
    candidates.sort_by_key(Candidate::since);
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    for candidate in candidates {
        let age = now_ns.saturating_sub(candidate.since());
        let expired = if candidate.ended() {
            age > duration_nanos(limits.retention)
        } else {
            now_ns.saturating_sub(candidate.manifest.created_ns) > duration_nanos(limits.pending_max_age)
        };
        if expired {
            store.remove(&candidate.manifest.id)?;
            removed.push(candidate.manifest.id);
        } else {
            kept.push(candidate);
        }
    }
    let mut count = store.ids()?.len();
    let mut total: u64 = kept.iter().map(|candidate| candidate.bytes).sum();
    let limit = usize::try_from(limits.max_layers).unwrap_or(usize::MAX);
    for candidate in kept.into_iter().filter(Candidate::ended) {
        if count <= limit && total <= limits.store_max_size {
            break;
        }
        store.remove(&candidate.manifest.id)?;
        count = count.saturating_sub(1);
        total = total.saturating_sub(candidate.bytes);
        removed.push(candidate.manifest.id);
    }
    Ok(removed)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
