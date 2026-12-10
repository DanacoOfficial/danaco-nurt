// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-ops::push
// Responsibility:   The `git.push` command.
// Dependencies:     bstr, gix, nurt_contracts, nurt_git, nurt_git_transport
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `git.push` command.
//!
//! `git.push` updates references of a remote with local commits through the
//! send-pack protocol. The `branch` parameter is a refspec: `src:dst` names
//! the local revision and the remote reference, a name alone pushes the
//! branch or tag to the reference of the same name, `:dst` and `delete`
//! delete the remote reference and a leading `+` forces the update. Each
//! update is classified before the request as `git push` does: up to date,
//! new, fast-forward, forced, or rejected as non-fast-forward, `fetch first`,
//! stale lease or existing tag. Updates accepted by the remote move the
//! remote-tracking references named by `remote.<name>.fetch`, with the
//! reflog message `update by push`.
//!
//! A remote on the local file system (`file://` URL or path) is served by
//! the in-process `receive-pack` service. Its reference changes join the
//! log transaction of the command together with the remote-tracking
//! references and the upstream configuration, so the push is undone as a
//! whole.
//!
//! A remote reached over HTTP or SSH is contacted through the transport of
//! its address after the `url.<base>.pushInsteadOf` and
//! `url.<base>.insteadOf` rewrites. Its reference changes cannot be undone:
//! they are reported as irreversible, and only the remote-tracking
//! references and the configuration of the local repository are recorded.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bstr::{BString, ByteSlice};
use gix::ObjectId;
use gix::credentials::helper::Action;
use gix::protocol::transport::Protocol;
use gix::protocol::transport::client::TransportWithoutIO;
use gix::protocol::transport::client::blocking_io::Transport;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{ExemptWrite, MutationTx};
use nurt_contracts::record::{
    Change, ChangeAction, Effect, EffectStatus, GitEffect, GitEffectState, GitRefStatus,
    GitRefUpdate,
};
use nurt_contracts::report::{Irreversible, IrreversibleEntry, Notable, NotableEntry};
use nurt_contracts::services::ProcessHost;
use nurt_contracts::stage::{
    BoundArgs, CancelToken, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{self, Record, Value};
use nurt_git::repo::config as git_config;
use nurt_git::repo::env::GitEnv;
use nurt_git_transport::connect::{self, Direction, TransportOptions, UrlRewrites};
use nurt_git_transport::credentials::{
    CredentialOptions, Credentials, EnvLookup, StoreUpdate, bearer_token,
};
use nurt_git_transport::http::{HttpNote, HttpSettings, NetworkFailure, redact_url};
use nurt_git_transport::local::receive::{
    self, HookRunner, ProcessHooks, ReceiveOptions, ReceivePack, UpdateSink,
};
use nurt_git_transport::send_pack::{
    self, Advertisement, FilePlan, Identity, LogPolicy, PackSummary, PushReport, RefCommand,
    RefEdit, RefStatus, RejectReason, SendOptions, SendOutcome, plan_ref_edits_in,
};
use nurt_git_transport::ssh::SshOptions;

use crate::reset::args;

/// Name of the command in records and errors.
const COMMAND: &str = "git.push";

/// Reflog message of remote-tracking references moved by a push.
const TRACKING_MESSAGE: &str = "update by push";

/// Default remote.
const DEFAULT_REMOTE: &str = "origin";

/// Nanoseconds per second of the clock of the execution context.
const NANOSECONDS_PER_SECOND: i128 = 1_000_000_000;

/// Reason of a deletion of a reference the remote does not have.
const REMOTE_REF_MISSING: &str = "remote_ref_missing";

/// Reason of a sent update the status report does not mention.
const NOT_REPORTED: &str = "not_reported";

/// Problem of the transport error raised when the remote asks for
/// credentials.
const AUTHENTICATION_REQUIRED: &str = "authentication_required";

/// Problem of the transport error raised when the remote refuses access.
const FORBIDDEN: &str = "forbidden";

/// HTTP status of a request without valid credentials.
const HTTP_UNAUTHORIZED: u16 = 401;

/// HTTP status of a request the credentials do not allow.
const HTTP_FORBIDDEN: u16 = 403;

/// How an update that is not a fast-forward is treated.
///
/// `true` of the catalog type `bool | enum(no|lease|yes)` means `lease`.
///
/// # Examples
///
/// ```
/// use nurt_git_ops::push::ForceMode;
///
/// let mode: ForceMode = "true".parse().unwrap_or_default();
/// assert_eq!(mode, ForceMode::Lease);
/// assert_eq!(ForceMode::default().as_str(), "no");
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ForceMode {
    /// Only fast-forwards and new references.
    #[default]
    No,
    /// Overwrite only while the remote reference still has the value of
    /// its remote-tracking reference.
    Lease,
    /// Overwrite unconditionally.
    Yes,
}

impl ForceMode {
    /// Name of the mode as in the catalog.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Lease => "lease",
            Self::Yes => "yes",
        }
    }

    /// Parses the force option of the value.
    fn from_value(value: Option<&Value>) -> Result<Self> {
        match value {
            None | Some(Value::Null) => Ok(Self::No),
            Some(Value::Bool(true)) => Ok(Self::Lease),
            Some(Value::Bool(false)) => Ok(Self::No),
            Some(Value::Enum(text) | Value::Text(text)) => text.parse(),
            Some(_) => Err(unknown_force("the given value")),
        }
    }
}

impl FromStr for ForceMode {
    type Err = Error;

    /// Parses a mode name or a boolean.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_VALUE` for any other text.
    fn from_str(text: &str) -> Result<Self> {
        match text {
            "no" | "false" => Ok(Self::No),
            "lease" | "true" => Ok(Self::Lease),
            "yes" => Ok(Self::Yes),
            other => Err(unknown_force(&format!("`{other}`"))),
        }
    }
}

/// Builds the error for the unknown force option.
fn unknown_force(what: &str) -> Error {
    Error::new(
        ErrorCode::UnknownValue,
        format!("{what} is not a force mode; use true, false, no, lease or yes"),
    )
    .with_expected(serde_json::json!(["no", "lease", "yes"]))
}

/// Parameters of a push.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushRequest {
    /// Configured remote name, URL or path.
    pub remote: String,
    /// Refspec: `src:dst`, `:dst`, a branch or tag name, or `HEAD`; a
    /// leading `+` forces the update.
    pub branch: String,
    /// Treatment of updates that are not fast-forwards.
    pub force: ForceMode,
    /// Revision the remote reference must still have for a forced update.
    pub force_with_lease: Option<String>,
    /// Also push every local tag.
    pub tags: bool,
    /// Record the pushed branch as the upstream of the local branch.
    pub set_upstream: bool,
    /// Delete the remote reference named by `branch`.
    pub delete: bool,
    /// Update all references or none.
    pub atomic: bool,
    /// Run the `pre-push` hook and the hooks of a local remote.
    pub hooks: bool,
}

impl PushRequest {
    /// Request pushing `branch` to `origin` with the defaults of the
    /// catalog.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_git_ops::push::{ForceMode, PushRequest};
    ///
    /// let request = PushRequest::new("main");
    /// assert_eq!(request.remote, "origin");
    /// assert_eq!(request.force, ForceMode::No);
    /// assert!(request.hooks);
    /// ```
    /// The example shows the use of `new`.
    #[must_use]
    pub fn new(branch: impl Into<String>) -> Self {
        Self {
            remote: DEFAULT_REMOTE.to_owned(),
            branch: branch.into(),
            force: ForceMode::No,
            force_with_lease: None,
            tags: false,
            set_upstream: false,
            delete: false,
            atomic: false,
            hooks: true,
        }
    }
}

/// One reference update of a push.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefUpdate {
    /// Full name of the local reference pushed; `None` for deletions and
    /// revisions that are not references.
    pub local_ref: Option<String>,
    /// Full name of the remote reference.
    pub remote_ref: String,
    /// Remote-tracking reference that follows the remote reference.
    pub tracking_ref: Option<String>,
    /// Value of the remote reference before the push.
    pub old: Option<ObjectId>,
    /// Value pushed; `None` for deletions.
    pub new: Option<ObjectId>,
    /// Outcome.
    pub status: GitRefStatus,
    /// Code of the reason of a rejection, for example `non_fast_forward`.
    pub reason: Option<String>,
}

impl RefUpdate {
    /// Whether the update is sent to the remote.
    #[must_use]
    pub fn is_sent(&self) -> bool {
        matches!(
            self.status,
            GitRefStatus::New
                | GitRefStatus::Updated
                | GitRefStatus::Forced
                | GitRefStatus::Deleted
        )
    }

    /// Whether the update was rejected locally or by the remote.
    #[must_use]
    pub fn is_rejected(&self) -> bool {
        matches!(self.status, GitRefStatus::Rejected | GitRefStatus::Error)
    }

    /// Builds the command of the reference update.
    fn command(&self, hash: gix::hash::Kind) -> RefCommand {
        let null = ObjectId::null(hash);
        let new = match self.status {
            GitRefStatus::Deleted => null,
            _ => self.new.unwrap_or(null),
        };
        RefCommand {
            old: self.old.unwrap_or(null),
            new,
            name: self.remote_ref.as_str().into(),
        }
    }

    /// Marks the update as rejected with the reason.
    fn reject(&mut self, reason: &str) {
        self.status = GitRefStatus::Rejected;
        self.reason = Some(reason.to_owned());
    }

    /// Builds the record of the reference update.
    fn record(&self, remote: &str) -> GitRefUpdate {
        GitRefUpdate {
            reference: self
                .local_ref
                .clone()
                .unwrap_or_else(|| self.remote_ref.clone()),
            status: self.status,
            remote: remote.to_owned(),
            remote_ref: Some(self.remote_ref.clone()),
            old: hex(self.old),
            new: hex(self.new),
            reason: self.reason.clone(),
        }
    }
}

/// Returns the hexadecimal form of the optional identifier.
fn hex(id: Option<ObjectId>) -> Option<String> {
    id.map(|id| id.to_hex().to_string())
}

/// Upstream configuration written for `set_upstream`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Upstream {
    local_ref: String,
    branch: String,
    remote: String,
    merge: String,
}

/// A planned push: the classified updates and the target, computed
/// without changing anything.
pub struct PlannedPush {
    root: PathBuf,
    git_dir: PathBuf,
    common_dir: PathBuf,
    remote: String,
    url: String,
    target: Target,
    network: NetworkOptions,
    notes: Vec<NotableEntry>,
    updates: Vec<RefUpdate>,
    objects: u64,
    upstream: Option<Upstream>,
    pre_push: Option<PathBuf>,
    hooks: bool,
    atomic: bool,
    hash: gix::hash::Kind,
}

impl std::fmt::Debug for PlannedPush {
    /// Writes the debug form of the planned push to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlannedPush")
            .field("root", &self.root)
            .field("git_dir", &self.git_dir)
            .field("common_dir", &self.common_dir)
            .field("remote", &self.remote)
            .field("url", &redact_url(&self.url))
            .field("target", &self.target)
            .field("network", &self.network)
            .field("notes", &self.notes)
            .field("updates", &self.updates)
            .field("objects", &self.objects)
            .field("upstream", &self.upstream)
            .field("pre_push", &self.pre_push)
            .field("hooks", &self.hooks)
            .field("atomic", &self.atomic)
            .field("hash", &self.hash)
            .finish()
    }
}

/// Services used while a push runs.
pub struct PushContext<'a> {
    /// Identity and time of reflog entries.
    pub identity: Identity,
    /// Program launching service for hooks; `None` skips the hooks.
    pub host: Option<&'a dyn ProcessHost>,
    /// Cancellation of running hooks.
    pub cancel: &'a CancelToken,
}

impl std::fmt::Debug for PushContext<'_> {
    /// Writes the debug form of the context to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PushContext")
            .field("identity", &self.identity)
            .field("hooks", &self.host.is_some())
            .finish_non_exhaustive()
    }
}

/// Result of a push.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PushOutcome {
    /// Root of the local repository.
    pub repo: PathBuf,
    /// Remote as given: a configured name, a URL or a path.
    pub remote: String,
    /// Updates in request order.
    pub updates: Vec<RefUpdate>,
    /// Objects in the pack sent, or to send for a planned push.
    pub objects: u64,
    /// Upstream recorded for the local branch, as `<remote>/<branch>`.
    pub upstream: Option<String>,
    /// A hook exists but was not run.
    pub hooks_skipped: bool,
    /// Messages of the remote, one entry per line.
    pub remote_messages: Vec<String>,
    /// Files changed in the local and the target repository.
    pub changed_files: Vec<PathBuf>,
    /// The pack sent; `None` when nothing was sent.
    pub pack: Option<PackSummary>,
    /// The remote did not report the outcome of every update sent.
    pub status_unknown: bool,
    /// Conditions of the transport and of the credential lookup.
    pub transport_notable: Vec<NotableEntry>,
}

/// Settings of pushes over HTTP and SSH taken from the execution context.
#[derive(Clone, Default)]
pub struct NetworkOptions {
    /// Environment variables of the operation; they give credentials,
    /// proxies and HTTP settings.
    pub env: BTreeMap<String, String>,
    /// SSH settings; without them SSH addresses fail with `E_INTERNAL`.
    pub ssh: Option<SshOptions>,
    /// Environment that locates the system and global `git` configuration;
    /// without it only the configuration of the repository is read.
    pub git_env: Option<GitEnv>,
}

impl std::fmt::Debug for NetworkOptions {
    /// Writes the debug form of the network options to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetworkOptions")
            .field("env", &self.env.keys().collect::<Vec<_>>())
            .field("ssh", &self.ssh.is_some())
            .field("git_env", &self.git_env.is_some())
            .finish()
    }
}

impl NetworkOptions {
    /// Settings of the execution context: its environment variables and the
    /// SSH settings of [`SshOptions::from_ctx`].
    #[must_use]
    pub fn from_ctx(ctx: &ExecCtx) -> Self {
        let env = ctx
            .host()
            .env_vars()
            .into_iter()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        Self {
            env,
            ssh: Some(SshOptions::from_ctx(ctx)),
            git_env: Some(GitEnv::from_host(ctx.host())),
        }
    }

    /// Builds the environment lookup of the options.
    fn lookup(&self) -> EnvLookup {
        let env = self.env.clone();
        Arc::new(move |name: &str| env.get(name).cloned())
    }
}

impl PushOutcome {
    /// Updates rejected locally or by the remote.
    pub fn rejected(&self) -> impl Iterator<Item = &RefUpdate> {
        self.updates.iter().filter(|update| update.is_rejected())
    }

    /// Checks that the push did not fail as a whole.
    ///
    /// A push that updated some references and had others rejected
    /// succeeds with the state `stopped`; the rejected updates are in the
    /// records.
    ///
    /// # Errors
    ///
    /// Fails with `E_GIT_PUSH_REJECTED` when updates were rejected and no
    /// reference was updated.
    pub fn check(&self) -> Result<()> {
        let rejected: Vec<&RefUpdate> = self.rejected().collect();
        if rejected.is_empty() || self.updates.iter().any(RefUpdate::is_sent) {
            return Ok(());
        }
        Err(rejected_error(self, &rejected))
    }

    /// Returns the state of the effect of the push.
    fn state(&self) -> GitEffectState {
        if self.rejected().next().is_some() {
            GitEffectState::Stopped
        } else if self
            .updates
            .iter()
            .all(|update| update.status == GitRefStatus::UpToDate)
        {
            GitEffectState::UpToDate
        } else {
            GitEffectState::Completed
        }
    }

    /// Unusual effects of the push.
    #[must_use]
    pub fn notable(&self) -> Vec<NotableEntry> {
        let mut notable = Vec::new();
        for update in &self.updates {
            if update.status == GitRefStatus::Forced {
                for code in [Notable::ForcePush, Notable::HistoryRewritten] {
                    notable.push(NotableEntry {
                        detail: Some(update.remote_ref.clone()),
                        ..NotableEntry::new(code)
                    });
                }
            }
        }
        if let Some(upstream) = &self.upstream {
            notable.push(NotableEntry {
                detail: Some(upstream.clone()),
                ..NotableEntry::new(Notable::UpstreamSet)
            });
        }
        if self.hooks_skipped {
            notable.push(NotableEntry::new(Notable::HooksSkipped));
        }
        if let Some(pack) = self.pack.filter(PackSummary::without_deltas_notable) {
            notable.push(NotableEntry {
                detail: Some(format!("{} bytes", pack.bytes)),
                ..NotableEntry::new(Notable::PackWithoutDeltas)
            });
        }
        if self.status_unknown {
            notable.push(NotableEntry::new(Notable::PushStatusUnknown));
        }
        notable.extend(self.transport_notable.iter().cloned());
        notable
    }

    /// Changes of files for the effect report.
    #[must_use]
    pub fn changes(&self) -> Vec<Change> {
        self.changed_files
            .iter()
            .map(|path| Change {
                path: value::Path::new(path.to_string_lossy().into_owned()),
                action: ChangeAction::Modify,
                ..Change::default()
            })
            .collect()
    }

    /// The effect record followed by one `git_ref_update` per update.
    #[must_use]
    pub fn records(&self, status: EffectStatus) -> Vec<Record> {
        let updates: Vec<GitRefUpdate> = self
            .updates
            .iter()
            .map(|update| update.record(&self.remote))
            .collect();
        let git = GitEffect {
            repo: value::Path::new(self.repo.to_string_lossy().into_owned()),
            state: self.state(),
            ref_updates: Some(updates.clone()),
            upstream: self.upstream.clone(),
            ..GitEffect::default()
        };
        let changes = self.changes();
        let codes: Vec<String> = self
            .notable()
            .iter()
            .map(|entry| entry.code.to_string())
            .collect();
        let effect = Effect {
            status,
            kind: COMMAND.to_owned(),
            changes: (!changes.is_empty()).then_some(changes),
            notable: (!codes.is_empty()).then_some(codes),
            git: Some(git),
            ..Effect::default()
        };
        std::iter::once(Record::from(effect))
            .chain(updates.into_iter().map(Record::from))
            .collect()
    }
}

/// Builds the error for the rejected updates.
fn rejected_error(outcome: &PushOutcome, rejected: &[&RefUpdate]) -> Error {
    let reason = rejected
        .first()
        .and_then(|update| update.reason.as_deref())
        .unwrap_or(RejectReason::Other.code());
    let names: Vec<String> = rejected
        .iter()
        .map(|update| {
            format!(
                "{} ({})",
                update.remote_ref,
                update
                    .reason
                    .as_deref()
                    .unwrap_or(RejectReason::Other.code())
            )
        })
        .collect();
    let details: Vec<serde_json::Value> = outcome
        .updates
        .iter()
        .map(|update| {
            serde_json::json!({
                "ref": update.remote_ref,
                "status": update.status.as_str(),
                "reason": update.reason,
            })
        })
        .collect();
    let error = Error::new(
        ErrorCode::GitPushRejected,
        format!(
            "the push of {} was rejected; {}",
            names.join(", "),
            advice(reason)
        ),
    )
    .with_problem(reason)
    .with_detail("ref_updates", serde_json::Value::Array(details));
    let repo = quote(&outcome.repo.to_string_lossy());
    let remote = quote(&outcome.remote);
    match reason {
        "non_fast_forward" | "fetch_first" => {
            error.with_fix(format!("git.pull {repo} remote: {remote}"))
        }
        "stale_info" => error.with_next_step(format!("git.fetch {repo} remote: {remote}")),
        _ => error,
    }
}

/// Returns the advice for the reason of the rejection.
fn advice(reason: &str) -> &'static str {
    match reason {
        "non_fast_forward" => "integrate the remote changes and push again",
        "fetch_first" => {
            "the remote has commits that are not present locally; fetch and integrate them, then push again"
        }
        "stale_info" => {
            "the remote reference changed since the last fetch; fetch and review the remote changes"
        }
        "already_exists" => "the tag exists on the remote; push with force: yes to replace it",
        "checked_out" => {
            "the branch is checked out in the remote working tree; push to a bare repository or to another branch"
        }
        "hook_declined" => "a hook of the remote declined the update; see the remote messages",
        "atomic_failed" => "another reference of the atomic push was rejected",
        "deletion_prohibited" => "the remote does not allow deleting references",
        REMOTE_REF_MISSING => "the remote reference does not exist; check the branch name",
        _ => "see the remote messages",
    }
}

/// Returns the quoted text.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Local refspec resolved against both repositories.
#[derive(Debug, Clone)]
struct Spec {
    local_ref: Option<String>,
    new: Option<ObjectId>,
    remote_ref: String,
    force: bool,
}

/// Where the remote repository is.
#[derive(Clone)]
enum Target {
    /// Repository on the local file system, served in process.
    Local(PathBuf),
    /// Address of a remote reached over HTTP or SSH, after the rewrites.
    Network(String),
}

impl std::fmt::Debug for Target {
    /// Writes the remote to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Local(path) => f.debug_tuple("Local").field(path).finish(),
            Self::Network(address) => f
                .debug_tuple("Network")
                .field(&redact_url(address))
                .finish(),
        }
    }
}

/// Remote of a push. `name` never holds credentials: for an address passed
/// instead of a remote name it is the address without user name and
/// password.
struct Remote {
    name: String,
    url: String,
    target: Target,
    fetch: Vec<String>,
}

impl std::fmt::Debug for Remote {
    /// Writes the debug form of the remote to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Remote")
            .field("name", &self.name)
            .field("url", &redact_url(&self.url))
            .field("target", &self.target)
            .field("fetch", &self.fetch)
            .finish()
    }
}

/// Plans a push from the repository containing `path`.
///
/// The remote is contacted to read its references; nothing is changed. The
/// result is applied with [`PlannedPush::apply`].
///
/// # Errors
///
/// Fails with `E_GIT_NOT_REPOSITORY` when `path` is not in a repository or
/// the remote is not one, `E_NOT_FOUND` for an unknown remote name,
/// `E_INVALID_VALUE` for an address that cannot be parsed,
/// `E_GIT_UNSUPPORTED` for `git://` and `ext::` addresses, `E_GIT_AUTH` when
/// the remote requires credentials that are missing or refused, `E_NETWORK`
/// when the remote cannot be reached, `E_GIT_REVISION` when the source of
/// the refspec does not resolve, `E_GIT_REF` for an invalid reference name
/// and `E_IO` when an object is missing.
pub fn plan_push(
    path: &Path,
    request: &PushRequest,
    network: &NetworkOptions,
) -> Result<PlannedPush> {
    if request.set_upstream && redact_url(&request.remote) != request.remote {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "set_upstream does not accept an address with credentials; use a configured remote name",
        )
        .with_problem("credentials_in_address"));
    }
    let repo = open_local(path, network.git_env.as_ref())?;
    let git_dir = repo.git_dir().to_path_buf();
    let common_dir = common_dir_of(&repo);
    let root = repo.workdir().unwrap_or(&git_dir).to_path_buf();
    let remote = resolve_remote(&repo, &root, &request.remote)?;
    let (advertisement, notes) = read_advertisement(&repo, &remote, network)?;
    let specs = specs(&repo, request, &advertisement)?;
    let lease = request
        .force_with_lease
        .as_deref()
        .map(|revision| resolve_source(&repo, revision).map(|(_, id)| id))
        .transpose()?;
    let mut updates = Vec::with_capacity(specs.len());
    for (position, spec) in specs.iter().enumerate() {
        let tracking_ref = tracking_name(&remote.fetch, &spec.remote_ref);
        let tracking = match &tracking_ref {
            Some(name) => send_pack::read_ref(&common_dir, name.as_bytes())?,
            None => None,
        };
        // The explicit lease names the pushed branch, which is the first
        // update; the tags added by `tags` have no lease of that kind.
        let expected = match (&request.force_with_lease, request.force) {
            (Some(_), _) if position == 0 => Some(lease),
            (_, ForceMode::Lease) => Some(tracking),
            _ => None,
        };
        let old = advertisement.find(spec.remote_ref.as_bytes().as_bstr());
        let force = spec.force || request.force == ForceMode::Yes;
        let (status, reason) = decide(&repo, spec, old, expected, force);
        updates.push(RefUpdate {
            local_ref: spec.local_ref.clone(),
            remote_ref: spec.remote_ref.clone(),
            tracking_ref,
            old,
            new: spec.new,
            status,
            reason: reason.map(str::to_owned),
        });
    }
    if request.atomic {
        fail_atomically(&mut updates);
    }
    let objects = count_objects(&repo, &updates, &advertisement)?;
    let upstream = request
        .set_upstream
        .then(|| upstream_of(&specs, &request.remote))
        .flatten();
    Ok(PlannedPush {
        pre_push: pre_push_hook(&repo, &common_dir),
        root,
        git_dir,
        common_dir,
        remote: remote.name,
        url: remote.url,
        target: remote.target,
        network: network.clone(),
        notes,
        updates,
        objects,
        upstream,
        hooks: request.hooks,
        atomic: request.atomic,
        hash: repo.object_hash(),
    })
}

/// Opens the repository containing `path`. With `env` the system and global
/// configuration is read as `git` reads it, so `url.*.insteadOf`, `http.*`,
/// `credential.*` and `user.*` apply.
fn open_local(path: &Path, env: Option<&GitEnv>) -> Result<gix::Repository> {
    for dir in path.ancestors() {
        if let Ok(mut repo) = gix::open_opts(dir, nurt_git::repo::open_options()) {
            if let Some(env) = env {
                apply_outer_config(&mut repo, env)?;
            }
            return Ok(repo);
        }
    }
    Err(Error::new(
        ErrorCode::GitNotRepository,
        format!(
            "`{}` is not inside a git repository; pass the path of a repository",
            path.display()
        ),
    ))
}

/// Applies the configuration of the environment to the repository.
fn apply_outer_config(repo: &mut gix::Repository, env: &GitEnv) -> Result<()> {
    let head = repo.head_name().ok().flatten();
    let outer =
        git_config::load_outer_layers(env, repo.git_dir(), head.as_ref().map(AsRef::as_ref))?;
    let plan = {
        let local = repo.config_snapshot();
        git_config::merge_overrides(&local, &outer, env)
    };
    plan.apply(repo)
}

/// Directory that holds references, `packed-refs`, reflogs other than
/// `HEAD`, the configuration and the hooks; it differs from the repository
/// directory in a linked working tree.
fn common_dir_of(repo: &gix::Repository) -> PathBuf {
    let git_dir = repo.git_dir();
    let common = repo.common_dir();
    if common == git_dir {
        return git_dir.to_path_buf();
    }
    let joined = git_dir.join(common);
    let resolved = std::fs::canonicalize(&joined).unwrap_or(joined);
    // `canonicalize` gives a Windows path the verbatim prefix `\\?\`, which
    // an absolute path of the log does not carry; a UNC path keeps it.
    match resolved
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
    {
        Some(plain) if !plain.starts_with("UNC\\") => PathBuf::from(plain),
        _ => resolved,
    }
}

/// Resolves the remote of the repository.
fn resolve_remote(repo: &gix::Repository, root: &Path, remote: &str) -> Result<Remote> {
    let config = repo.config_snapshot();
    let configured = ["pushurl", "url"].iter().find_map(|key| {
        config
            .string(format!("remote.{remote}.{key}").as_str())
            .map(|value| value.to_str_lossy().into_owned())
    });
    let fetch = config
        .strings(format!("remote.{remote}.fetch").as_str())
        .unwrap_or_default()
        .iter()
        .map(|value| value.to_str_lossy().into_owned())
        .collect();
    let url = match configured {
        Some(url) => url,
        None if is_address(remote) => remote.to_owned(),
        None => {
            return Err(Error::new(
                ErrorCode::NotFound,
                format!(
                    "remote `{remote}` is not configured; add remote.{remote}.url to the repository configuration or pass a URL or path"
                ),
            )
            .with_problem("unknown_remote"));
        }
    };
    let options = TransportOptions::new(HttpSettings::default())
        .with_rewrites(UrlRewrites::from_config(config.plumbing()));
    let parsed = connect::resolve_url(&url, Direction::Push, &options)?;
    let target = if parsed.scheme == gix::url::Scheme::File {
        let mut path = nurt_git_transport::local::repository_path(&parsed);
        if path.is_relative() {
            path = root.join(path);
        }
        Target::Local(path)
    } else {
        Target::Network(parsed.to_bstring().to_str_lossy().into_owned())
    };
    Ok(Remote {
        name: redact_url(remote),
        url,
        target,
        fetch,
    })
}

/// Returns whether the remote is given as an address.
fn is_address(remote: &str) -> bool {
    remote.contains(['/', '\\', ':']) || remote.starts_with('.')
}

/// Builds the options of the receiving side.
fn receive_options(identity: Identity, run_hooks: bool) -> ReceiveOptions {
    ReceiveOptions {
        agent: format!("nurt/{}", env!("CARGO_PKG_VERSION")),
        report_status_v2: true,
        run_hooks,
        identity,
    }
}

/// Sink of the advertisement read while planning; a plan sends nothing.
struct ReadOnlySink;

impl UpdateSink for ReadOnlySink {
    /// Rejects the plan of the file changes.
    fn apply(&mut self, _plan: &FilePlan, _accepted: &[RefCommand]) -> Result<()> {
        Err(Error::new(
            ErrorCode::Internal,
            "the plan of a push does not change references",
        ))
    }

    fn objects_written(&mut self, _git_dir: &Path) {}
}

/// Reads the advertisement of the remote.
fn read_advertisement(
    repo: &gix::Repository,
    remote: &Remote,
    network: &NetworkOptions,
) -> Result<(Advertisement, Vec<NotableEntry>)> {
    match &remote.target {
        Target::Local(path) => {
            let identity = Identity {
                name: BString::default(),
                email: BString::default(),
                seconds: 0,
                offset: 0,
            };
            let service = ReceivePack::open(path, receive_options(identity, false))?;
            let mut sink = ReadOnlySink;
            let (mut transport, _session) =
                receive::connect(service, &remote.url, None, &mut sink)?;
            Ok((send_pack::discover(&mut transport)?, Vec::new()))
        }
        Target::Network(address) => {
            let mut connection = NetworkConnection::open(repo, &remote.name, address, network)?;
            let advertisement = connection.discover()?;
            Ok((advertisement, connection.notable()))
        }
    }
}

/// Connection to a remote reached over HTTP or SSH.
struct NetworkConnection {
    transport: Box<dyn Transport>,
    credentials: Option<Credentials>,
    notes: Vec<NotableEntry>,
}

impl NetworkConnection {
    /// Opens the transport to the remote.
    fn open(
        repo: &gix::Repository,
        remote: &str,
        address: &str,
        network: &NetworkOptions,
    ) -> Result<Self> {
        let config = repo.config_snapshot();
        let file = config.plumbing();
        let env = network.lookup();
        let mut http = HttpSettings::resolve(file, address, Some(remote), &*env)
            .map_err(|failure| settings_error(&failure, address))?;
        if http.bearer.is_none() {
            http.bearer = bearer_token(&*env, address);
        }
        let notes = http.notes.iter().map(http_notable).collect();
        let mut options = TransportOptions::new(http);
        options.protocol = Protocol::V0;
        if let Some(ssh) = &network.ssh {
            options = options.with_ssh(ssh.clone());
        }
        let transport = connect::connect(address, Direction::Push, &options)?;
        let credentials =
            is_http(address).then(|| Credentials::new(file, address, CredentialOptions::new(env)));
        Ok(Self {
            transport,
            credentials,
            notes,
        })
    }

    /// Reads the advertisement; a remote that asks for credentials is asked
    /// once more with the credentials found for its address, as `git` does.
    fn discover(&mut self) -> Result<Advertisement> {
        let first = send_pack::discover(self.transport.as_mut());
        let Some(credentials) = &self.credentials else {
            return first;
        };
        match first.as_ref().err().and_then(refused_status) {
            None => return first,
            Some(HTTP_UNAUTHORIZED) => {}
            Some(status) => return Err(credentials.error(Some(status))),
        }
        let mut authenticate = credentials.authenticate();
        let url = self.transport.to_url().into_owned();
        let Ok(Some(answer)) = authenticate(Action::get_for_url(url)) else {
            return Err(credentials.error(Some(HTTP_UNAUTHORIZED)));
        };
        if self.transport.set_credentials(answer.credentials).is_err() {
            return Err(credentials.error(Some(HTTP_UNAUTHORIZED)));
        }
        let second = send_pack::discover(self.transport.as_mut());
        match second.as_ref().err().and_then(refused_status) {
            Some(status) => {
                drop(authenticate(answer.next.erase()));
                Err(credentials.error(Some(status)))
            }
            None => {
                if second.is_ok() {
                    drop(authenticate(answer.next.store()));
                }
                second
            }
        }
    }

    /// Returns the notable entries of the push.
    fn notable(&self) -> Vec<NotableEntry> {
        let mut notable = self.notes.clone();
        if let Some(credentials) = &self.credentials {
            notable.extend(credentials.report().notable);
        }
        notable
    }

    /// Builds the plan that stores the credentials.
    fn store_plan(&self) -> Result<Option<FilePlan>> {
        match &self.credentials {
            Some(credentials) => store_plan(&credentials.report().store_updates),
            None => Ok(None),
        }
    }
}

/// Plan that stores the files changed by the credential lookup. A file that
/// does not exist yet is not created, because `git credential-store`
/// creates it with mode 0600 and a recorded write of a new file does not
/// set the mode.
fn store_plan(updates: &[StoreUpdate]) -> Result<Option<FilePlan>> {
    let mut plan = FilePlan::new();
    for update in updates.iter().filter(|update| update.existed) {
        if std::fs::read(&update.path).is_ok_and(|current| current == update.contents) {
            continue;
        }
        let parent = update.path.parent().unwrap_or(&update.path);
        plan.replace_locked(parent, &update.path, update.contents.clone())?;
    }
    Ok((!plan.is_empty()).then_some(plan))
}

/// HTTP status behind a transport error that refused the request.
fn refused_status(error: &Error) -> Option<u16> {
    if error.code() != ErrorCode::GitAuth {
        return None;
    }
    match error.problem.as_deref() {
        Some(AUTHENTICATION_REQUIRED) => Some(HTTP_UNAUTHORIZED),
        Some(FORBIDDEN) => Some(HTTP_FORBIDDEN),
        _ => None,
    }
}

/// Returns whether the address uses HTTP.
fn is_http(address: &str) -> bool {
    address.starts_with("http://") || address.starts_with("https://")
}

/// Builds the notable entry of the HTTP note.
fn http_notable(note: &HttpNote) -> NotableEntry {
    match note {
        HttpNote::TlsVerificationDisabled => NotableEntry::new(Notable::TlsVerificationDisabled),
        HttpNote::OptionIgnored { key } => NotableEntry {
            detail: Some(key.clone()),
            ..NotableEntry::new(Notable::HttpOptionIgnored)
        },
    }
}

mod planning_and_transfer;
pub use self::planning_and_transfer::*;
#[cfg(test)]
#[path = "push/http_test.rs"]
mod http_tests;

#[cfg(test)]
#[path = "push/ssh_test.rs"]
mod ssh_tests;

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
