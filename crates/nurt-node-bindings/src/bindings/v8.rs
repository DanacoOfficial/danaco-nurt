// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/v8.rs
// Responsibility:   The internalBinding('v8') binding: heap statistics buffers, version tag and the profiling stubs.
// Dependencies:     nurt_js, crate::bindings::process_methods, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `v8` binding.
//!
//! `lib/v8.js`, `lib/internal/v8/heap_profile.js` and `lib/internal/v8/cpu_profiler.js`
//! read this binding. The engine keeps no V8 heap, so the binding reports the
//! figure that the process memory probe provides and leaves the rest at zero.
//!
//! * `heapStatisticsBuffer`, `heapCodeStatisticsBuffer` and
//!   `heapSpaceStatisticsBuffer` are `Float64Array`s that the `update*` functions
//!   fill. `kHeapSpaces` is empty, so `v8.getHeapSpaceStatistics()` returns an
//!   empty array.
//! * `cachedDataVersionTag` is a stable FNV-1a tag of the engine build.
//! * `setFlagsFromString`, `setHeapSnapshotNearHeapLimit` and
//!   `setHeapProfileNearHeapLimit` accept their arguments and do nothing.
//! * `isStringOneByteRepresentation` answers whether the string fits Latin-1.
//! * `getCppHeapStatistics` returns zeroed figures.
//! * CPU and heap profiling (`startCpuProfile`, `stopCpuProfile`,
//!   `startHeapProfile`, `stopHeapProfile`) fail with
//!   `ERR_FEATURE_UNAVAILABLE_ON_PLATFORM`.
//! * `GCProfiler` is a class whose `stop()` returns an empty profile.

use nurt_js::{
    CallInfo, ClassSpec, JsResult, MemberSpec, Persistent, Scope, ScopeExt, TypedArrayKind, Value,
    native_fn,
};

use crate::bindings::process_methods::{MEMORY_PROBE_HOST_KEY, MemoryProbe};
use crate::environment::Environment;
use crate::errors;

/// Host-data key of the three heap-statistics buffers.
const V8_STATE_KEY: &str = "nurt.node.v8_buffers";
/// Length of `heapStatisticsBuffer` in `f64` elements.
const STATS_LEN: usize = 15;
/// Length of `heapSpaceStatisticsBuffer` in `f64` elements.
const SPACE_LEN: usize = 4;
/// Length of `heapCodeStatisticsBuffer` in `f64` elements.
const CODE_LEN: usize = 4;

/// Persistent handles to the statistics buffers of a runtime. The space and
/// code buffers are only held, because every figure they report stays zero.
struct V8State {
    stats: Persistent,
    _space: Persistent,
    _code: Persistent,
}

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    // The statistics buffers.
    let stats = make_f64_array(scope, STATS_LEN)?;
    let space = make_f64_array(scope, SPACE_LEN)?;
    let code = make_f64_array(scope, CODE_LEN)?;
    let state = V8State {
        stats: scope.persist(stats, 1)?,
        _space: scope.persist(space, 1)?,
        _code: scope.persist(code, 1)?,
    };
    scope.store_host_data(V8_STATE_KEY, state);
    scope.set_named(exports, "heapStatisticsBuffer", stats)?;
    scope.set_named(exports, "heapSpaceStatisticsBuffer", space)?;
    scope.set_named(exports, "heapCodeStatisticsBuffer", code)?;

    // The indices into the statistics buffers, in Node order.
    for (name, index) in [
        ("kTotalHeapSizeIndex", 0.0),
        ("kTotalHeapSizeExecutableIndex", 1.0),
        ("kTotalPhysicalSizeIndex", 2.0),
        ("kTotalAvailableSize", 3.0),
        ("kUsedHeapSizeIndex", 4.0),
        ("kHeapSizeLimitIndex", 5.0),
        ("kMallocedMemoryIndex", 6.0),
        ("kPeakMallocedMemoryIndex", 7.0),
        ("kDoesZapGarbageIndex", 8.0),
        ("kNumberOfNativeContextsIndex", 9.0),
        ("kNumberOfDetachedContextsIndex", 10.0),
        ("kTotalGlobalHandlesSizeIndex", 11.0),
        ("kUsedGlobalHandlesSizeIndex", 12.0),
        ("kExternalMemoryIndex", 13.0),
        ("kTotalAllocatedBytes", 14.0),
        ("kSpaceSizeIndex", 0.0),
        ("kSpaceUsedSizeIndex", 1.0),
        ("kSpaceAvailableSizeIndex", 2.0),
        ("kPhysicalSpaceSizeIndex", 3.0),
        ("kCodeAndMetadataSizeIndex", 0.0),
        ("kBytecodeAndMetadataSizeIndex", 1.0),
        ("kExternalScriptSourceSizeIndex", 2.0),
        ("kCPUProfilerMetaDataSizeIndex", 3.0),
        ("kSamplingNoFlags", 0.0),
        ("kSamplingForceGC", 1.0),
        ("kSamplingIncludeObjectsCollectedByMajorGC", 2.0),
        ("kSamplingIncludeObjectsCollectedByMinorGC", 4.0),
    ] {
        scope.set_number(exports, name, index)?;
    }

    // No heap spaces are reported.
    let spaces = scope.new_array()?;
    scope.set_named(exports, "kHeapSpaces", spaces)?;

    // The level selector of getCppHeapStatistics.
    let detail = scope.new_object()?;
    scope.set_number(detail, "BRIEF", 0.0)?;
    scope.set_number(detail, "DETAILED", 1.0)?;
    scope.set_named(exports, "detailLevel", detail)?;

    scope.set_number(exports, "cachedDataVersionTag", f64::from(version_tag()))?;

    scope.set_method(exports, "updateHeapStatisticsBuffer", 0, update_heap_statistics)?;
    scope.set_method(
        exports,
        "updateHeapSpaceStatisticsBuffer",
        1,
        update_heap_space_statistics,
    )?;
    scope.set_method(
        exports,
        "updateHeapCodeStatisticsBuffer",
        0,
        update_heap_code_statistics,
    )?;
    scope.set_method(exports, "setFlagsFromString", 1, ignore)?;
    scope.set_method(exports, "setHeapSnapshotNearHeapLimit", 1, ignore)?;
    scope.set_method(exports, "setHeapProfileNearHeapLimit", 1, ignore)?;
    scope.set_method(
        exports,
        "isStringOneByteRepresentation",
        1,
        is_string_one_byte,
    )?;
    scope.set_method(exports, "getCppHeapStatistics", 1, get_cpp_heap_statistics)?;
    scope.set_method(exports, "startCpuProfile", 2, profiling_unavailable)?;
    scope.set_method(exports, "stopCpuProfile", 1, profiling_unavailable)?;
    scope.set_method(exports, "startHeapProfile", 3, profiling_unavailable)?;
    scope.set_method(exports, "stopHeapProfile", 0, profiling_unavailable)?;

    let gc_profiler = scope.new_class(
        ClassSpec::new(
            "GCProfiler",
            0,
            native_fn(|_scope: &mut dyn Scope, call: &CallInfo<'_>| Ok(call.this)),
        )
        .with_member(MemberSpec::method(
            "start",
            native_fn(|scope: &mut dyn Scope, _call: &CallInfo<'_>| Ok(scope.undefined())),
        ))
        .with_member(MemberSpec::method(
            "stop",
            native_fn(|scope: &mut dyn Scope, _call: &CallInfo<'_>| {
                scope.string(r#"{"version":1,"startTime":0,"endTime":0,"statistics":[]}"#)
            }),
        )),
    )?;
    scope.set_named(exports, "GCProfiler", gc_profiler)?;
    Ok(())
}

/// A `Float64Array` of `len` zero elements.
fn make_f64_array(scope: &mut dyn Scope, len: usize) -> JsResult<Value> {
    let buffer = scope.new_array_buffer(len * 8)?;
    scope.new_typed_array(TypedArrayKind::Float64, buffer, 0, len)
}

/// The allocation figure that `process.memoryUsage()` reports, in bytes.
fn heap_bytes(scope: &mut dyn Scope) -> f64 {
    scope
        .host_data_as::<MemoryProbe>(MEMORY_PROBE_HOST_KEY)
        .map(|probe| (probe.0)().allocated_bytes as f64)
        .unwrap_or(0.0)
}

/// The persistent handle of the statistics buffer, if the state is present.
fn stats_handle(scope: &mut dyn Scope) -> Option<Persistent> {
    scope.host_data_as::<V8State>(V8_STATE_KEY).map(|state| state.stats)
}

/// Writes a `f64` into element `index` of a `Float64Array`.
fn write_element(scope: &mut dyn Scope, array: Value, index: usize, value: f64) {
    let offset = index * 8;
    let bytes = value.to_le_bytes();
    scope.with_bytes(array, &mut |raw| {
        if let Some(window) = raw.get_mut(offset..offset + 8) {
            window.copy_from_slice(&bytes);
        }
    });
}

/// Updates the heap statistics in the shared buffer.
fn update_heap_statistics(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let heap = heap_bytes(scope);
    if let Some(handle) = stats_handle(scope)
        && let Some(array) = scope.persistent_get(handle)
    {
        write_element(scope, array, 0, heap); // total_heap_size
        write_element(scope, array, 2, heap); // total_physical_size
        write_element(scope, array, 4, heap); // used_heap_size
        write_element(scope, array, 5, 2_147_483_648.0); // heap_size_limit
    }
    Ok(scope.undefined())
}

/// Updates the heap space statistics in the shared buffer.
fn update_heap_space_statistics(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    // No heap spaces are reported, so there is nothing to fill.
    Ok(scope.undefined())
}

/// Updates the heap code statistics in the shared buffer.
fn update_heap_code_statistics(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    // Every code figure is zero.
    Ok(scope.undefined())
}

/// Accepts the call and returns undefined without any effect.
fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Returns whether the string given as the first argument is stored in one byte per character.
fn is_string_one_byte(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let fits = scope.as_latin1(value).is_some();
    Ok(scope.boolean(fits))
}

/// Returns the statistics of the native heap.
fn get_cpp_heap_statistics(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    scope.new_object()
}

/// Reports that profiling is unavailable.
fn profiling_unavailable(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::feature_unavailable_on_platform("v8 profiling"))
}

/// A stable FNV-1a tag over the engine build string.
fn version_tag() -> u32 {
    const SEED: &str = "nurt-node-v8-0.1.8";
    let mut hash: u32 = 0x811c_9dc5;
    for byte in SEED.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
