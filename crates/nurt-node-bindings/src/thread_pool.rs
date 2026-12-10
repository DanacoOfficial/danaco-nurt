// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/thread_pool.rs
// Responsibility:   Thread pool for blocking work with completion on the loop thread.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Thread pool for blocking work.
//!
//! The pool runs the [`WorkFn`] closures that bindings submit through
//! [`LoopCore::submit_work`](crate::LoopCore::submit_work): asynchronous file
//! system calls, name resolution, key derivation, compression. Threads start
//! on demand, up to the configured size, and stay alive until the pool is
//! dropped. A finished unit of work posts its output to a `CompletionSink`;
//! the loop reads the sink in its poll phase and runs the completion callback
//! on the loop thread.

use std::any::Any;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

use crate::loop_api::{RequestId, WorkFn};

/// State of a unit of work that has not finished yet.
pub(crate) const STATE_QUEUED: u8 = 0;
/// A thread of the pool runs the work.
pub(crate) const STATE_RUNNING: u8 = 1;
/// The request was canceled before it started.
pub(crate) const STATE_CANCELED: u8 = 2;

/// Output of a unit of work whose closure panicked. The completion callback
/// downcasts the output to its expected type and, when that fails, to this
/// type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkPanicked;

/// Receiver of the outputs of finished work.
pub(crate) trait CompletionSink: Send + Sync {
    /// Posts the output of the work of `id` and wakes the loop.
    fn complete(&self, id: RequestId, output: Box<dyn Any + Send>);
}

struct Job {
    id: RequestId,
    work: WorkFn,
    state: Arc<AtomicU8>,
}

struct Queue {
    jobs: VecDeque<Job>,
    closing: bool,
    idle: usize,
    started: usize,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
}

/// Pool of worker threads.
pub(crate) struct ThreadPool {
    shared: Arc<Shared>,
    limit: usize,
    sink: Arc<dyn CompletionSink>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl ThreadPool {
    /// Creates a pool of at most `limit` threads (at least one).
    pub(crate) fn new(limit: usize, sink: Arc<dyn CompletionSink>) -> ThreadPool {
        ThreadPool {
            shared: Arc::new(Shared {
                queue: Mutex::new(Queue {
                    jobs: VecDeque::new(),
                    closing: false,
                    idle: 0,
                    started: 0,
                }),
                wake: Condvar::new(),
            }),
            limit: limit.max(1),
            sink,
            threads: Mutex::new(Vec::new()),
        }
    }

    /// Queues a unit of work and starts a thread when no idle thread exists
    /// and the limit is not reached.
    pub(crate) fn submit(&self, id: RequestId, work: WorkFn, state: Arc<AtomicU8>) {
        let spawn = {
            let mut queue = lock(&self.shared.queue);
            queue.jobs.push_back(Job { id, work, state });
            let spawn = queue.idle == 0 && queue.started < self.limit;
            if spawn {
                queue.started += 1;
            }
            spawn
        };
        self.shared.wake.notify_one();
        if spawn {
            let shared = self.shared.clone();
            let sink = self.sink.clone();
            let spawned = std::thread::Builder::new()
                .name("nurt-node-pool".to_owned())
                .spawn(move || worker(&shared, sink.as_ref()));
            match spawned {
                Ok(handle) => lock(&self.threads).push(handle),
                Err(_) => {
                    lock(&self.shared.queue).started -= 1;
                }
            }
        }
    }
}

impl Drop for ThreadPool {
    /// Closes the queue and joins the worker threads.
    fn drop(&mut self) {
        {
            let mut queue = lock(&self.shared.queue);
            queue.closing = true;
            queue.jobs.clear();
        }
        self.shared.wake.notify_all();
        let handles: Vec<JoinHandle<()>> = std::mem::take(&mut *lock(&self.threads));
        for handle in handles {
            handle.join().ok();
        }
    }
}

/// Locks the mutex and returns the guard, also when the mutex is poisoned.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Takes jobs from the queue and runs them until the pool closes.
fn worker(shared: &Shared, sink: &dyn CompletionSink) {
    loop {
        let job = {
            let mut queue = lock(&shared.queue);
            loop {
                if queue.closing {
                    return;
                }
                if let Some(job) = queue.jobs.pop_front() {
                    break job;
                }
                queue.idle += 1;
                queue = match shared.wake.wait(queue) {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                queue.idle -= 1;
            }
        };
        let claimed = job
            .state
            .compare_exchange(
                STATE_QUEUED,
                STATE_RUNNING,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok();
        if !claimed {
            continue;
        }
        let output = match catch_unwind(AssertUnwindSafe(job.work)) {
            Ok(output) => output,
            Err(_) => Box::new(WorkPanicked),
        };
        sink.complete(job.id, output);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
