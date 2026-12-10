// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/event_loop.rs
// Responsibility:   The event loop: phases of libuv on mio, handles, requests, signals and the remote handle.
// Dependencies:     std, mio, nurt_js, crate::loop_api, crate::thread_pool, crate::signals
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The event loop.
//!
//! [`EventLoop`] implements [`LoopCore`]. One iteration runs the phases in the
//! order of libuv: due timers, pending callbacks, idle and prepare handles,
//! the poll for I/O readiness and for work that other threads finished, check
//! handles, and the close callbacks. After every callback that the loop runs,
//! the epilogue that the host installed runs, so that the tick queue and the
//! microtasks are drained between callbacks, as in Node.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mio::event::Source;
use mio::{Events, Interest, Poll, Registry, Token, Waker};
use nurt_js::{Context, EngineError, JsResult, Scope, Termination, Thrown};

use crate::loop_api::{
    CloseCallback, CompletionFn, Epilogue, ExceptionHandler, HandleCallback, HandleId, HandleKind,
    IoCallback, LoopConfig, LoopCore, LoopPhase, LoopRemote, PendingCallback, Readiness,
    RemoteSink, RemoteTask, RequestId, RunMode, RunOutcome, SignalCallback, WorkCompletion, WorkFn,
};
use crate::signals::SignalWatch;
use crate::thread_pool::{CompletionSink, STATE_CANCELED, STATE_QUEUED, ThreadPool};

const WAKER_TOKEN: Token = Token(0);

static HRTIME_ORIGIN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// High resolution monotonic time in nanoseconds since an arbitrary origin
/// that is the same for every thread of the process.
pub fn hrtime_ns() -> u64 {
    let origin = HRTIME_ORIGIN.get_or_init(Instant::now);
    u64::try_from(origin.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Locks the mutex and returns the guard, also when the mutex is poisoned.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// State that other threads reach through the [`LoopRemote`].
pub(crate) struct RemoteShared {
    tasks: Mutex<VecDeque<RemoteTask>>,
    completions: Mutex<Vec<(RequestId, Box<dyn Any + Send>)>>,
    asyncs: Mutex<Vec<u64>>,
    signals: Mutex<Vec<(u64, i32)>>,
    waker: Waker,
    closed: AtomicBool,
}

impl RemoteShared {
    /// Posts a signal that a watcher thread received and wakes the loop.
    pub(crate) fn push_signal(&self, handle: u64, signum: i32) {
        lock(&self.signals).push((handle, signum));
        self.wake_loop();
    }

    /// Wakes the event loop.
    fn wake_loop(&self) {
        self.waker.wake().ok();
    }
}

impl RemoteSink for RemoteShared {
    /// Posts the task to the event loop and returns whether it was accepted.
    fn post(&self, task: RemoteTask) -> bool {
        if self.closed.load(Ordering::SeqCst) {
            return false;
        }
        lock(&self.tasks).push_back(task);
        self.wake_loop();
        true
    }

    /// Wakes the event loop.
    fn wake(&self) {
        self.wake_loop();
    }

    /// Signals the asynchronous handle and returns whether the signal was sent.
    fn send_async(&self, id: HandleId) -> bool {
        if self.closed.load(Ordering::SeqCst) {
            return false;
        }
        lock(&self.asyncs).push(id.raw());
        self.wake_loop();
        true
    }
}

impl CompletionSink for RemoteShared {
    /// Stores the completed output of the request.
    fn complete(&self, id: RequestId, output: Box<dyn Any + Send>) {
        lock(&self.completions).push((id, output));
        self.wake_loop();
    }
}

struct Handle {
    kind: HandleKind,
    active: bool,
    refd: bool,
    closing: bool,
    callback: Option<HandleCallback>,
    io: Option<IoCallback>,
    signal: Option<SignalCallback>,
    timer_key: Option<(u64, u64)>,
    timer_repeat: u64,
    close_callback: Option<CloseCallback>,
}

struct Request {
    state: Arc<AtomicU8>,
    completion: Option<CompletionFn>,
}

enum Flow {
    Continue,
    Exit,
    Fatal(EngineError),
}

/// The event loop of one thread.
pub struct EventLoop {
    poll: RefCell<Poll>,
    registry: Registry,
    shared: Arc<RemoteShared>,
    pool: ThreadPool,
    start: Instant,
    now_ms: Cell<u64>,
    handles: RefCell<BTreeMap<u64, Handle>>,
    next_id: Cell<u64>,
    timers: RefCell<BTreeMap<(u64, u64), u64>>,
    timer_seq: Cell<u64>,
    pending: RefCell<VecDeque<PendingCallback>>,
    canceled: RefCell<Vec<CompletionFn>>,
    closing: RefCell<Vec<u64>>,
    requests: RefCell<HashMap<u64, Request>>,
    open_requests: Cell<usize>,
    next_request: Cell<u64>,
    iteration: Cell<u64>,
    phase: Cell<LoopPhase>,
    stop_flag: Cell<bool>,
    exception_handler: RefCell<Option<ExceptionHandler>>,
    epilogue: RefCell<Option<Epilogue>>,
    watches: RefCell<HashMap<u64, SignalWatch>>,
}

impl EventLoop {
    /// Creates a loop with the given configuration.
    pub fn new(config: LoopConfig) -> io::Result<EventLoop> {
        let poll = Poll::new()?;
        let registry = poll.registry().try_clone()?;
        let waker = Waker::new(poll.registry(), WAKER_TOKEN)?;
        let shared = Arc::new(RemoteShared {
            tasks: Mutex::new(VecDeque::new()),
            completions: Mutex::new(Vec::new()),
            asyncs: Mutex::new(Vec::new()),
            signals: Mutex::new(Vec::new()),
            waker,
            closed: AtomicBool::new(false),
        });
        let sink: Arc<dyn CompletionSink> = shared.clone();
        let pool = ThreadPool::new(config.threadpool_size, sink);
        let _ = hrtime_ns();
        Ok(EventLoop {
            poll: RefCell::new(poll),
            registry,
            shared,
            pool,
            start: Instant::now(),
            now_ms: Cell::new(0),
            handles: RefCell::new(BTreeMap::new()),
            next_id: Cell::new(1),
            timers: RefCell::new(BTreeMap::new()),
            timer_seq: Cell::new(0),
            pending: RefCell::new(VecDeque::new()),
            canceled: RefCell::new(Vec::new()),
            closing: RefCell::new(Vec::new()),
            requests: RefCell::new(HashMap::new()),
            open_requests: Cell::new(0),
            next_request: Cell::new(1),
            iteration: Cell::new(0),
            phase: Cell::new(LoopPhase::Stopped),
            stop_flag: Cell::new(false),
            exception_handler: RefCell::new(None),
            epilogue: RefCell::new(None),
            watches: RefCell::new(HashMap::new()),
        })
    }

    /// Inserts the handle and returns its identifier.
    fn insert_handle(&self, handle: Handle) -> HandleId {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.handles.borrow_mut().insert(id, handle);
        HandleId::from_raw(id)
    }

    /// Creates a handle of the given kind.
    fn new_handle(kind: HandleKind) -> Handle {
        Handle {
            kind,
            active: false,
            refd: true,
            closing: false,
            callback: None,
            io: None,
            signal: None,
            timer_key: None,
            timer_repeat: 0,
            close_callback: None,
        }
    }

    /// Runs the action on the handle with the given identifier when it exists.
    fn with_handle<R>(&self, id: HandleId, access: impl FnOnce(&mut Handle) -> R) -> Option<R> {
        self.handles.borrow_mut().get_mut(&id.raw()).map(access)
    }

    /// Removes the timer with the given identifier.
    fn remove_timer(&self, id: u64) {
        let key = self
            .handles
            .borrow_mut()
            .get_mut(&id)
            .and_then(|handle| handle.timer_key.take());
        if let Some(key) = key {
            self.timers.borrow_mut().remove(&key);
        }
    }

    /// Arms the timer with the given identifier to fire after the delay.
    fn arm_timer(&self, id: u64, delay_ms: u64) {
        self.remove_timer(id);
        let seq = self.timer_seq.get();
        self.timer_seq.set(seq + 1);
        let key = (self.now_ms.get().saturating_add(delay_ms), seq);
        self.timers.borrow_mut().insert(key, id);
        if let Some(handle) = self.handles.borrow_mut().get_mut(&id) {
            handle.timer_key = Some(key);
            handle.active = true;
        }
    }

    /// Invokes the call in the context and returns the resulting flow.
    fn invoke<F>(&self, context: &Context, call: F) -> Flow
    where
        F: FnOnce(&mut dyn Scope) -> JsResult<()>,
    {
        let epilogue = self.epilogue.borrow().clone();
        let handler = self.exception_handler.borrow().clone();
        let outcome = context.with(|scope| {
            let first = call(scope);
            let after = match first {
                Ok(()) => match &epilogue {
                    Some(epilogue) => epilogue(scope),
                    None => Ok(()),
                },
                Err(thrown) => Err(thrown),
            };
            match after {
                Ok(()) => Flow::Continue,
                Err(Thrown::Terminated(Termination::Exit)) => Flow::Exit,
                Err(Thrown::Terminated(Termination::Interrupted)) => {
                    Flow::Fatal(EngineError::Terminated(Termination::Interrupted))
                }
                Err(thrown) => match &handler {
                    Some(handler) => match handler(scope, thrown) {
                        Ok(()) => match &epilogue {
                            Some(epilogue) => match epilogue(scope) {
                                Ok(()) => Flow::Continue,
                                Err(Thrown::Terminated(Termination::Exit)) => Flow::Exit,
                                Err(other) => Flow::Fatal(scope.describe_thrown(&other)),
                            },
                            None => Flow::Continue,
                        },
                        Err(Thrown::Terminated(Termination::Exit)) => Flow::Exit,
                        Err(other) => Flow::Fatal(scope.describe_thrown(&other)),
                    },
                    None => Flow::Fatal(scope.describe_thrown(&thrown)),
                },
            }
        });
        match outcome {
            Ok(flow) => flow,
            Err(error) => Flow::Fatal(error),
        }
    }

    /// Runs the timers that are due.
    fn run_timers(&self, context: &Context) -> Flow {
        loop {
            let due = {
                let timers = self.timers.borrow();
                match timers.iter().next() {
                    Some((key, id)) if key.0 <= self.now_ms.get() => Some((*key, *id)),
                    _ => None,
                }
            };
            let Some((key, id)) = due else {
                return Flow::Continue;
            };
            self.timers.borrow_mut().remove(&key);
            let (callback, repeat) = {
                let mut handles = self.handles.borrow_mut();
                let Some(handle) = handles.get_mut(&id) else {
                    continue;
                };
                handle.timer_key = None;
                if handle.closing {
                    continue;
                }
                if handle.timer_repeat == 0 {
                    handle.active = false;
                }
                (handle.callback.clone(), handle.timer_repeat)
            };
            if repeat > 0 {
                self.arm_timer(id, repeat);
            }
            if let Some(callback) = callback {
                match self.invoke(context, |scope| callback(scope)) {
                    Flow::Continue => {}
                    other => return other,
                }
            }
        }
    }

    /// Runs the pending callbacks.
    fn run_pending(&self, context: &Context) -> Flow {
        let canceled: Vec<CompletionFn> = std::mem::take(&mut *self.canceled.borrow_mut());
        for completion in canceled {
            self.open_requests
                .set(self.open_requests.get().saturating_sub(1));
            match self.invoke(context, |scope| completion(scope, WorkCompletion::Canceled)) {
                Flow::Continue => {}
                other => return other,
            }
        }
        let queued: VecDeque<PendingCallback> = std::mem::take(&mut *self.pending.borrow_mut());
        for callback in queued {
            match self.invoke(context, |scope| callback(scope)) {
                Flow::Continue => {}
                other => return other,
            }
        }
        Flow::Continue
    }

    /// Runs the handles of the given kind.
    fn run_kind(&self, context: &Context, kind: HandleKind) -> Flow {
        let ids: Vec<u64> = self
            .handles
            .borrow()
            .iter()
            .filter(|(_, handle)| handle.kind == kind && handle.active && !handle.closing)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let callback = {
                let handles = self.handles.borrow();
                match handles.get(&id) {
                    Some(handle) if handle.active && !handle.closing => handle.callback.clone(),
                    _ => None,
                }
            };
            if let Some(callback) = callback {
                match self.invoke(context, |scope| callback(scope)) {
                    Flow::Continue => {}
                    other => return other,
                }
            }
        }
        Flow::Continue
    }

    /// Returns the time to wait for events in the given run mode.
    fn poll_timeout(&self, mode: RunMode) -> Option<Duration> {
        if self.stop_flag.get() || mode == RunMode::NoWait {
            return Some(Duration::ZERO);
        }
        let idle_active = self
            .handles
            .borrow()
            .values()
            .any(|handle| handle.kind == HandleKind::Idle && handle.active && !handle.closing);
        let has_work = !self.pending.borrow().is_empty()
            || !self.canceled.borrow().is_empty()
            || !self.closing.borrow().is_empty();
        if idle_active || has_work {
            return Some(Duration::ZERO);
        }
        if self.active_handle_count() == 0 && self.open_requests.get() == 0 {
            return Some(Duration::ZERO);
        }
        let timers = self.timers.borrow();
        timers
            .keys()
            .next()
            .map(|(due, _)| Duration::from_millis(due.saturating_sub(self.now_ms.get())))
    }

    /// Polls for events and runs their callbacks.
    fn run_poll(&self, context: &Context, mode: RunMode) -> Flow {
        let timeout = self.poll_timeout(mode);
        let mut events = Events::with_capacity(256);
        let polled = self.poll.borrow_mut().poll(&mut events, timeout);
        if let Err(error) = polled
            && error.kind() != io::ErrorKind::Interrupted
        {
            return Flow::Fatal(EngineError::Internal(format!("poll failed: {error}")));
        }
        self.update_time();
        let mut ready: Vec<(u64, Readiness)> = Vec::new();
        for event in events.iter() {
            let token = event.token();
            if token == WAKER_TOKEN {
                continue;
            }
            ready.push((
                token.0 as u64,
                Readiness {
                    readable: event.is_readable(),
                    writable: event.is_writable(),
                    error: event.is_error(),
                    read_closed: event.is_read_closed(),
                    write_closed: event.is_write_closed(),
                    priority: event.is_priority(),
                },
            ));
        }
        for (id, readiness) in ready {
            let callback = {
                let handles = self.handles.borrow();
                match handles.get(&id) {
                    Some(handle) if handle.active && !handle.closing => handle.io.clone(),
                    _ => None,
                }
            };
            if let Some(callback) = callback {
                match self.invoke(context, |scope| callback(scope, readiness)) {
                    Flow::Continue => {}
                    other => return other,
                }
            }
        }
        self.drain_remote(context)
    }

    /// Runs the tasks and the completions posted from other threads.
    fn drain_remote(&self, context: &Context) -> Flow {
        let completions: Vec<(RequestId, Box<dyn Any + Send>)> =
            std::mem::take(&mut *lock(&self.shared.completions));
        for (id, output) in completions {
            let request = self.requests.borrow_mut().remove(&id.raw());
            let Some(mut request) = request else {
                continue;
            };
            self.open_requests
                .set(self.open_requests.get().saturating_sub(1));
            if let Some(completion) = request.completion.take() {
                match self.invoke(context, |scope| {
                    completion(scope, WorkCompletion::Done(output))
                }) {
                    Flow::Continue => {}
                    other => return other,
                }
            }
        }
        let tasks: VecDeque<RemoteTask> = std::mem::take(&mut *lock(&self.shared.tasks));
        for task in tasks {
            match self.invoke(context, |scope| task(scope)) {
                Flow::Continue => {}
                other => return other,
            }
        }
        let mut signaled: Vec<u64> = std::mem::take(&mut *lock(&self.shared.asyncs));
        signaled.sort_unstable();
        signaled.dedup();
        for id in signaled {
            let callback = {
                let handles = self.handles.borrow();
                match handles.get(&id) {
                    Some(handle)
                        if handle.kind == HandleKind::Async && handle.active && !handle.closing =>
                    {
                        handle.callback.clone()
                    }
                    _ => None,
                }
            };
            if let Some(callback) = callback {
                match self.invoke(context, |scope| callback(scope)) {
                    Flow::Continue => {}
                    other => return other,
                }
            }
        }
        let signals: Vec<(u64, i32)> = std::mem::take(&mut *lock(&self.shared.signals));
        for (id, signum) in signals {
            let callback = {
                let handles = self.handles.borrow();
                match handles.get(&id) {
                    Some(handle) if handle.active && !handle.closing => handle.signal.clone(),
                    _ => None,
                }
            };
            if let Some(callback) = callback {
                match self.invoke(context, |scope| callback(scope, signum)) {
                    Flow::Continue => {}
                    other => return other,
                }
            }
        }
        Flow::Continue
    }

    /// Runs the close callbacks of the handles that are closing.
    fn run_closing(&self, context: &Context) -> Flow {
        let ids: Vec<u64> = std::mem::take(&mut *self.closing.borrow_mut());
        for id in ids {
            let removed = self.handles.borrow_mut().remove(&id);
            if let Some(watch) = self.watches.borrow_mut().remove(&id) {
                watch.stop();
            }
            if let Some(mut handle) = removed
                && let Some(callback) = handle.close_callback.take()
            {
                match self.invoke(context, |scope| callback(scope)) {
                    Flow::Continue => {}
                    other => return other,
                }
            }
        }
        Flow::Continue
    }
}

impl Drop for EventLoop {
    /// Marks the shared state as closed and releases the watches of the loop.
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::SeqCst);
        for (_, watch) in self.watches.borrow_mut().drain() {
            watch.stop();
        }
    }
}

impl LoopCore for EventLoop {
    /// Returns the loop time in milliseconds.
    fn now(&self) -> u64 {
        self.now_ms.get()
    }

    /// Updates the loop time from the clock.
    fn update_time(&self) {
        let elapsed = u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.now_ms.set(elapsed);
    }

    /// Returns the high-resolution time in nanoseconds.
    fn hrtime_ns(&self) -> u64 {
        hrtime_ns()
    }

    /// Creates a handle of the given kind with the callback and returns its identifier.
    fn create_handle(&self, kind: HandleKind, callback: HandleCallback) -> HandleId {
        let mut handle = EventLoop::new_handle(kind);
        handle.callback = Some(callback);
        handle.active = kind == HandleKind::Async;
        self.insert_handle(handle)
    }

    /// Starts the handle and returns whether it was started.
    fn handle_start(&self, id: HandleId) -> bool {
        self.with_handle(id, |handle| {
            if handle.closing || handle.kind == HandleKind::Timer {
                return false;
            }
            handle.active = true;
            true
        })
        .unwrap_or(false)
    }

    /// Stops the handle.
    fn handle_stop(&self, id: HandleId) {
        self.remove_timer(id.raw());
        self.with_handle(id, |handle| {
            if handle.kind != HandleKind::Async {
                handle.active = false;
            }
        });
    }

    /// Closes the handle and registers the optional close callback.
    fn handle_close(&self, id: HandleId, on_close: Option<CloseCallback>) {
        self.remove_timer(id.raw());
        let first_close = self
            .with_handle(id, |handle| {
                if handle.closing {
                    return false;
                }
                handle.closing = true;
                handle.active = false;
                handle.close_callback = on_close;
                true
            })
            .unwrap_or(false);
        if first_close {
            self.closing.borrow_mut().push(id.raw());
        }
    }

    /// Makes the handle keep the event loop alive.
    fn handle_ref(&self, id: HandleId) {
        self.with_handle(id, |handle| handle.refd = true);
    }

    /// Makes the handle no longer keep the event loop alive.
    fn handle_unref(&self, id: HandleId) {
        self.with_handle(id, |handle| handle.refd = false);
    }

    /// Returns whether the handle keeps the event loop alive.
    fn handle_has_ref(&self, id: HandleId) -> bool {
        self.with_handle(id, |handle| handle.refd).unwrap_or(false)
    }

    /// Returns whether the handle is active.
    fn handle_is_active(&self, id: HandleId) -> bool {
        self.with_handle(id, |handle| handle.active && !handle.closing)
            .unwrap_or(false)
    }

    /// Returns whether the handle is closing.
    fn handle_is_closing(&self, id: HandleId) -> bool {
        self.with_handle(id, |handle| handle.closing)
            .unwrap_or(false)
    }

    /// Starts the timer with the given timeout and repeat interval and returns whether it was started.
    fn timer_start(&self, id: HandleId, timeout_ms: u64, repeat_ms: u64) -> bool {
        let valid = self
            .with_handle(id, |handle| {
                if handle.kind != HandleKind::Timer || handle.closing {
                    return false;
                }
                handle.timer_repeat = repeat_ms;
                true
            })
            .unwrap_or(false);
        if valid {
            self.arm_timer(id.raw(), timeout_ms);
        }
        valid
    }

    /// Restarts the timer with its repeat interval and returns whether it was restarted.
    fn timer_again(&self, id: HandleId) -> bool {
        let repeat = self
            .with_handle(id, |handle| {
                if handle.kind == HandleKind::Timer && !handle.closing {
                    handle.timer_repeat
                } else {
                    0
                }
            })
            .unwrap_or(0);
        if repeat == 0 {
            return false;
        }
        self.arm_timer(id.raw(), repeat);
        true
    }

    /// Sets the repeat interval of the timer.
    fn timer_set_repeat(&self, id: HandleId, repeat_ms: u64) {
        self.with_handle(id, |handle| handle.timer_repeat = repeat_ms);
    }

    /// Returns the time in milliseconds until the timer fires when it is armed.
    fn timer_due_in(&self, id: HandleId) -> Option<u64> {
        let key = self.with_handle(id, |handle| handle.timer_key).flatten()?;
        Some(key.0.saturating_sub(self.now_ms.get()))
    }

    /// Registers the source for the given interest and returns the handle identifier.
    fn io_register(
        &self,
        source: &mut dyn Source,
        interest: Interest,
        callback: IoCallback,
    ) -> io::Result<HandleId> {
        let mut handle = EventLoop::new_handle(HandleKind::Io);
        handle.io = Some(callback);
        handle.active = true;
        let id = self.insert_handle(handle);
        if let Err(error) = self.registry.register(
            source,
            Token(num_traits::AsPrimitive::<usize>::as_(id.raw())),
            interest,
        ) {
            self.handles.borrow_mut().remove(&id.raw());
            return Err(error);
        }
        Ok(id)
    }

    /// Registers the source of the handle again with the given interest.
    fn io_reregister(
        &self,
        id: HandleId,
        source: &mut dyn Source,
        interest: Interest,
    ) -> io::Result<()> {
        self.registry.reregister(
            source,
            Token(num_traits::AsPrimitive::<usize>::as_(id.raw())),
            interest,
        )
    }

    /// Removes the registration of the source of the handle.
    fn io_deregister(&self, id: HandleId, source: &mut dyn Source) -> io::Result<()> {
        let result = self.registry.deregister(source);
        self.handle_close(id, None);
        result
    }

    /// Starts watching the signal and returns the handle identifier.
    fn signal_start(&self, signum: i32, callback: SignalCallback) -> io::Result<HandleId> {
        let mut handle = EventLoop::new_handle(HandleKind::Signal);
        handle.signal = Some(callback);
        handle.active = true;
        let id = self.insert_handle(handle);
        match SignalWatch::start(signum, id.raw(), self.shared.clone()) {
            Ok(watch) => {
                self.watches.borrow_mut().insert(id.raw(), watch);
                Ok(id)
            }
            Err(error) => {
                self.handles.borrow_mut().remove(&id.raw());
                Err(error)
            }
        }
    }

    /// Submits the work to the worker threads and returns the request identifier.
    fn submit_work(&self, work: WorkFn, completion: CompletionFn) -> RequestId {
        let raw = self.next_request.get();
        self.next_request.set(raw + 1);
        let id = RequestId::from_raw(raw);
        let state = Arc::new(AtomicU8::new(STATE_QUEUED));
        self.requests.borrow_mut().insert(
            raw,
            Request {
                state: state.clone(),
                completion: Some(completion),
            },
        );
        self.open_requests.set(self.open_requests.get() + 1);
        self.pool.submit(id, work, state);
        id
    }

    /// Cancels the request and returns whether it was canceled.
    fn cancel_request(&self, id: RequestId) -> bool {
        let request = {
            let requests = self.requests.borrow();
            requests.get(&id.raw()).map(|request| request.state.clone())
        };
        let Some(state) = request else {
            return false;
        };
        let canceled = state
            .compare_exchange(
                STATE_QUEUED,
                STATE_CANCELED,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok();
        if !canceled {
            return false;
        }
        let removed = self.requests.borrow_mut().remove(&id.raw());
        if let Some(mut request) = removed
            && let Some(completion) = request.completion.take()
        {
            self.canceled.borrow_mut().push(completion);
        }
        true
    }

    /// Begins a request and returns its identifier.
    fn request_begin(&self) -> RequestId {
        let raw = self.next_request.get();
        self.next_request.set(raw + 1);
        self.open_requests.set(self.open_requests.get() + 1);
        RequestId::from_raw(raw)
    }

    /// Ends the request.
    fn request_end(&self, _id: RequestId) {
        self.open_requests
            .set(self.open_requests.get().saturating_sub(1));
    }

    /// Adds the callback to the queue of pending callbacks.
    fn post_pending(&self, callback: PendingCallback) {
        self.pending.borrow_mut().push_back(callback);
    }

    /// Returns the number of active handles that keep the loop alive.
    fn active_handle_count(&self) -> usize {
        self.handles
            .borrow()
            .values()
            .filter(|handle| handle.active && handle.refd && !handle.closing)
            .count()
    }

    /// Returns the number of active requests.
    fn active_request_count(&self) -> usize {
        self.open_requests.get()
    }

    /// Returns whether the loop has active handles or open requests.
    fn is_alive(&self) -> bool {
        self.active_handle_count() > 0
            || self.open_requests.get() > 0
            || !self.pending.borrow().is_empty()
            || !self.canceled.borrow().is_empty()
            || !self.closing.borrow().is_empty()
    }

    /// Returns the number of the current iteration.
    fn iteration(&self) -> u64 {
        self.iteration.get()
    }

    /// Returns the current phase of the loop.
    fn phase(&self) -> LoopPhase {
        self.phase.get()
    }

    /// Sets the handler of the exceptions raised by the callbacks.
    fn set_exception_handler(&self, handler: ExceptionHandler) {
        *self.exception_handler.borrow_mut() = Some(handler);
    }

    /// Sets the function that runs at the end of each iteration.
    fn set_epilogue(&self, epilogue: Epilogue) {
        *self.epilogue.borrow_mut() = Some(epilogue);
    }

    /// Runs the loop in the given mode and returns the outcome.
    fn run(&self, context: &Context, mode: RunMode) -> Result<RunOutcome, EngineError> {
        self.stop_flag.set(false);
        let mut alive = self.is_alive();
        if !alive {
            self.update_time();
        }
        while alive && !self.stop_flag.get() {
            self.update_time();
            let phases = [
                LoopPhase::Timers,
                LoopPhase::Pending,
                LoopPhase::IdlePrepare,
                LoopPhase::Poll,
                LoopPhase::Check,
                LoopPhase::Closing,
            ];
            for phase in phases {
                self.phase.set(phase);
                let flow = match phase {
                    LoopPhase::Timers => self.run_timers(context),
                    LoopPhase::Pending => self.run_pending(context),
                    LoopPhase::IdlePrepare => match self.run_kind(context, HandleKind::Idle) {
                        Flow::Continue => self.run_kind(context, HandleKind::Prepare),
                        other => other,
                    },
                    LoopPhase::Poll => self.run_poll(context, mode),
                    LoopPhase::Check => self.run_kind(context, HandleKind::Check),
                    LoopPhase::Closing => self.run_closing(context),
                    LoopPhase::Stopped => Flow::Continue,
                };
                match flow {
                    Flow::Continue => {}
                    Flow::Exit => {
                        self.phase.set(LoopPhase::Stopped);
                        return Ok(RunOutcome::Exit);
                    }
                    Flow::Fatal(error) => {
                        self.phase.set(LoopPhase::Stopped);
                        return Err(error);
                    }
                }
            }
            self.iteration.set(self.iteration.get() + 1);
            alive = self.is_alive();
            if mode != RunMode::Default {
                break;
            }
        }
        self.phase.set(LoopPhase::Stopped);
        Ok(if self.is_alive() {
            RunOutcome::Alive
        } else {
            RunOutcome::Drained
        })
    }

    /// Requests the loop to stop.
    fn stop(&self) {
        self.stop_flag.set(true);
    }

    /// Returns the remote handle that posts work to the loop from other threads.
    fn remote(&self) -> LoopRemote {
        let sink: Arc<dyn RemoteSink> = self.shared.clone();
        LoopRemote::new(sink)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
