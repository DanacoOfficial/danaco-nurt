// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-ops::push::planning_and_transfer
// Responsibility:   Planning, application and transfer of a push: reference specifications, decisions, hooks and the command.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Builds the error for the failed network settings.
pub(super) fn settings_error(failure: &NetworkFailure, address: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!(
            "the HTTP settings for {} are invalid: {}; correct the http.* configuration of the repository",
            redact_url(address),
            failure.message()
        ),
    )
    .with_problem(failure.problem().as_str())
}

/// Builds the marker of the remote that was updated.
pub(super) fn remote_updated(address: &str, count: usize) -> IrreversibleEntry {
    IrreversibleEntry {
        count: Some(u64::try_from(count).unwrap_or(u64::MAX)),
        detail: Some(redact_url(address)),
        ..IrreversibleEntry::new(Irreversible::RemoteRefUpdated)
    }
}

/// Builds the specifications of the updates of the request.
pub(super) fn specs(
    repo: &gix::Repository,
    request: &PushRequest,
    advertisement: &Advertisement,
) -> Result<Vec<Spec>> {
    let mut specs = vec![parse_spec(
        repo,
        &request.branch,
        request.delete,
        advertisement,
    )?];
    if request.tags {
        for (name, id) in local_tags(repo)? {
            if specs.iter().all(|spec| spec.remote_ref != name) {
                specs.push(Spec {
                    local_ref: Some(name.clone()),
                    new: Some(id),
                    remote_ref: name,
                    force: false,
                });
            }
        }
    }
    Ok(specs)
}

/// Parses the specification of the update.
pub(super) fn parse_spec(
    repo: &gix::Repository,
    text: &str,
    delete: bool,
    advertisement: &Advertisement,
) -> Result<Spec> {
    let (force, text) = match text.trim().strip_prefix('+') {
        Some(rest) => (true, rest),
        None => (false, text.trim()),
    };
    let deletion = |name: &str| -> Result<Spec> {
        Ok(Spec {
            local_ref: None,
            new: None,
            remote_ref: qualify(name, None, advertisement)?,
            force,
        })
    };
    match text.split_once(':') {
        _ if text.is_empty() => Err(invalid_spec(text)),
        None if delete => deletion(text),
        Some(_) if delete => Err(invalid_spec(text)),
        Some(("", dst)) => deletion(dst),
        Some((src, dst)) => {
            let (local_ref, id) = resolve_source(repo, src)?;
            let remote_ref = qualify(dst, local_ref.as_deref(), advertisement)?;
            Ok(Spec {
                local_ref,
                new: Some(id),
                remote_ref,
                force,
            })
        }
        None => {
            let (local_ref, id) = resolve_source(repo, text)?;
            let remote_ref = local_ref.clone().ok_or_else(|| {
                Error::new(
                    ErrorCode::GitRevision,
                    format!(
                        "`{text}` is not a branch or tag; name the remote reference as `{text}:refs/heads/<name>`"
                    ),
                )
                .with_problem("no_destination")
            })?;
            Ok(Spec {
                local_ref,
                new: Some(id),
                remote_ref,
                force,
            })
        }
    }
}

/// Builds the error for the invalid specification.
pub(super) fn invalid_spec(text: &str) -> Error {
    Error::new(
        ErrorCode::GitRef,
        format!("`{text}` is not a valid refspec; use a branch name, `src:dst` or `:dst`"),
    )
    .with_problem("invalid_refspec")
}

/// Resolves the source of the update.
pub(super) fn resolve_source(
    repo: &gix::Repository,
    source: &str,
) -> Result<(Option<String>, ObjectId)> {
    let revision_error = |error: &dyn std::fmt::Display| {
        Error::new(
            ErrorCode::GitRevision,
            format!("`{source}` does not name a local branch, tag or commit: {error}"),
        )
        .with_problem("unknown_revision")
    };
    if source == "HEAD" {
        let id = repo
            .head_id()
            .map_err(|error| revision_error(&error))?
            .detach();
        let name = repo
            .head_name()
            .ok()
            .flatten()
            .map(|name| name.as_bstr().to_str_lossy().into_owned());
        return Ok((name, id));
    }
    if let Ok(Some(mut reference)) = repo.try_find_reference(source) {
        let name = reference.name().as_bstr().to_str_lossy().into_owned();
        let id = match reference.target().try_id() {
            Some(id) => id.to_owned(),
            None => reference
                .peel_to_id()
                .map_err(|error| revision_error(&error))?
                .detach(),
        };
        return Ok((Some(name), id));
    }
    let id = repo
        .rev_parse_single(source)
        .map_err(|error| revision_error(&error))?
        .detach();
    Ok((None, id))
}

/// Qualifies the destination name of the update.
pub(super) fn qualify(
    dst: &str,
    source: Option<&str>,
    advertisement: &Advertisement,
) -> Result<String> {
    let name = if dst.starts_with("refs/") || dst == "HEAD" {
        dst.to_owned()
    } else if let Some(known) = ["refs/heads/", "refs/tags/"]
        .iter()
        .map(|prefix| format!("{prefix}{dst}"))
        .find(|name| advertisement.find(name.as_bytes().as_bstr()).is_some())
    {
        known
    } else if source.is_some_and(|name| name.starts_with("refs/tags/")) {
        format!("refs/tags/{dst}")
    } else {
        format!("refs/heads/{dst}")
    };
    send_pack::validate_name(name.as_bytes())?;
    Ok(name)
}

/// Returns the local tags with their objects.
pub(super) fn local_tags(repo: &gix::Repository) -> Result<Vec<(String, ObjectId)>> {
    let read_error = |error: &dyn std::fmt::Display| {
        Error::new(
            ErrorCode::Io,
            format!("reading the local tags failed: {error}"),
        )
    };
    let platform = repo.references().map_err(|error| read_error(&error))?;
    let mut tags = Vec::new();
    for reference in platform
        .prefixed(b"refs/tags/".as_bstr())
        .map_err(|error| read_error(&error))?
    {
        let reference = reference.map_err(|error| read_error(&error))?;
        if let Some(id) = reference.target().try_id() {
            let name = reference.name().as_bstr().to_str_lossy().into_owned();
            tags.push((name, id.to_owned()));
        }
    }
    tags.sort();
    Ok(tags)
}

/// Remote-tracking reference of `remote_ref` according to the fetch
/// refspecs of the remote.
pub(super) fn tracking_name(fetch: &[String], remote_ref: &str) -> Option<String> {
    for spec in fetch {
        let spec = spec.trim_start_matches('+');
        let Some((src, dst)) = spec.split_once(':') else {
            continue;
        };
        match (src.split_once('*'), dst.split_once('*')) {
            (Some((src_prefix, src_suffix)), Some((dst_prefix, dst_suffix))) => {
                let middle = remote_ref
                    .strip_prefix(src_prefix)
                    .and_then(|rest| rest.strip_suffix(src_suffix));
                if let Some(middle) = middle {
                    return Some(format!("{dst_prefix}{middle}{dst_suffix}"));
                }
            }
            (None, None) if src == remote_ref && !dst.is_empty() => return Some(dst.to_owned()),
            _ => {}
        }
    }
    None
}

/// Decides the status of the update.
pub(super) fn decide(
    repo: &gix::Repository,
    spec: &Spec,
    old: Option<ObjectId>,
    lease: Option<Option<ObjectId>>,
    force: bool,
) -> (GitRefStatus, Option<&'static str>) {
    let stale = lease.is_some_and(|expected| expected != old);
    let Some(new) = spec.new else {
        return match old {
            None => (GitRefStatus::Error, Some(REMOTE_REF_MISSING)),
            Some(_) if stale => rejected(RejectReason::StaleInfo),
            Some(_) => (GitRefStatus::Deleted, None),
        };
    };
    if old == Some(new) {
        return (GitRefStatus::UpToDate, None);
    }
    if stale {
        return rejected(RejectReason::StaleInfo);
    }
    let Some(old) = old else {
        return (GitRefStatus::New, None);
    };
    let forced = force || lease.is_some();
    if spec.remote_ref.starts_with("refs/tags/") && !forced {
        return rejected(RejectReason::AlreadyExists);
    }
    if is_ancestor(repo, old, new) {
        return (GitRefStatus::Updated, None);
    }
    if forced {
        return (GitRefStatus::Forced, None);
    }
    if repo.has_object(old) {
        rejected(RejectReason::NonFastForward)
    } else {
        rejected(RejectReason::FetchFirst)
    }
}

/// Returns the status and the reason of the rejection.
pub(super) fn rejected(reason: RejectReason) -> (GitRefStatus, Option<&'static str>) {
    (GitRefStatus::Rejected, Some(reason.code()))
}

/// Returns whether the old object is an ancestor of the new object.
pub(super) fn is_ancestor(repo: &gix::Repository, old: ObjectId, new: ObjectId) -> bool {
    repo.has_object(old)
        && repo
            .merge_base(old, new)
            .is_ok_and(|base| base.is_some_and(|base| base.detach() == old))
}

/// Fails all updates when one of them was rejected.
pub(super) fn fail_atomically(updates: &mut [RefUpdate]) {
    if !updates.iter().any(RefUpdate::is_rejected) {
        return;
    }
    for update in updates.iter_mut().filter(|update| update.is_sent()) {
        update.reject(RejectReason::AtomicFailed.code());
    }
}

/// Counts the objects that the updates transfer.
pub(super) fn count_objects(
    repo: &gix::Repository,
    updates: &[RefUpdate],
    advertisement: &Advertisement,
) -> Result<u64> {
    let tips: Vec<ObjectId> = updates
        .iter()
        .filter(|update| update.is_sent())
        .filter_map(|update| update.new)
        .collect();
    if tips.is_empty() {
        return Ok(0);
    }
    let mut known: Vec<ObjectId> = advertisement
        .refs()
        .iter()
        .map(|advertised| advertised.id)
        .collect();
    known.extend_from_slice(advertisement.extra_haves());
    let objects = send_pack::objects_to_send(repo, &tips, &known, &AtomicBool::new(false))?;
    Ok(u64::try_from(objects.len()).unwrap_or(u64::MAX))
}

/// Returns the upstream of the specifications for the remote.
pub(super) fn upstream_of(specs: &[Spec], remote: &str) -> Option<Upstream> {
    let spec = specs.first()?;
    let local_ref = spec.local_ref.clone()?;
    let branch = local_ref.strip_prefix("refs/heads/")?.to_owned();
    Some(Upstream {
        local_ref,
        branch,
        remote: remote.to_owned(),
        merge: spec.remote_ref.clone(),
    })
}

/// Returns the pre-push hook of the repository.
pub(super) fn pre_push_hook(repo: &gix::Repository, common_dir: &Path) -> Option<PathBuf> {
    let config = repo.config_snapshot();
    let dir = config
        .trusted_path("core.hooksPath")
        .ok()
        .flatten()
        .map_or_else(
            || common_dir.join("hooks"),
            |path| repo.workdir().unwrap_or(common_dir).join(path),
        );
    let hook = dir.join("pre-push");
    is_executable(&hook).then_some(hook)
}

/// Returns whether the file is executable.
pub(super) fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Changes of the local repository that follow the accepted updates.
pub(super) struct LocalRefs {
    pub(super) git_dir: PathBuf,
    pub(super) common_dir: PathBuf,
    pub(super) identity: Identity,
    pub(super) policy: LogPolicy,
    pub(super) updates: Vec<RefUpdate>,
    pub(super) upstream: Option<Upstream>,
}

impl LocalRefs {
    /// Returns whether the update is among the accepted references.
    pub(super) fn follows(update: &RefUpdate, accepted: &[BString]) -> bool {
        update.status == GitRefStatus::UpToDate
            || accepted
                .iter()
                .any(|name| name.as_bytes() == update.remote_ref.as_bytes())
    }

    /// Plans the changes of the files for the accepted references.
    pub(super) fn plan(&self, accepted: &[BString]) -> Result<(FilePlan, bool)> {
        let mut edits = Vec::new();
        for update in self
            .updates
            .iter()
            .filter(|update| Self::follows(update, accepted))
        {
            let Some(tracking) = &update.tracking_ref else {
                continue;
            };
            let current = send_pack::read_ref(&self.common_dir, tracking.as_bytes())?;
            let target = match update.status {
                GitRefStatus::Deleted => None,
                _ => update.new,
            };
            if current != target {
                edits.push(RefEdit {
                    name: tracking.as_str().into(),
                    old: current,
                    new: target,
                    message: TRACKING_MESSAGE.to_owned(),
                });
            }
        }
        let mut plan = FilePlan::new();
        plan_ref_edits_in(
            &self.common_dir,
            &self.git_dir,
            &edits,
            &self.identity,
            self.policy,
            &mut plan,
        )?;
        let upstream = self.upstream.as_ref().filter(|upstream| {
            self.updates.iter().any(|update| {
                update.local_ref.as_deref() == Some(upstream.local_ref.as_str())
                    && Self::follows(update, accepted)
            })
        });
        if let Some(upstream) = upstream {
            plan_upstream(&self.common_dir, upstream, &mut plan)?;
        }
        Ok((plan, upstream.is_some()))
    }
}

/// Plans the update of the upstream configuration.
pub(super) fn plan_upstream(
    common_dir: &Path,
    upstream: &Upstream,
    plan: &mut FilePlan,
) -> Result<()> {
    let path = common_dir.join("config");
    let bytes = std::fs::read(&path).map_err(|error| {
        Error::new(
            ErrorCode::Io,
            format!("reading `{}` failed: {error}", path.display()),
        )
    })?;
    let updated = set_upstream_config(&bytes, &upstream.branch, &upstream.remote, &upstream.merge);
    if updated != bytes {
        plan.replace_locked(common_dir, &path, updated)?;
    }
    Ok(())
}

/// Sets `branch.<branch>.remote` and `branch.<branch>.merge` in the text of
/// a configuration file; existing values are replaced in place and missing
/// keys are added at the end of the section, as `git config` does.
pub(super) fn set_upstream_config(text: &[u8], branch: &str, remote: &str, merge: &str) -> Vec<u8> {
    let header = format!("[branch \"{}\"]", escape_subsection(branch));
    let wanted = [
        ("remote", config_value(remote)),
        ("merge", config_value(merge)),
    ];
    let mut lines: Vec<Vec<u8>> = text.lines_with_terminator().map(<[u8]>::to_vec).collect();
    if let Some(last) = lines.last_mut()
        && !last.ends_with(b"\n")
    {
        last.push(b'\n');
    }
    let Some(start) = lines
        .iter()
        .position(|line| line.trim() == header.as_bytes())
    else {
        let mut out = lines.concat();
        out.extend_from_slice(header.as_bytes());
        out.push(b'\n');
        for (key, value) in &wanted {
            out.extend_from_slice(format!("\t{key} = {value}\n").as_bytes());
        }
        return out;
    };
    let body = start + 1;
    let end = lines
        .get(body..)
        .unwrap_or_default()
        .iter()
        .position(|line| line.trim_start().starts_with(b"["))
        .map_or(lines.len(), |offset| body + offset);
    let mut missing = Vec::new();
    for (key, value) in &wanted {
        let existing = lines
            .get(body..end)
            .unwrap_or_default()
            .iter()
            .position(|line| config_key(line) == Some(*key));
        match existing {
            Some(offset) => {
                if let Some(slot) = lines.get_mut(body + offset) {
                    *slot = format!("\t{key} = {value}\n").into_bytes();
                }
            }
            None => missing.push(format!("\t{key} = {value}\n").into_bytes()),
        }
    }
    let mut out = lines.get(..end).unwrap_or_default().concat();
    for line in missing {
        out.extend_from_slice(&line);
    }
    out.extend_from_slice(&lines.get(end..).unwrap_or_default().concat());
    out
}

/// Escapes a section subname as `git config` does: `\` and `"` get a
/// backslash.
pub(super) fn escape_subsection(name: &str) -> String {
    name.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Returns the configuration key of the line.
pub(super) fn config_key(line: &[u8]) -> Option<&'static str> {
    let key = line.split_str(b"=").next()?.trim().to_ascii_lowercase();
    match key.as_slice() {
        b"remote" => Some("remote"),
        b"merge" => Some("merge"),
        _ => None,
    }
}

/// Returns the configuration value, quoted when needed.
pub(super) fn config_value(value: &str) -> String {
    if value.contains([' ', '#', ';', '"', '\\', '\t']) {
        quote(value)
    } else {
        value.to_owned()
    }
}

/// Sink of the reference changes accepted by the remote: the changes of a
/// local remote, the remote-tracking references, the upstream configuration
/// and the credential files are declared in one call of the transaction.
pub(super) struct PushSink<'t> {
    pub(super) tx: &'t mut dyn MutationTx,
    pub(super) local: LocalRefs,
    pub(super) applied: bool,
    pub(super) upstream_set: bool,
    pub(super) changed: Vec<PathBuf>,
    pub(super) store: Option<FilePlan>,
    /// Keys of new SSH hosts accepted by the connection, appended to the
    /// known hosts file of Nurt with the other changes.
    pub(super) host_keys: Option<FilePlan>,
    pub(super) remote_updated: usize,
}

impl PushSink<'_> {
    /// Applies the plans of the remote and the local repository.
    pub(super) fn apply_plans(
        &mut self,
        remote: Option<&FilePlan>,
        accepted: &[BString],
    ) -> Result<()> {
        let (local, upstream_set) = self.local.plan(accepted)?;
        let store = self.store.take();
        let mut plans = Vec::with_capacity(3);
        plans.extend(remote);
        plans.push(&local);
        let repository_plans = plans.len();
        plans.extend(store.as_ref());
        let host_keys = self.host_keys.take();
        plans.extend(host_keys.as_ref());
        send_pack::preserve_and_apply(&mut *self.tx, &plans)?;
        for plan in plans.iter().take(repository_plans) {
            self.changed.extend(plan.changed_files());
        }
        self.applied = true;
        self.upstream_set = upstream_set;
        Ok(())
    }

    /// Finishes the transfer for the accepted references.
    pub(super) fn finish(&mut self, accepted: &[BString]) -> Result<()> {
        if self.applied {
            return Ok(());
        }
        self.apply_plans(None, accepted)
    }
}

impl UpdateSink for PushSink<'_> {
    /// Applies the plan of the file changes.
    fn apply(&mut self, plan: &FilePlan, accepted: &[RefCommand]) -> Result<()> {
        let names: Vec<BString> = accepted
            .iter()
            .map(|command| command.name.clone())
            .collect();
        self.apply_plans(Some(plan), &names)
    }

    /// Records the objects written to the repository.
    fn objects_written(&mut self, git_dir: &Path) {
        if let Ok(repo) = AbsPath::new(git_dir) {
            self.tx.record_exempt(ExemptWrite::ObjectStore { repo });
        }
    }
}

impl PlannedPush {
    /// Updates as planned.
    #[must_use]
    pub fn updates(&self) -> &[RefUpdate] {
        &self.updates
    }

    /// Irreversible effect of the push: updates sent to a remote that is not
    /// on the local file system.
    #[must_use]
    pub fn irreversible(&self) -> Option<IrreversibleEntry> {
        let Target::Network(address) = &self.target else {
            return None;
        };
        let count = self
            .updates
            .iter()
            .filter(|update| update.is_sent())
            .count();
        (count > 0).then(|| remote_updated(address, count))
    }

    /// Outcome of the push as planned, shown by a preview.
    #[must_use]
    pub fn preview(&self) -> PushOutcome {
        PushOutcome {
            repo: self.root.clone(),
            remote: self.remote.clone(),
            updates: self.updates.clone(),
            objects: self.objects,
            upstream: self
                .upstream
                .as_ref()
                .map(|upstream| format!("{}/{}", upstream.remote, upstream.branch)),
            transport_notable: self.notes.clone(),
            ..PushOutcome::default()
        }
    }

    /// Runs the `pre-push` hook, sends the updates and moves the
    /// remote-tracking references through `tx`.
    ///
    /// Every target of the transaction is declared before the first change.
    /// When a step fails after updates were sent to a remote that is not on
    /// the local file system, the error has `effect_applied` set and lists
    /// the references sent in its details.
    ///
    /// # Errors
    ///
    /// Fails with `E_GIT_HOOK` when the `pre-push` hook declines,
    /// `E_GIT_PROTOCOL` when the remote breaks the protocol, `E_STALE` when
    /// a reference changed after the plan, `E_GIT_LOCKED` when a lock file
    /// exists and with the errors of the log; the caller rolls the
    /// transaction back. Rejected updates are not errors here; see
    /// [`PushOutcome::check`].
    pub fn apply(self, tx: &mut dyn MutationTx, context: &PushContext<'_>) -> Result<PushOutcome> {
        let mut repo = open_local(&self.root, self.network.git_env.as_ref())?;
        repo.objects.prevent_pack_unload();
        let hooks_skipped = self.run_pre_push(context)?;
        let mut outcome = self.preview();
        outcome.hooks_skipped = hooks_skipped;
        outcome.upstream = None;
        let mut sink = PushSink {
            tx,
            local: LocalRefs {
                git_dir: self.git_dir.clone(),
                common_dir: self.common_dir.clone(),
                identity: context.identity.clone(),
                policy: LogPolicy::of(&repo),
                updates: self.updates.clone(),
                upstream: self.upstream.clone(),
            },
            applied: false,
            upstream_set: false,
            changed: Vec::new(),
            store: None,
            host_keys: None,
            remote_updated: 0,
        };
        self.execute(&repo, &mut sink, context, outcome)
            .map_err(|error| self.with_remote_effect(error, sink.remote_updated))
    }

    /// Executes the push.
    pub(super) fn execute(
        &self,
        repo: &gix::Repository,
        sink: &mut PushSink<'_>,
        context: &PushContext<'_>,
        mut outcome: PushOutcome,
    ) -> Result<PushOutcome> {
        let commands: Vec<RefCommand> = self
            .updates
            .iter()
            .filter(|update| update.is_sent())
            .map(|update| update.command(self.hash))
            .collect();
        if !commands.is_empty() {
            let sent = match &self.target {
                Target::Local(path) => {
                    self.transfer_local(repo, path, &commands, sink, context, &mut outcome)?
                }
                Target::Network(address) => {
                    self.transfer_network(repo, address, &commands, sink, &mut outcome)?
                }
            };
            merge_report(&mut outcome.updates, sent.report.as_ref());
            outcome.status_unknown = sent.report.is_none()
                || outcome
                    .updates
                    .iter()
                    .any(|update| update.reason.as_deref() == Some(NOT_REPORTED));
            outcome.objects = sent.pack.map_or(0, |pack| pack.objects);
            outcome.pack = sent.pack;
            outcome.remote_messages = sent.remote_messages;
        }
        let accepted: Vec<BString> = outcome
            .updates
            .iter()
            .filter(|update| update.is_sent())
            .map(|update| update.remote_ref.as_str().into())
            .collect();
        sink.finish(&accepted)?;
        if sink.upstream_set {
            outcome.upstream = self.preview().upstream;
        }
        outcome.changed_files = std::mem::take(&mut sink.changed);
        Ok(outcome)
    }

    /// Marks an error raised after updates reached a remote outside the
    /// local file system: the remote keeps them although the transaction is
    /// rolled back.
    pub(super) fn with_remote_effect(&self, mut error: Error, sent: usize) -> Error {
        let Target::Network(address) = &self.target else {
            return error;
        };
        if sent == 0 {
            return error;
        }
        let refs: Vec<&str> = self
            .updates
            .iter()
            .filter(|update| update.is_sent())
            .map(|update| update.remote_ref.as_str())
            .collect();
        error = error
            .with_detail("remote", serde_json::Value::from(redact_url(address)))
            .with_detail("remote_refs_sent", serde_json::Value::from(refs));
        error.effect_applied = true;
        error
    }

    /// Runs the pre-push hook.
    pub(super) fn run_pre_push(&self, context: &PushContext<'_>) -> Result<bool> {
        let Some(hook) = &self.pre_push else {
            return Ok(false);
        };
        if !self.updates.iter().any(RefUpdate::is_sent) {
            return Ok(false);
        }
        let host = match context.host {
            Some(host) if self.hooks => host,
            _ => return Ok(true),
        };
        let stdin = pre_push_input(&self.updates, self.hash);
        let args = vec![self.remote.clone(), redact_url(&self.url)];
        let output =
            ProcessHooks::new(host, context.cancel).run(hook, &args, &stdin, &self.root, &[])?;
        if output.success {
            return Ok(false);
        }
        Err(Error::new(
            ErrorCode::GitHook,
            "the pre-push hook declined the push; correct the problem reported by the hook and push again",
        )
        .with_problem("pre_push_declined")
        .with_detail(
            "output",
            serde_json::Value::String(output.output.to_str_lossy().trim_end().to_owned()),
        ))
    }

    /// Builds the options of the sending side.
    pub(super) fn send_options(&self) -> SendOptions {
        SendOptions {
            atomic: self.atomic,
            ..SendOptions::default()
        }
    }

    /// Transfers the objects to the local repository.
    pub(super) fn transfer_local(
        &self,
        repo: &gix::Repository,
        path: &Path,
        commands: &[RefCommand],
        sink: &mut PushSink<'_>,
        context: &PushContext<'_>,
        outcome: &mut PushOutcome,
    ) -> Result<SendOutcome> {
        let runner = context
            .host
            .filter(|_| self.hooks)
            .map(|host| ProcessHooks::new(host, context.cancel));
        let hooks = runner.as_ref().map(|runner| runner as &dyn HookRunner);
        let options = receive_options(context.identity.clone(), self.hooks);
        let service = ReceivePack::open(path, options)?;
        let (mut transport, session) = receive::connect(service, &self.url, hooks, sink)?;
        let sent = send_pack::discover(&mut transport).and_then(|advertisement| {
            send_pack::send(
                &mut transport,
                repo,
                &advertisement,
                commands,
                &[],
                &self.send_options(),
                &AtomicBool::new(false),
            )
        });
        drop(transport);
        let summary = session.finish();
        drop(session);
        let sent = sent?;
        if let Some(mut summary) = summary? {
            if let Some(error) = summary.update_error.take() {
                return Err(error);
            }
            outcome.hooks_skipped |= summary.hooks_skipped;
        }
        Ok(sent)
    }

    /// Sends the updates over HTTP or SSH. The local changes that follow are
    /// checked for locks and names before anything is sent. Updates the
    /// remote may have applied are marked irreversible, including those of a
    /// request that failed after it was sent.
    pub(super) fn transfer_network(
        &self,
        repo: &gix::Repository,
        address: &str,
        commands: &[RefCommand],
        sink: &mut PushSink<'_>,
        outcome: &mut PushOutcome,
    ) -> Result<SendOutcome> {
        let mut connection = NetworkConnection::open(repo, &self.remote, address, &self.network)?;
        let advertisement = connection.discover()?;
        let store = connection.store_plan()?;
        let accepted_keys = self
            .network
            .ssh
            .as_ref()
            .map(|ssh| ssh.host_keys.take())
            .unwrap_or_default();
        if !accepted_keys.is_empty() {
            sink.host_keys = Some(nurt_git_transport::ssh::host_keys_plan(&accepted_keys)?);
        }
        let names: Vec<BString> = commands
            .iter()
            .map(|command| command.name.clone())
            .collect();
        sink.local.plan(&names)?;
        let sent = send_pack::send(
            connection.transport.as_mut(),
            repo,
            &advertisement,
            commands,
            &[],
            &self.send_options(),
            &AtomicBool::new(false),
        );
        let accepted = match &sent {
            Ok(SendOutcome {
                report: Some(report),
                ..
            }) => commands
                .iter()
                .filter(|command| {
                    report
                        .get(command.name.as_slice())
                        .is_some_and(|entry| matches!(entry.status, RefStatus::Ok))
                })
                .count(),
            Ok(_) | Err(_) => commands.len(),
        };
        if accepted > 0 {
            sink.tx.mark_irreversible(remote_updated(address, accepted));
            sink.remote_updated = accepted;
        }
        outcome.transport_notable = connection.notable();
        if sent.is_ok() {
            sink.store = store;
        }
        sent
    }
}

/// Builds the input of the pre-push hook.
pub(super) fn pre_push_input(updates: &[RefUpdate], hash: gix::hash::Kind) -> Vec<u8> {
    let null = ObjectId::null(hash);
    let mut stdin = Vec::new();
    for update in updates.iter().filter(|update| update.is_sent()) {
        let (local, new) = match (update.status, update.new) {
            (GitRefStatus::Deleted, _) | (_, None) => ("(delete)".to_owned(), null),
            (_, Some(new)) => (
                update.local_ref.clone().unwrap_or_else(|| new.to_string()),
                new,
            ),
        };
        let old = update.old.unwrap_or(null);
        stdin.extend_from_slice(format!("{local} {new} {} {old}\n", update.remote_ref).as_bytes());
    }
    stdin
}

/// Merges the report of the remote into the updates.
pub(super) fn merge_report(updates: &mut [RefUpdate], report: Option<&PushReport>) {
    let Some(report) = report else {
        return;
    };
    for update in updates.iter_mut().filter(|update| update.is_sent()) {
        match report
            .get(update.remote_ref.as_bytes())
            .map(|entry| &entry.status)
        {
            Some(RefStatus::Ok) => {}
            Some(RefStatus::Rejected(text)) => update.reject(RejectReason::classify(text).code()),
            None => {
                update.status = GitRefStatus::Error;
                update.reason = Some(NOT_REPORTED.to_owned());
            }
        }
    }
}

/// Identity of reflog entries: `GIT_COMMITTER_NAME` and
/// `GIT_COMMITTER_EMAIL`, then `user.name` and `user.email` of the
/// repository, then the account and host names; the time of the clock in the
/// local time zone of the host.
pub(super) fn identity_of(ctx: &ExecCtx, repo: &gix::Repository) -> Identity {
    let host = ctx.host();
    let var = |name: &str| {
        host.env_var(name)
            .and_then(|value| value.into_string().ok())
            .filter(|value| !value.is_empty())
    };
    let config = repo.config_snapshot();
    let setting = |key: &str| {
        config
            .string(key)
            .map(|value| value.to_str_lossy().into_owned())
    };
    let info = host.info();
    let name = var("GIT_COMMITTER_NAME")
        .or_else(|| setting("user.name"))
        .unwrap_or_else(|| info.user.clone());
    let email = var("GIT_COMMITTER_EMAIL")
        .or_else(|| setting("user.email"))
        .unwrap_or_else(|| format!("{}@{}", info.user, info.hostname));
    let since_epoch = ctx.clock().now().unix_nanos();
    let seconds = i64::try_from(since_epoch.div_euclid(NANOSECONDS_PER_SECOND)).unwrap_or_default();
    let offset = jiff::tz::TimeZone::get(&info.timezone)
        .or_else(|_| jiff::tz::TimeZone::posix(&info.timezone))
        .ok()
        .zip(jiff::Timestamp::from_second(seconds).ok())
        .map_or(0, |(tz, instant)| tz.to_offset(instant).seconds());
    Identity {
        name: name.into(),
        email: email.into(),
        seconds,
        offset,
    }
}

/// Builds the push request from the arguments.
pub(super) fn request_of(arguments: &BoundArgs) -> Result<(PathBuf, PushRequest)> {
    let repo = args::path(arguments, "repo")?;
    let mut request = PushRequest::new(args::required_text(arguments, "branch")?);
    if let Some(remote) = args::text(arguments, "remote")? {
        request.remote = remote;
    }
    request.force = ForceMode::from_value(arguments.value("force"))?;
    request.force_with_lease = args::text(arguments, "force_with_lease")?;
    request.tags = args::flag(arguments, "tags")?;
    request.set_upstream = args::flag(arguments, "set_upstream")?;
    request.delete = args::flag(arguments, "delete")?;
    Ok((repo, request))
}

/// Call repeated with an accepted host key in the fix of host key errors; it
/// keeps every parameter that changes what the push does.
pub(super) fn retry_command(repo: &Path, request: &PushRequest) -> String {
    let mut call = format!(
        "{COMMAND} {} remote: {} branch: {}",
        quote(&repo.to_string_lossy()),
        quote(&redact_url(&request.remote)),
        quote(&request.branch)
    );
    if request.force != ForceMode::No {
        call.push_str(&format!(" force: {}", request.force.as_str()));
    }
    if let Some(lease) = &request.force_with_lease {
        call.push_str(&format!(" force_with_lease: {}", quote(lease)));
    }
    for (name, set) in [
        ("tags", request.tags),
        ("set_upstream", request.set_upstream),
        ("delete", request.delete),
    ] {
        if set {
            call.push_str(&format!(" {name}: true"));
        }
    }
    call
}

/// Stage implementation of `git.push`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PushCommand;

impl StageImpl for PushCommand {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for PushCommand {
    /// Plans the push for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let (repo, request) = request_of(args)?;
        let mut network = NetworkOptions::from_ctx(ctx);
        if let Some(ssh) = network.ssh.as_mut() {
            ssh.accept_host_key = args::text(args, "accept_host_key")?;
            ssh.retry_command = Some(retry_command(&repo, &request));
        }
        let planned = plan_push(&repo, &request, &network)?;
        let preview = planned.preview();
        let mut plan = EffectPlan::new();
        plan.notable = preview.notable();
        plan.irreversible.extend(planned.irreversible());
        plan.preview = preview.records(EffectStatus::Planned);
        plan.bulk = planned
            .updates
            .iter()
            .filter(|update| update.is_sent())
            .count()
            > 1;
        Ok(plan.with_state(planned))
    }

    /// Applies the planned push.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let planned = plan
            .take_state::<PlannedPush>()
            .ok_or_else(|| Error::new(ErrorCode::Internal, "the plan of git.push is missing"))?;
        let identity = identity_of(
            ctx,
            &open_local(&planned.root, planned.network.git_env.as_ref())?,
        );
        let context = PushContext {
            identity,
            host: ctx.process(),
            cancel: ctx.cancel(),
        };
        let outcome = planned.apply(tx, &context)?;
        outcome.check().map_err(|mut error| {
            error.effect_applied = !outcome.changed_files.is_empty();
            error
        })?;
        let records = outcome.records(EffectStatus::Ok);
        let mut result = EffectOutcome::new(StageOutput::records(RecordStream::new(
            records.into_iter().map(Ok),
        )));
        result.changes = outcome.changes();
        result.notable = outcome.notable();
        Ok(result)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
