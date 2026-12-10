// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/quickjs/sab.rs
// Responsibility:   Process-wide registry that maps SharedArrayBuffer memory to shared blocks.
// Dependencies:     std, rquickjs (qjs), crate::shared
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Registry of `SharedArrayBuffer` memory.
//!
//! The engine allocates, duplicates and frees the memory of a
//! `SharedArrayBuffer` through three host functions. The backend routes them
//! to [`SharedBlock`]s and keeps, for every live address, the block and the
//! number of engine references. A block that the host wraps with
//! `new_shared_array_buffer` enters the registry in the same way, so that
//! `shared_block` can find the block behind any `SharedArrayBuffer`.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

use rquickjs::qjs::*;

use crate::SharedBlock;

type Registry = HashMap<usize, (SharedBlock, usize)>;

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);

/// Runs the access with the registry of shared blocks locked.
fn with_registry<R>(access: impl FnOnce(&mut Registry) -> R) -> R {
    let mut guard = match REGISTRY.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    access(guard.get_or_insert_with(HashMap::new))
}

/// Registers one more engine reference to `block` and returns its address.
pub(crate) fn register(block: &SharedBlock) -> *mut u8 {
    let ptr = block.as_ptr();
    if block.is_empty() {
        return ptr;
    }
    with_registry(|registry| {
        let entry = registry
            .entry(ptr as usize)
            .or_insert_with(|| (block.clone(), 0));
        entry.1 += 1;
    });
    ptr
}

/// Drops one engine reference to the memory at `ptr`.
pub(crate) fn release(ptr: *mut u8) {
    let removed = with_registry(|registry| {
        let key = ptr as usize;
        let remove = match registry.get_mut(&key) {
            Some(entry) => {
                entry.1 = entry.1.saturating_sub(1);
                entry.1 == 0
            }
            None => false,
        };
        if remove { registry.remove(&key) } else { None }
    });
    drop(removed);
}

/// The block behind the memory at `ptr`.
pub(crate) fn lookup(ptr: *mut u8) -> Option<SharedBlock> {
    with_registry(|registry| {
        registry
            .get(&(ptr as usize))
            .map(|(block, _)| block.clone())
    })
}

/// Allocates a shared block for the engine.
unsafe extern "C" fn sab_alloc(_opaque: *mut c_void, size: size_t) -> *mut c_void {
    let block = SharedBlock::allocate(num_traits::AsPrimitive::<usize>::as_(size));
    register(&block) as *mut c_void
}

/// Releases a shared block for the engine.
unsafe extern "C" fn sab_free(_opaque: *mut c_void, ptr: *mut c_void) {
    release(ptr as *mut u8);
}

/// Adds a reference to a shared block for the engine.
unsafe extern "C" fn sab_dup(_opaque: *mut c_void, ptr: *mut c_void) {
    let block = lookup(ptr as *mut u8);
    if let Some(block) = block {
        register(&block);
    }
}

/// Free callback for buffers that the host created over a block: the engine
/// calls it with size zero when the buffer is released.
pub(crate) unsafe extern "C" fn release_callback(
    _rt: *mut JSRuntime,
    _opaque: *mut c_void,
    ptr: *mut c_void,
    size: size_t,
) -> *mut c_void {
    if size == 0 {
        release(ptr as *mut u8);
    }
    std::ptr::null_mut()
}

/// The host functions that a runtime installs for shared memory.
pub(crate) fn functions() -> JSSharedArrayBufferFunctions {
    JSSharedArrayBufferFunctions {
        sab_alloc: Some(sab_alloc),
        sab_free: Some(sab_free),
        sab_dup: Some(sab_dup),
        sab_opaque: std::ptr::null_mut(),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
