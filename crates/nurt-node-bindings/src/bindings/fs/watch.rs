// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/watch.rs
// Responsibility:   The StatWatcher class of internalBinding('fs'): fs.watchFile by polling.
// Dependencies:     nurt_js, crate::loop_api, crate::bindings::fs::{ops, stat, request}
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `StatWatcher` class behind `fs.watchFile`.
//!
//! A watcher polls the file with `stat` on a timer of the loop, as
//! `uv_fs_poll` does, and calls `onchange(status, stats)` when the file
//! changed. `stats` is the shared array of the binding: the new stat record
//! in the first 18 elements and the previous one in the next 18. The first
//! poll only records the state, except when it fails: then the callback runs
//! once with the error. A poll that fails with the same error as the one
//! before is silent.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use nurt_js::{ClassSpec, JsResult, MemberSpec, Persistent, Scope, ScopeExt, Value, native_fn};

use super::codec::{int_or, path_at};
use super::errmap::named;
use super::ops;
use super::request::FsState;
use super::stat::{
    BIRTH_NSEC, BIRTH_SEC, CTIME_NSEC, CTIME_SEC, GID, INO, MODE, MTIME_NSEC, MTIME_SEC, SIZE,
    STAT_FIELDS, StatRecord, UID, fill_array,
};
use crate::errors;
use crate::loop_api::{HandleCallback, HandleId, HandleKind};

/// State of one `StatWatcher` object.
struct WatcherState {
    bigint: bool,
    path: RefCell<PathBuf>,
    handle: Cell<Option<HandleId>>,
    this: Cell<Option<Persistent>>,
    previous: RefCell<Option<Result<StatRecord, i32>>>,
}

const COMPARED: [usize; 11] = [
    MODE, UID, GID, INO, SIZE, MTIME_SEC, MTIME_NSEC, CTIME_SEC, CTIME_NSEC, BIRTH_SEC, BIRTH_NSEC,
];

/// `true` when two records describe the same state of a file, by the fields
/// that `uv_fs_poll` compares (the access time is not one of them).
fn same_state(left: &StatRecord, right: &StatRecord) -> bool {
    COMPARED
        .iter()
        .all(|index| left.fields.get(*index) == right.fields.get(*index))
}

/// Returns the state of the watcher.
fn watcher_state(scope: &mut dyn Scope, this: Value) -> JsResult<Rc<WatcherState>> {
    match scope.wrapped(this)? {
        Some(data) => data
            .downcast::<WatcherState>()
            .map_err(|_| errors::invalid_this("StatWatcher")),
        None => Err(errors::invalid_this("StatWatcher")),
    }
}

/// What a poll found.
#[allow(clippy::large_enum_variant, reason = "one value lives per handle and moves rarely")]
enum Change {
    /// Nothing to report.
    None,
    /// The file changed: the status, the new record and the previous one.
    Report(i32, StatRecord, StatRecord),
}

/// Evaluates the change of the watched path.
fn evaluate(watcher: &WatcherState) -> Change {
    let path = watcher.path.borrow().clone();
    let current: Result<StatRecord, i32> = ops::stat_path(&path, true)
        .map_err(|failure| failure.errno().unwrap_or_else(|| named("EIO")));
    let mut previous = watcher.previous.borrow_mut();
    let change = match (&*previous, &current) {
        (None, Ok(_)) => Change::None,
        (None, Err(code)) => Change::Report(*code, StatRecord::default(), StatRecord::default()),
        (Some(Ok(before)), Ok(now)) => {
            if same_state(before, now) {
                Change::None
            } else {
                Change::Report(0, *now, *before)
            }
        }
        (Some(Ok(_)), Err(code)) => {
            Change::Report(*code, StatRecord::default(), StatRecord::default())
        }
        (Some(Err(_)), Ok(now)) => Change::Report(0, *now, StatRecord::default()),
        (Some(Err(before)), Err(code)) => {
            if before == code {
                Change::None
            } else {
                Change::Report(*code, StatRecord::default(), StatRecord::default())
            }
        }
    };
    *previous = Some(current);
    change
}

/// Polls the watched path.
fn poll(scope: &mut dyn Scope, state: &FsState, watcher: &WatcherState) -> JsResult<()> {
    let Some(kept) = watcher.this.get() else {
        return Ok(());
    };
    let Some(this) = scope.persistent_get(kept) else {
        return Ok(());
    };
    let Change::Report(status, now, before) = evaluate(watcher) else {
        return Ok(());
    };
    let kept_array = if watcher.bigint {
        state.bigint_stat_values
    } else {
        state.stat_values
    };
    let Some(array) = scope.persistent_get(kept_array) else {
        return Ok(());
    };
    fill_array(scope, array, 0, &now.fields, watcher.bigint);
    fill_array(scope, array, STAT_FIELDS, &before.fields, watcher.bigint);
    let callback = scope.get_named(this, "onchange")?;
    if scope.is_callable(callback) {
        let code = scope.number(f64::from(status));
        scope.call(callback, this, &[code, array])?;
    }
    Ok(())
}

/// Stops the watcher.
fn stop(scope: &mut dyn Scope, state: &FsState, watcher: &WatcherState) {
    if let Some(id) = watcher.handle.take() {
        state.loop_core.handle_close(id, None);
    }
    if let Some(kept) = watcher.this.take() {
        scope.persistent_delete(kept);
    }
}

/// Defines `StatWatcher` on `exports`.
pub(super) fn register_stat_watcher(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    exports: Value,
) -> JsResult<()> {
    let constructor = native_fn(|scope, call| {
        let bigint_value = call.arg(scope, 0);
        let watcher = Rc::new(WatcherState {
            bigint: scope.as_bool(bigint_value) == Some(true),
            path: RefCell::new(PathBuf::new()),
            handle: Cell::new(None),
            this: Cell::new(None),
            previous: RefCell::new(None),
        });
        scope.wrap(call.this, watcher)?;
        Ok(call.this)
    });

    let shared = state.clone();
    let start = native_fn(move |scope, call| {
        let watcher = watcher_state(scope, call.this)?;
        if watcher.handle.get().is_some() {
            return Ok(scope.number(0.0));
        }
        let path = path_at(scope, call, 0, "filename")?.path;
        let interval = num_traits::AsPrimitive::<u64>::as_(int_or(scope, call, 1, 5007).max(1));
        *watcher.path.borrow_mut() = path;
        let kept = scope.persist(call.this, 1)?;
        watcher.this.set(Some(kept));
        let tick_state = shared.clone();
        let tick_watcher = watcher.clone();
        let callback: HandleCallback =
            Rc::new(move |scope: &mut dyn Scope| poll(scope, &tick_state, &tick_watcher));
        let id = shared.loop_core.create_handle(HandleKind::Timer, callback);
        shared.loop_core.timer_start(id, 0, interval);
        watcher.handle.set(Some(id));
        Ok(scope.number(0.0))
    });

    let shared = state.clone();
    let close = native_fn(move |scope, call| {
        let watcher = watcher_state(scope, call.this)?;
        stop(scope, &shared, &watcher);
        Ok(scope.undefined())
    });

    let shared = state.clone();
    let reference = native_fn(move |scope, call| {
        let watcher = watcher_state(scope, call.this)?;
        if let Some(id) = watcher.handle.get() {
            shared.loop_core.handle_ref(id);
        }
        Ok(scope.undefined())
    });

    let shared = state.clone();
    let unreference = native_fn(move |scope, call| {
        let watcher = watcher_state(scope, call.this)?;
        if let Some(id) = watcher.handle.get() {
            shared.loop_core.handle_unref(id);
        }
        Ok(scope.undefined())
    });

    let async_id = native_fn(|scope, call| {
        let watcher = watcher_state(scope, call.this)?;
        let id = watcher.handle.get().map_or(0, |handle| handle.raw());
        Ok(scope.number(id as f64))
    });

    let class = scope.new_class(
        ClassSpec::new("StatWatcher", 1, constructor)
            .with_member(MemberSpec::method("start", start))
            .with_member(MemberSpec::method("close", close))
            .with_member(MemberSpec::method("ref", reference))
            .with_member(MemberSpec::method("unref", unreference))
            .with_member(MemberSpec::method("getAsyncId", async_id)),
    )?;
    scope.set_named(exports, "StatWatcher", class)
}

#[cfg(test)]
mod tests {
    use super::{StatRecord, same_state};
    use crate::bindings::fs::stat::{ATIME_SEC, SIZE};

    /// Covers the case: the access time does not count as a change.
    #[test]
    fn the_access_time_does_not_count_as_a_change() {
        let mut left = StatRecord::default();
        let mut right = StatRecord::default();
        right.fields[ATIME_SEC] = 99;
        assert!(same_state(&left, &right));
        left.fields[SIZE] = 1;
        assert!(!same_state(&left, &right));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
