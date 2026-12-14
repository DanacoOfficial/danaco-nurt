// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs_event_wrap.rs
// Responsibility:   The internalBinding('fs_event_wrap') binding: the FSEvent class behind fs.watch.
// Dependencies:     nurt_js, notify, crate::loop_api, crate::bindings::fs
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `fs_event_wrap` binding behind `fs.watch`.
//!
//! `new FSEvent()` is a handle. `handle.start(path, persistent, recursive,
//! encoding)` starts watching and returns `0` or a negative libuv code;
//! `handle.onchange(status, eventType, filename)` is called on the thread of
//! the loop for every change, with `eventType` equal to `'rename'` for the
//! creation, removal and renaming of an entry and `'change'` for a change of
//! its content or attributes. The watcher is the `notify` crate: inotify on
//! Linux, FSEvents on macOS, `ReadDirectoryChangesW` on Windows. Its thread
//! posts the events to the loop through [`LoopRemote`](crate::loop_api::LoopRemote).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::ModifyKind};
use nurt_js::{ClassSpec, JsResult, MemberSpec, Persistent, Scope, ScopeExt, Value, native_fn};

use super::fs::codec::{Encoding, encode_bytes, encoding_arg, flag_at, path_at, path_bytes};
use super::fs::errmap::named;
use crate::environment::Environment;
use crate::errors;
use crate::loop_api::{HandleCallback, HandleId, HandleKind};
use crate::uv;

/// State of one `FSEvent` object.
struct EventState {
    watcher: RefCell<Option<RecommendedWatcher>>,
    handle: Cell<Option<HandleId>>,
    this: Cell<Option<Persistent>>,
}

/// Returns the state of the event watcher.
fn event_state(scope: &mut dyn Scope, this: Value) -> JsResult<Rc<EventState>> {
    match scope.wrapped(this)? {
        Some(data) => data
            .downcast::<EventState>()
            .map_err(|_| errors::invalid_this("FSEvent")),
        None => Err(errors::invalid_this("FSEvent")),
    }
}

/// The libuv code for a failure of the watcher.
fn watch_errno(error: &notify::Error) -> i32 {
    match &error.kind {
        notify::ErrorKind::Io(io) => uv::from_io_error(io),
        notify::ErrorKind::PathNotFound => named("ENOENT"),
        notify::ErrorKind::MaxFilesWatch => named("ENOSPC"),
        _ => named("EINVAL"),
    }
}

/// `rename` or `change` for a kind of event; `None` for events that Node
/// does not report (accesses).
fn event_type(kind: &EventKind) -> Option<&'static str> {
    match kind {
        EventKind::Create(_) | EventKind::Remove(_) => Some("rename"),
        EventKind::Modify(ModifyKind::Name(_)) => Some("rename"),
        EventKind::Access(_) => None,
        _ => Some("change"),
    }
}

/// The name that `fs.watch` reports for a changed path: relative to the
/// watched directory, or the name of the watched file.
fn reported_name(root: &Path, root_is_dir: bool, changed: &Path) -> Vec<u8> {
    if root_is_dir
        && let Ok(relative) = changed.strip_prefix(root)
            && !relative.as_os_str().is_empty() {
                return path_bytes(relative);
            }
    match changed.file_name().or_else(|| root.file_name()) {
        Some(name) => path_bytes(Path::new(name)),
        None => Vec::new(),
    }
}

/// Delivers the change to the target.
fn deliver_change(
    scope: &mut dyn Scope,
    target: Persistent,
    status: i32,
    kind: Option<&'static str>,
    name: Vec<u8>,
    encoding: Encoding,
) -> JsResult<()> {
    let Some(this) = scope.persistent_get(target) else {
        return Ok(());
    };
    let callback = scope.get_named(this, "onchange")?;
    if !scope.is_callable(callback) {
        return Ok(());
    }
    let code = scope.number(f64::from(status));
    let kind_value = match kind {
        Some(text) => scope.string(text)?,
        None => scope.undefined(),
    };
    let name_value = encode_bytes(scope, &name, encoding)?;
    scope.call(callback, this, &[code, kind_value, name_value])?;
    Ok(())
}

/// Releases the watcher from the loop.
fn release(scope: &mut dyn Scope, loop_core: &dyn crate::loop_api::LoopCore, state: &EventState) {
    state.watcher.borrow_mut().take();
    if let Some(id) = state.handle.take() {
        loop_core.handle_close(id, None);
    }
    if let Some(kept) = state.this.take() {
        scope.persistent_delete(kept);
    }
}

/// Fills the exports object of the `fs_event_wrap` binding.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let loop_core = environment.loop_core().clone();

    let constructor = native_fn(|scope, call| {
        let state = Rc::new(EventState {
            watcher: RefCell::new(None),
            handle: Cell::new(None),
            this: Cell::new(None),
        });
        scope.wrap(call.this, state)?;
        Ok(call.this)
    });

    let core = loop_core.clone();
    let start = native_fn(move |scope, call| {
        let state = event_state(scope, call.this)?;
        if state.handle.get().is_some() {
            return Ok(scope.number(0.0));
        }
        let path = path_at(scope, call, 0, "filename")?.path;
        let persistent = flag_at(scope, call, 1);
        let recursive = flag_at(scope, call, 2);
        let encoding_value = call.arg(scope, 3);
        let encoding = encoding_arg(scope, encoding_value);

        let root_is_dir = match std::fs::metadata(&path) {
            Ok(meta) => meta.is_dir(),
            Err(error) => return Ok(scope.number(f64::from(uv::from_io_error(&error)))),
        };
        let target = scope.persist(call.this, 1)?;
        let target_id = target.id();
        let remote = core.remote();
        let root: PathBuf = path.clone();
        let sink = move |result: notify::Result<notify::Event>| match result {
            Ok(event) => {
                let Some(kind) = event_type(&event.kind) else {
                    return;
                };
                for changed in event.paths {
                    let name = reported_name(&root, root_is_dir, &changed);
                    remote.post(Box::new(move |scope: &mut dyn Scope| {
                        deliver_change(scope, nurt_js::Persistent::from_raw(target_id), 0, Some(kind), name, encoding)
                    }));
                }
            }
            Err(error) => {
                let status = watch_errno(&error);
                remote.post(Box::new(move |scope: &mut dyn Scope| {
                    deliver_change(scope, nurt_js::Persistent::from_raw(target_id), status, None, Vec::new(), encoding)
                }));
            }
        };
        let mut watcher = match notify::recommended_watcher(sink) {
            Ok(watcher) => watcher,
            Err(error) => {
                scope.persistent_delete(target);
                return Ok(scope.number(f64::from(watch_errno(&error))));
            }
        };
        let mode = if recursive && root_is_dir {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        if let Err(error) = watcher.watch(&path, mode) {
            scope.persistent_delete(target);
            return Ok(scope.number(f64::from(watch_errno(&error))));
        }
        let idle: HandleCallback = Rc::new(|_scope: &mut dyn Scope| Ok(()));
        let id = core.create_handle(HandleKind::Generic, idle);
        core.handle_start(id);
        if !persistent {
            core.handle_unref(id);
        }
        state.handle.set(Some(id));
        state.this.set(Some(target));
        *state.watcher.borrow_mut() = Some(watcher);
        Ok(scope.number(0.0))
    });

    let core = loop_core.clone();
    let close = native_fn(move |scope, call| {
        let state = event_state(scope, call.this)?;
        release(scope, &*core, &state);
        Ok(scope.undefined())
    });

    let core = loop_core.clone();
    let reference = native_fn(move |scope, call| {
        let state = event_state(scope, call.this)?;
        if let Some(id) = state.handle.get() {
            core.handle_ref(id);
        }
        Ok(scope.undefined())
    });

    let core = loop_core.clone();
    let unreference = native_fn(move |scope, call| {
        let state = event_state(scope, call.this)?;
        if let Some(id) = state.handle.get() {
            core.handle_unref(id);
        }
        Ok(scope.undefined())
    });

    let async_id = native_fn(|scope, call| {
        let state = event_state(scope, call.this)?;
        let id = state.handle.get().map_or(0, |handle| handle.raw());
        Ok(scope.number(id as f64))
    });

    let initialized = native_fn(|scope, call| {
        let state = event_state(scope, call.this)?;
        Ok(scope.boolean(state.handle.get().is_some()))
    });

    let class = scope.new_class(
        ClassSpec::new("FSEvent", 0, constructor)
            .with_member(MemberSpec::method("start", start))
            .with_member(MemberSpec::method("close", close))
            .with_member(MemberSpec::method("ref", reference))
            .with_member(MemberSpec::method("unref", unreference))
            .with_member(MemberSpec::method("getAsyncId", async_id))
            .with_member(MemberSpec::accessor("initialized", Some(initialized), None)),
    )?;
    scope.set_named(exports, "FSEvent", class)
}

#[cfg(test)]
mod tests {
    use super::{event_type, reported_name};
    use notify::EventKind;
    use notify::event::{AccessKind, CreateKind, DataChange, ModifyKind, RemoveKind, RenameMode};
    use std::path::Path;

    /// Covers the case: creations removals and renames are rename events.
    #[test]
    fn creations_removals_and_renames_are_rename_events() {
        assert_eq!(
            event_type(&EventKind::Create(CreateKind::File)),
            Some("rename")
        );
        assert_eq!(
            event_type(&EventKind::Remove(RemoveKind::File)),
            Some("rename")
        );
        assert_eq!(
            event_type(&EventKind::Modify(ModifyKind::Name(RenameMode::Both))),
            Some("rename")
        );
    }

    /// Covers the case: content changes are change events and accesses are ignored.
    #[test]
    fn content_changes_are_change_events_and_accesses_are_ignored() {
        assert_eq!(
            event_type(&EventKind::Modify(ModifyKind::Data(DataChange::Content))),
            Some("change")
        );
        assert_eq!(event_type(&EventKind::Access(AccessKind::Any)), None);
    }

    /// Covers the case: names are relative to a watched directory.
    #[test]
    fn names_are_relative_to_a_watched_directory() {
        let root = Path::new("/w/dir");
        assert_eq!(
            reported_name(root, true, Path::new("/w/dir/sub/a.txt")),
            b"sub/a.txt".to_vec()
        );
        assert_eq!(
            reported_name(Path::new("/w/file.txt"), false, Path::new("/w/file.txt")),
            b"file.txt".to_vec()
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
