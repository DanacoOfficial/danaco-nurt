// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::testing
// Responsibility:   Doubles for the tests of the administration stages: a scripted process host, a host of a chosen system and a transaction that records markers.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Doubles for the tests of the administration stages: a scripted process
//! host, a host of a chosen system and a transaction that records markers.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nurt_contracts::env::{BootId, Clock, ClockStamp, Host, HostInfo, Os, PathStyle, WallTime};
use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::WriteHandle;
use nurt_contracts::log::{
    Applied, ExemptWrite, ExternalChange, Mutation, MutationTx, OpHandle, OpId, Preserved,
    RollbackReason, RollbackReport, TargetIndex, TargetSpec,
};
use nurt_contracts::report::IrreversibleEntry;

use super::System;
use super::firewall::lock::LockDir;
use super::mounts::MountState;
use super::native::{NativeAdmin, NativeError, NativeOp, NativeResult, NoNative};
use super::network::{DnsState, Route};
use nurt_contracts::services::{
    ProcessHost, ProgramOutcome, ProgramSpec, ServiceChild, ServiceSpawnSpec, Services,
};
use nurt_contracts::stage::{
    ArgValue, BoundArgs, CancelToken, ExecCtx, Extensions, StageData, StageInput, StageOutput,
};
use nurt_contracts::value::{Record, Value};

struct TestClock;

impl Clock for TestClock {
    /// Returns the fixed wall time for the tests.
    fn now(&self) -> WallTime {
        WallTime(0)
    }
    /// Returns the zero monotonic time for the tests.
    fn monotonic(&self) -> Duration {
        Duration::ZERO
    }
    /// Returns the fixed clock stamp for the tests.
    fn stamp(&self) -> ClockStamp {
        ClockStamp {
            wall: WallTime(0),
            boot: BootId("test".to_owned()),
            since_boot_with_suspend: Duration::ZERO,
            since_boot_active: Duration::ZERO,
        }
    }
    /// Returns immediately without sleeping.
    fn sleep(
        &self,
        _duration: Duration,
        _cancel: &CancelToken,
    ) -> std::result::Result<(), nurt_contracts::stage::CancelReason> {
        Ok(())
    }
}

struct TestHost(HostInfo);

impl Host for TestHost {
    /// Returns the information about the host.
    fn info(&self) -> &HostInfo {
        &self.0
    }
    /// Returns no environment variable.
    fn env_var(&self, _name: &str) -> Option<OsString> {
        None
    }
    /// Returns no environment variables.
    fn env_vars(&self) -> Vec<(OsString, OsString)> {
        Vec::new()
    }
}

/// Reply of the scripted host (the last one registered wins) to the programs whose command line starts with
/// `prefix`.
struct Reply {
    prefix: String,
    code: i32,
    stdout: String,
    stderr: String,
    /// The reply answers one call and is then dropped; such replies answer in
    /// the order they were registered, before the lasting ones.
    once: bool,
}

/// Process host that answers by command line and records every call.
#[derive(Default)]
pub(crate) struct FakeProcess {
    replies: Mutex<Vec<Reply>>,
    lines: Mutex<Vec<String>>,
    stdin: Mutex<Vec<String>>,
    missing: Mutex<Vec<String>>,
}

impl FakeProcess {
    /// Host without scripted replies: every program succeeds with no output.
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Reply with `stdout` and code 0 to command lines that start with `prefix`.
    pub(crate) fn reply(&self, prefix: &str, stdout: &str) -> &Self {
        self.reply_with(prefix, 0, stdout, "")
    }

    /// Reply with a failure to command lines that start with `prefix`.
    pub(crate) fn fail(&self, prefix: &str, code: i32, stderr: &str) -> &Self {
        self.reply_with(prefix, code, "", stderr)
    }

    /// Reply with `stdout` and code 0 to the next one command line that starts
    /// with `prefix`; successive calls of this function give the successive
    /// replies of the same command, as a state that changes between two calls.
    pub(crate) fn reply_once(&self, prefix: &str, stdout: &str) -> &Self {
        self.push(prefix, 0, stdout, "", true)
    }

    /// Adds the reply for the commands with the prefix.
    fn reply_with(&self, prefix: &str, code: i32, stdout: &str, stderr: &str) -> &Self {
        self.push(prefix, code, stdout, stderr, false)
    }

    /// Adds a reply.
    fn push(&self, prefix: &str, code: i32, stdout: &str, stderr: &str, once: bool) -> &Self {
        self.replies.lock().expect("replies").push(Reply {
            prefix: prefix.to_owned(),
            code,
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
            once,
        });
        self
    }

    /// The program does not exist.
    pub(crate) fn without(&self, program: &str) -> &Self {
        self.missing
            .lock()
            .expect("missing")
            .push(program.to_owned());
        self
    }

    /// Command lines run so far, in order.
    pub(crate) fn lines(&self) -> Vec<String> {
        self.lines.lock().expect("lines").clone()
    }

    /// Texts written to standard input so far, in order.
    pub(crate) fn stdin(&self) -> Vec<String> {
        self.stdin.lock().expect("stdin").clone()
    }
}

impl ProcessHost for FakeProcess {
    /// Runs the program as the fake process and returns the prepared reply.
    fn run_program(&self, spec: &ProgramSpec, _cancel: &CancelToken) -> Result<ProgramOutcome> {
        let line = std::iter::once(spec.program.as_str())
            .chain(spec.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        if self
            .missing
            .lock()
            .expect("missing")
            .contains(&spec.program)
        {
            return Err(Error::new(ErrorCode::ProgramNotFound, "program not found"));
        }
        self.lines.lock().expect("lines").push(line.clone());
        if let nurt_contracts::services::ProgramInput::Bytes(bytes) = &spec.stdin {
            self.stdin
                .lock()
                .expect("stdin")
                .push(String::from_utf8_lossy(bytes).into_owned());
        }
        let mut replies = self.replies.lock().expect("replies");
        let single = replies
            .iter()
            .position(|reply| reply.once && line.starts_with(&reply.prefix))
            .map(|position| replies.remove(position));
        let reply = single.as_ref().or_else(|| {
            replies
                .iter()
                .rev()
                .find(|reply| !reply.once && line.starts_with(&reply.prefix))
        });
        Ok(match reply {
            Some(reply) => ProgramOutcome {
                exit_code: Some(reply.code),
                stdout: reply.stdout.clone().into_bytes(),
                stderr: reply.stderr.clone().into_bytes(),
                ..ProgramOutcome::default()
            },
            None => ProgramOutcome {
                exit_code: Some(0),
                ..ProgramOutcome::default()
            },
        })
    }

    /// Resolves the program to a path for the tests.
    fn resolve_program(&self, program: &str, _cwd: &Path) -> Result<PathBuf> {
        if self
            .missing
            .lock()
            .expect("missing")
            .iter()
            .any(|name| name == program)
        {
            return Err(Error::new(ErrorCode::ProgramNotFound, "program not found"));
        }
        Ok(PathBuf::from(program))
    }

    /// Refuses to spawn a service.
    fn spawn_service(&self, _spec: &ServiceSpawnSpec) -> Result<Box<dyn ServiceChild>> {
        Err(Error::new(ErrorCode::Spawn, "not available in tests"))
    }
}

/// Execution context of a host of system `os` over `process`.
pub(crate) fn ctx(system: System, process: &Arc<FakeProcess>) -> ExecCtx {
    context(system, process, Arc::new(NoNative))
}

/// Execution context of a Linux host over `process` whose native interface
/// is `native`.
pub(crate) fn ctx_with_native(process: &Arc<FakeProcess>, native: Arc<dyn NativeAdmin>) -> ExecCtx {
    context(System::Linux, process, native)
}

/// Execution context of a host of `system` over `process` for a call with
/// `preview: true`.
pub(crate) fn preview_ctx(system: System, process: &Arc<FakeProcess>) -> ExecCtx {
    let options = RequestOptions {
        preview: Some(true),
        ..RequestOptions::default()
    };
    context_with(system, process, Arc::new(NoNative), options)
}

/// Execution context of a Linux host over `process` whose firewall changes
/// take their lock in `dir`.
pub(crate) fn ctx_with_lock_dir(process: &Arc<FakeProcess>, dir: &Path) -> ExecCtx {
    build(
        System::Linux,
        process,
        Arc::new(NoNative),
        RequestOptions::default(),
        LockDir(Some(dir.to_path_buf())),
    )
}

/// Builds the context of the system for the tests.
fn context(system: System, process: &Arc<FakeProcess>, native: Arc<dyn NativeAdmin>) -> ExecCtx {
    context_with(system, process, native, RequestOptions::default())
}

/// Builds the context of the system with the options for the tests.
fn context_with(
    system: System,
    process: &Arc<FakeProcess>,
    native: Arc<dyn NativeAdmin>,
    options: RequestOptions,
) -> ExecCtx {
    // No lock of the host: a test does not write outside its own directory.
    build(system, process, native, options, LockDir(None))
}

/// Builds the context of the system with the options and the directory of the
/// lock of the firewall changes.
fn build(
    system: System,
    process: &Arc<FakeProcess>,
    native: Arc<dyn NativeAdmin>,
    options: RequestOptions,
    lock: LockDir,
) -> ExecCtx {
    let os = match system {
        System::Linux => Os::Linux,
        System::Macos => Os::Macos,
        System::Windows => Os::Windows,
    };
    let host = TestHost(HostInfo {
        os,
        os_version: "test".to_owned(),
        architecture: "x86_64".to_owned(),
        hostname: "host".to_owned(),
        user: "user".to_owned(),
        home: PathBuf::from(if os == Os::Windows {
            "C:\\Users\\user"
        } else {
            "/home/user"
        }),
        temp: PathBuf::from("/tmp"),
        path_style: if os == Os::Windows {
            PathStyle::Windows
        } else {
            PathStyle::Posix
        },
        timezone: "UTC".to_owned(),
        locale: None,
        cpus: 1,
    });
    let process: Arc<dyn ProcessHost> = process.clone();
    let mut extensions = Extensions::new();
    extensions.insert::<dyn NativeAdmin>(native);
    extensions.insert(Arc::new(lock));
    ExecCtx::builder(Arc::new(TestClock), Arc::new(host))
        .services(Arc::new(Services::new().with_process_host(process)))
        .extensions(extensions)
        .options(Arc::new(options))
        .build()
}

/// Input of a source stage.
pub(crate) fn input() -> StageInput<'static> {
    StageInput {
        data: StageData::None,
        header: None,
        order: None,
        render: None,
    }
}

/// Arguments of `command` with the given values, all as given by the user.
pub(crate) fn args(command: &str, values: &[(&str, Value)]) -> BoundArgs {
    values
        .iter()
        .fold(BoundArgs::new(command), |args, (name, value)| {
            args.with(*name, ArgValue::Value(value.clone()), false)
        })
}

/// Text value.
pub(crate) fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

/// Enumeration value.
pub(crate) fn word(value: &str) -> Value {
    Value::Enum(value.to_owned())
}

/// List of texts.
pub(crate) fn texts(values: &[&str]) -> Value {
    Value::List(values.iter().map(|value| text(value)).collect())
}

/// Records of a stage output.
pub(crate) fn records(output: StageOutput<'_>) -> Vec<Record> {
    match output.data {
        StageData::Records(stream) => stream.collect::<Result<Vec<_>>>().expect("records"),
        _ => panic!("expected records"),
    }
}

/// Transaction that records the markers of the stage.
#[derive(Default)]
pub(crate) struct RecordingTx {
    /// Markers received.
    pub(crate) markers: Vec<IrreversibleEntry>,
}

/// Returns the error of an unavailable operation.
fn unavailable<T>() -> Result<T> {
    Err(Error::new(
        ErrorCode::StageFailed,
        "not used by administration stages",
    ))
}

impl MutationTx for RecordingTx {
    /// Returns no operation identifier.
    fn op(&self) -> Option<OpId> {
        None
    }
    /// Preserves nothing and returns no records.
    fn preserve(&mut self, _targets: &[TargetSpec]) -> Result<Vec<Preserved>> {
        unavailable()
    }
    /// Refuses to stage a write.
    fn stage(&mut self, _target: TargetIndex) -> Result<Box<dyn WriteHandle>> {
        unavailable()
    }
    /// Refuses to apply a mutation.
    fn apply(&mut self, _target: TargetIndex, _mutation: Mutation) -> Result<Applied> {
        unavailable()
    }
    /// Observes no external changes.
    fn observe_external(&mut self, _changes: &[ExternalChange]) -> Result<Vec<Applied>> {
        unavailable()
    }
    /// Records the marker of an irreversible effect.
    fn mark_irreversible(&mut self, marker: IrreversibleEntry) {
        self.markers.push(marker);
    }
    fn record_exempt(&mut self, _write: ExemptWrite) {}
    /// Reports that the commit is unavailable.
    fn commit(self: Box<Self>) -> Result<OpHandle> {
        unavailable()
    }
    /// Reports that the rollback is unavailable.
    fn rollback(self: Box<Self>, _reason: RollbackReason) -> Result<RollbackReport> {
        unavailable()
    }
}

/// How the fake native interface answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeMode {
    /// Every call is served from memory.
    Serving,
    /// There is no interface: every call is unavailable.
    Unavailable,
    /// Reads are served and every change is refused for lack of rights.
    Denied,
}

/// A native interface that answers from memory and records what it performed.
pub(crate) struct FakeNative {
    /// How the interface answers.
    pub(crate) mode: Mutex<NativeMode>,
    /// The operations performed, in order.
    pub(crate) performed: Mutex<Vec<NativeOp>>,
    /// Kernel parameters.
    pub(crate) sysctl: Mutex<BTreeMap<String, String>>,
    /// Mounts by mount point.
    pub(crate) mounts: Mutex<BTreeMap<String, MountState>>,
    /// Loaded modules.
    pub(crate) modules: Mutex<BTreeSet<String>>,
    /// The routing table.
    pub(crate) routes: Mutex<Vec<Route>>,
    /// DNS of every interface.
    pub(crate) dns: Mutex<DnsState>,
    /// Whether systemd-resolved is there.
    pub(crate) resolver: bool,
    /// The time zone.
    pub(crate) timezone: Mutex<String>,
    /// Whether network time is on.
    pub(crate) ntp: Mutex<bool>,
}

impl FakeNative {
    /// An interface in `mode` with the state of a small Linux host.
    pub(crate) fn new(mode: NativeMode) -> Arc<Self> {
        let mut sysctl = BTreeMap::new();
        sysctl.insert("vm.swappiness".to_owned(), "60".to_owned());
        Arc::new(Self {
            mode: Mutex::new(mode),
            performed: Mutex::new(Vec::new()),
            sysctl: Mutex::new(sysctl),
            mounts: Mutex::new(BTreeMap::new()),
            modules: Mutex::new(BTreeSet::from(["loop".to_owned()])),
            routes: Mutex::new(vec![Route {
                destination: "default".to_owned(),
                gateway: Some("203.0.113.1".to_owned()),
                interface: Some("eth0".to_owned()),
                metric: Some(100),
            }]),
            dns: Mutex::new(DnsState::default()),
            resolver: true,
            timezone: Mutex::new("Europe/Warsaw".to_owned()),
            ntp: Mutex::new(true),
        })
    }

    /// The operations performed so far.
    pub(crate) fn operations(&self) -> Vec<NativeOp> {
        self.performed.lock().expect("performed").clone()
    }

    /// Returns the mode of the fake native interface.
    fn mode(&self) -> NativeMode {
        *self.mode.lock().expect("mode")
    }

    /// Fails when the mode does not allow reading.
    fn read_gate(&self) -> NativeResult<()> {
        if self.mode() == NativeMode::Unavailable {
            return Err(NativeError::unavailable("the fake interface is off"));
        }
        Ok(())
    }

    /// Applies the operation to the state of the fake.
    fn apply(&self, op: &NativeOp) {
        match op {
            NativeOp::SysctlWrite { key, value } => {
                self.sysctl
                    .lock()
                    .expect("sysctl")
                    .insert(key.clone(), value.clone());
            }
            NativeOp::Mount(request) => {
                self.mounts.lock().expect("mounts").insert(
                    request.target.clone(),
                    MountState {
                        device: request.source.clone(),
                        fstype: request.fstype.clone(),
                        options: request.options.clone(),
                        persistent: false,
                    },
                );
            }
            NativeOp::Unmount { target } => {
                self.mounts.lock().expect("mounts").remove(target);
            }
            NativeOp::ModuleLoad { name, .. } => {
                self.modules.lock().expect("modules").insert(name.clone());
            }
            NativeOp::ModuleUnload { name } => {
                self.modules.lock().expect("modules").remove(name);
            }
            NativeOp::RouteAdd(route) => self.routes.lock().expect("routes").push(route.clone()),
            NativeOp::RouteRemove(route) => self
                .routes
                .lock()
                .expect("routes")
                .retain(|known| known.destination != route.destination),
            NativeOp::DnsServers { servers, .. } => {
                self.dns.lock().expect("dns").servers = servers.clone();
            }
            NativeOp::DnsDomains { search, .. } => {
                self.dns.lock().expect("dns").search = search.clone();
            }
            NativeOp::TimezoneSet(zone) => *self.timezone.lock().expect("timezone") = zone.clone(),
            NativeOp::NtpSet(on) => *self.ntp.lock().expect("ntp") = *on,
            NativeOp::Power(_)
            | NativeOp::PowerCancel
            | NativeOp::ClockSet(_)
            | NativeOp::PasswordSet { .. } => {}
        }
    }
}

impl NativeAdmin for FakeNative {
    /// Reads the kernel parameter from the fake.
    fn sysctl_read(&self, key: &str) -> NativeResult<Option<String>> {
        self.read_gate()?;
        Ok(self.sysctl.lock().expect("sysctl").get(key).cloned())
    }

    /// Returns the state of the mount from the fake.
    fn mount_state(&self, target: &str) -> NativeResult<Option<MountState>> {
        self.read_gate()?;
        Ok(self.mounts.lock().expect("mounts").get(target).cloned())
    }

    /// Reports whether the module is loaded in the fake.
    fn module_loaded(&self, name: &str) -> NativeResult<bool> {
        self.read_gate()?;
        Ok(self.modules.lock().expect("modules").contains(name))
    }

    /// Returns the routes of the fake.
    fn routes(&self, _v6: bool) -> NativeResult<Vec<Route>> {
        self.read_gate()?;
        Ok(self.routes.lock().expect("routes").clone())
    }

    /// Reports whether the fake resolver is available.
    fn resolver_available(&self) -> bool {
        self.resolver && self.mode() != NativeMode::Unavailable
    }

    /// Returns the state of the name resolution of the fake.
    fn dns_state(&self, _interface: &str) -> NativeResult<DnsState> {
        self.read_gate()?;
        Ok(self.dns.lock().expect("dns").clone())
    }

    /// Returns the time zone of the fake.
    fn timezone(&self) -> NativeResult<String> {
        self.read_gate()?;
        Ok(self.timezone.lock().expect("timezone").clone())
    }

    /// Returns the time synchronization flag of the fake.
    fn ntp(&self) -> NativeResult<bool> {
        self.read_gate()?;
        Ok(*self.ntp.lock().expect("ntp"))
    }

    /// Performs the operation on the fake according to its mode.
    fn perform(&self, op: &NativeOp) -> NativeResult<()> {
        match self.mode() {
            NativeMode::Unavailable => Err(NativeError::unavailable("the fake interface is off")),
            NativeMode::Denied => Err(NativeError::denied("the fake interface refuses changes")),
            NativeMode::Serving => {
                self.performed.lock().expect("performed").push(op.clone());
                self.apply(op);
                Ok(())
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
