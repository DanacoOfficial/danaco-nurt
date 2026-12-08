// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-service/src/supervisor_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (supervisor_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::atomic::{AtomicUsize, Ordering};

use nurt_contracts::error::ErrorCode;

use super::*;
use crate::clock::SystemClock;

/// Module whose every start fails at once.
struct AlwaysFails {
    starts: AtomicUsize,
}

impl ServiceModule for AlwaysFails {
    fn name(&self) -> &str {
        "flaky"
    }

    fn start(&self, _ctx: ServiceCtx) -> ContractResult<()> {
        self.starts.fetch_add(1, Ordering::SeqCst);
        Err(Error::new(ErrorCode::Internal, "fails at every start"))
    }

    fn stop(&self) {}

    fn health(&self) -> ModuleHealth {
        ModuleHealth::Stopped
    }

    fn reload(&self, _config: &Config) -> ContractResult<()> {
        Ok(())
    }

    fn request(&self, _request: ModuleRequest) -> ContractResult<Value> {
        Ok(Value::Null)
    }

    fn client_closed(&self, _client: &str) {}
}

#[test]
fn a_module_that_could_not_be_started_is_reported_as_failed() {
    let supervisor = Supervisor::new(Arc::new(AlwaysFails {
        starts: AtomicUsize::new(0),
    }));
    assert_eq!(supervisor.state(), ModuleState::Starting);
    supervisor.mark_failed("cannot start the module thread: out of memory".to_owned());
    assert_eq!(supervisor.state(), ModuleState::Failed);
    let described = supervisor.describe();
    assert_eq!(described["state"], "failed");
    assert!(
        described["reason"]
            .as_str()
            .unwrap()
            .contains("out of memory")
    );
}

#[test]
fn reloads_queued_while_the_module_was_failed_start_it_again_once() {
    let module = Arc::new(AlwaysFails {
        starts: AtomicUsize::new(0),
    });
    let supervisor = Arc::new(Supervisor::new(
        Arc::clone(&module) as Arc<dyn ServiceModule>
    ));
    let shared = Shared {
        clock: Arc::new(SystemClock::new()),
        config: Arc::new(Mutex::new(Arc::new(Config::default()))),
        state_dir: std::path::PathBuf::new(),
        hub: Arc::new(Hub::default()),
        extensions: Arc::new(Extensions::new()),
        policy: RestartPolicy {
            max_restarts: 0,
            ..RestartPolicy::default()
        },
    };
    let stop = CancelToken::new();
    let (reload, queue) = mpsc::channel();
    for _ in 0..3 {
        reload.send(()).unwrap();
    }
    let worker = {
        let supervisor = Arc::clone(&supervisor);
        let stop = stop.clone();
        thread::spawn(move || {
            supervisor.supervise(&shared, &stop, &queue);
            queue
        })
    };
    while module.starts.load(Ordering::SeqCst) < 2 {
        thread::yield_now();
    }
    stop.cancel(CancelReason::Shutdown);
    let queue = worker.join().unwrap();
    assert_eq!(module.starts.load(Ordering::SeqCst), 2);
    assert!(queue.try_recv().is_err());
    assert_eq!(supervisor.state(), ModuleState::Stopped);
}

#[test]
fn restart_delay_doubles_up_to_one_minute() {
    let policy = RestartPolicy::default();
    let delays: Vec<u64> = (0..8).map(|n| policy.delay(n).as_secs()).collect();
    assert_eq!(delays, [1, 2, 4, 8, 16, 32, 60, 60]);
    assert_eq!(policy.delay(u32::MAX), Duration::from_secs(60));
}

#[test]
fn panic_payloads_become_messages() {
    assert_eq!(panic_message(&"boom"), "boom");
    assert_eq!(panic_message(&String::from("bang")), "bang");
    assert_eq!(panic_message(&7_u8), "unknown panic payload");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
