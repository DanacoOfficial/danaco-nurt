// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/performance.rs
// Responsibility:   The internalBinding('performance') binding: the clock, the milestones and the observer counters.
// Dependencies:     nurt_js, crate::bindings::process_methods, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `performance` binding.
//!
//! What `lib/internal/perf/*` reads from `src/node_perf.cc`:
//!
//! * `now()`: the milliseconds since the start of the process, as a fraction;
//! * `getTimeOrigin()` and `getTimeOriginTimestamp()`: the origin of the clock
//!   (zero) and the wall-clock time of the start of the process in milliseconds
//!   since the epoch;
//! * `milestones`: a `Float64Array` of eight entries in nanoseconds
//!   (`NODE_PERFORMANCE_MILESTONE_*`); `markBootstrapComplete()` stores the time
//!   of the end of the bootstrap;
//! * `observerCounts`: a `Uint32Array` with one counter per entry type;
//! * `constants`: the numbers of the entry types, the milestones and the
//!   garbage collection kinds and flags;
//! * `setupObservers`, `installGarbageCollectionTracking`,
//!   `removeGarbageCollectionTracking`, `notify` and `loopIdleTime`: the engine
//!   reports no garbage collection events, so they store nothing and
//!   `loopIdleTime()` is zero;
//! * `Histogram`, `SlidingWindowHistogram` and `createELDHistogram` exist so that
//!   `lib/internal/histogram.js` loads; creating a histogram fails with
//!   `ERR_METHOD_NOT_IMPLEMENTED`.

use std::time::{SystemTime, UNIX_EPOCH};

use nurt_js::{
    CallInfo, ClassSpec, JsResult, Persistent, Scope, ScopeExt, TypedArrayKind, Value, native_fn,
};

use crate::bindings::process_methods::process_uptime_seconds;
use crate::environment::Environment;
use crate::errors;

const MILESTONE_COUNT: usize = 8;
const ENTRY_TYPE_COUNT: usize = 5;
const MILESTONE_BOOTSTRAP_COMPLETE: usize = 7;

const STATE_KEY: &str = "nurt.node.performance";

struct PerformanceState {
    milestones: Persistent,
}

const CONSTANTS: [(&str, f64); 24] = [
    ("NODE_PERFORMANCE_ENTRY_TYPE_GC", 0.0),
    ("NODE_PERFORMANCE_ENTRY_TYPE_HTTP", 1.0),
    ("NODE_PERFORMANCE_ENTRY_TYPE_HTTP2", 2.0),
    ("NODE_PERFORMANCE_ENTRY_TYPE_NET", 3.0),
    ("NODE_PERFORMANCE_ENTRY_TYPE_DNS", 4.0),
    ("NODE_PERFORMANCE_MILESTONE_TIME_ORIGIN_TIMESTAMP", 0.0),
    ("NODE_PERFORMANCE_MILESTONE_TIME_ORIGIN", 1.0),
    ("NODE_PERFORMANCE_MILESTONE_ENVIRONMENT", 2.0),
    ("NODE_PERFORMANCE_MILESTONE_NODE_START", 3.0),
    ("NODE_PERFORMANCE_MILESTONE_V8_START", 4.0),
    ("NODE_PERFORMANCE_MILESTONE_LOOP_START", 5.0),
    ("NODE_PERFORMANCE_MILESTONE_LOOP_EXIT", 6.0),
    ("NODE_PERFORMANCE_MILESTONE_BOOTSTRAP_COMPLETE", 7.0),
    ("NODE_PERFORMANCE_GC_MAJOR", 4.0),
    ("NODE_PERFORMANCE_GC_MINOR", 1.0),
    ("NODE_PERFORMANCE_GC_INCREMENTAL", 8.0),
    ("NODE_PERFORMANCE_GC_WEAKCB", 16.0),
    ("NODE_PERFORMANCE_GC_FLAGS_NO", 0.0),
    ("NODE_PERFORMANCE_GC_FLAGS_CONSTRUCT_RETAINED", 2.0),
    ("NODE_PERFORMANCE_GC_FLAGS_FORCED", 4.0),
    (
        "NODE_PERFORMANCE_GC_FLAGS_SYNCHRONOUS_PHANTOM_PROCESSING",
        8.0,
    ),
    ("NODE_PERFORMANCE_GC_FLAGS_ALL_AVAILABLE_GARBAGE", 16.0),
    ("NODE_PERFORMANCE_GC_FLAGS_ALL_EXTERNAL_MEMORY", 32.0),
    ("NODE_PERFORMANCE_GC_FLAGS_SCHEDULE_IDLE", 64.0),
];

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    for (name, value) in CONSTANTS {
        scope.set_number(constants, name, value)?;
    }
    scope.set_named(exports, "constants", constants)?;

    let buffer = scope.new_array_buffer(MILESTONE_COUNT * 8)?;
    let milestones = scope.new_typed_array(TypedArrayKind::Float64, buffer, 0, MILESTONE_COUNT)?;
    let origin_micros = wall_clock_micros_at_start();
    let initial = [origin_micros, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, -1.0];
    scope.with_bytes(milestones, &mut |bytes: &mut [u8]| {
        for (slot, value) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(initial) {
            slot.copy_from_slice(&value.to_ne_bytes());
        }
    });
    scope.set_named(exports, "milestones", milestones)?;
    let handle = scope.persist(milestones, 1)?;
    scope.store_host_data(STATE_KEY, PerformanceState { milestones: handle });

    let counts = scope.new_array_buffer(ENTRY_TYPE_COUNT * 4)?;
    let observer_counts =
        scope.new_typed_array(TypedArrayKind::Uint32, counts, 0, ENTRY_TYPE_COUNT)?;
    scope.set_named(exports, "observerCounts", observer_counts)?;

    scope.set_method(exports, "now", 0, now)?;
    scope.set_method(exports, "getTimeOrigin", 0, time_origin)?;
    scope.set_method(exports, "getTimeOriginTimestamp", 0, time_origin_timestamp)?;
    scope.set_method(exports, "markBootstrapComplete", 0, mark_bootstrap_complete)?;
    scope.set_method(exports, "loopIdleTime", 0, loop_idle_time)?;
    for name in [
        "setupObservers",
        "installGarbageCollectionTracking",
        "removeGarbageCollectionTracking",
        "notify",
    ] {
        scope.set_method(exports, name, 1, ignore)?;
    }
    scope.set_method(exports, "createELDHistogram", 1, create_histogram)?;
    for name in ["Histogram", "SlidingWindowHistogram"] {
        let constructor = native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
            Err(errors::method_not_implemented("Histogram"))
        });
        let class = scope.new_class(ClassSpec::new(name, 0, constructor))?;
        scope.set_named(exports, name, class)?;
    }
    Ok(())
}

/// Microseconds since the epoch at the moment the process started.
fn wall_clock_micros_at_start() -> f64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64());
    (now - process_uptime_seconds()) * 1_000_000.0
}

fn now(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(process_uptime_seconds() * 1000.0))
}

fn time_origin(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(0.0))
}

fn time_origin_timestamp(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(wall_clock_micros_at_start() / 1000.0))
}

fn mark_bootstrap_complete(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let state = scope
        .host_data_as::<PerformanceState>(STATE_KEY)
        .ok_or_else(|| errors::invalid_state("the performance binding is not registered"))?;
    if let Some(milestones) = scope.persistent_get(state.milestones) {
        let nanoseconds = process_uptime_seconds() * 1_000_000_000.0;
        scope.with_bytes(milestones, &mut |bytes: &mut [u8]| {
            let at = MILESTONE_BOOTSTRAP_COMPLETE * 8;
            if let Some(slot) = bytes.get_mut(at..at + 8) {
                slot.copy_from_slice(&nanoseconds.to_ne_bytes());
            }
        });
    }
    Ok(scope.undefined())
}

fn loop_idle_time(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(0.0))
}

fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

fn create_histogram(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented("createELDHistogram"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
