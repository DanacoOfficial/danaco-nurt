// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/shared.rs
// Responsibility:   Memory blocks that several runtimes share through SharedArrayBuffer.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Memory blocks that several runtimes share through `SharedArrayBuffer`.
//!
//! A [`SharedBlock`] is allocated by the host, not by an engine, and is
//! `Send + Sync`. A runtime exposes a block as a `SharedArrayBuffer` with
//! [`Scope::new_shared_array_buffer`](crate::Scope::new_shared_array_buffer);
//! the block that backs an existing `SharedArrayBuffer` comes from
//! [`Scope::shared_block`](crate::Scope::shared_block). Posting a
//! `SharedArrayBuffer` to a worker sends the block and the worker wraps it in
//! its own runtime, so that both threads see the same bytes and `Atomics`
//! operations synchronize them.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// Reference-counted block of bytes shared between runtimes.
///
/// The bytes are atomic cells, so concurrent reads and writes from several
/// threads are free of data races at the level of single bytes. Ordering
/// between wider accesses is the business of `Atomics` in the scripts.
#[derive(Clone, Debug)]
pub struct SharedBlock {
    cells: Arc<[AtomicU8]>,
}

impl SharedBlock {
    /// Allocates a block of `len` zero bytes.
    pub fn allocate(len: usize) -> SharedBlock {
        let cells: Vec<AtomicU8> = (0..len).map(|_| AtomicU8::new(0)).collect();
        SharedBlock {
            cells: Arc::from(cells),
        }
    }

    /// Length of the block in bytes.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// `true` for a block of length zero.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Address of the first byte. The address stays valid while any clone of
    /// the block is alive; the backend hands it to the engine as the backing
    /// store of a `SharedArrayBuffer`.
    pub fn as_ptr(&self) -> *mut u8 {
        self.cells.as_ptr().cast_mut().cast::<u8>()
    }

    /// Reads one byte with sequentially consistent ordering; `None` outside
    /// the block.
    pub fn load(&self, index: usize) -> Option<u8> {
        self.cells
            .get(index)
            .map(|cell| cell.load(Ordering::SeqCst))
    }

    /// Writes one byte with sequentially consistent ordering; `false` outside
    /// the block.
    pub fn store(&self, index: usize, value: u8) -> bool {
        match self.cells.get(index) {
            Some(cell) => {
                cell.store(value, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// `true` when both values name the same allocation.
    pub fn same_block(&self, other: &SharedBlock) -> bool {
        Arc::ptr_eq(&self.cells, &other.cells)
    }

    /// Number of live clones of the block, the host included.
    pub fn holders(&self) -> usize {
        Arc::strong_count(&self.cells)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
