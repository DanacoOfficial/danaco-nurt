// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::zones
// Responsibility:   Zones of risk: the rule that decides which effects need an approval.
// Dependencies:     nurt_contracts, nurt_plan, nurt_report
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Zones of risk: the rule that decides which effects need an approval.
//!
//! The rule is deterministic and reads its facts from data: the catalog
//! (the effect and the reversibility of the bound command, which already
//! reflect the selected action), the planned changes, the call options, the
//! configuration and the host. It never looks at the name of a command.
//!
//! The **free zone** holds what a program may change without an approval,
//! below the thresholds of a large change: the project directory (the `base`
//! of the call and the [`ProjectRoots`] of the host: the directory of the
//! `.nurt.toml` that applies and the `scope.base` and `scope.project_roots`
//! that no project file set), the entries of `scope.free_dirs` and the
//! temporary directory of the host.
//!
//! The **zone that needs approval** is everything else that a program can
//! reach:
//!
//! - a write, removal or move of a path outside the free zone: a system
//!   directory and the home directory outside the project (always), and, when
//!   the call declares a project, any other path such as another volume;
//! - a command whose effect is external (network, services, remote systems,
//!   the operating system) or irreversible, according to the catalog;
//! - an operation run with elevated rights (`privilege: elevated`, `as_user`,
//!   or the elevated run of `privilege: auto`).
//!
//! A stage can state what its effect reaches ([`EffectPlan::reach`]): a fetch
//! writes in one repository and changes nothing on the remote, a pull changes
//! the working tree of one repository, and a stop of a job of the own session
//! reaches no file. The rule then leaves out the external and the irreversible
//! class of the catalog entry and judges the effect by the planned changes and
//! by the paths that the stage states, so that such a command needs an
//! approval only outside the free zone. A push does not state it: it updates a
//! remote, which cannot be undone, and always needs an approval.
//!
//! A call that declares no project, no `scope.free_dirs` and no `base` has no
//! boundary to compare other paths with: the system directories, the home
//! directory, external and irreversible commands and elevated rights need
//! approval, and a path elsewhere is free.
//!
//! Paths are compared lexically, in canonical form; a link that leads out of
//! the free zone is not followed. The command `erase` is not judged here, it
//! has its own confirmation.

use nurt_contracts::envelope::Privilege;
use nurt_contracts::kinds::{EffectKind, Reversibility};
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::stage::{EffectPlan, ElevatedRun, ExecCtx};
use nurt_plan::PlannedStage;
use nurt_report::rules::{PathContext, is_fs_path};

/// Directories of the project that the host trusts as the project of the
/// call: the directory of the `.nurt.toml` that applies and the directories
/// that the user, the system or the environment gave as `scope.base` or
/// `scope.project_roots`.
///
/// A project file comes from a repository and is not trusted, so the engine
/// leaves out of this list a `scope.base` or `scope.project_roots` that the
/// project file set: a repository cannot widen the free zone. A host that
/// embeds the executor sets the list as an extension of the execution
/// environment, like [`crate::ApprovalPolicy`].
///
/// # Examples
///
/// ```
/// use nurt_exec::ProjectRoots;
///
/// let roots = ProjectRoots::new(["/home/user/project"]);
/// assert_eq!(roots.as_slice(), ["/home/user/project".to_owned()]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectRoots(Vec<String>);

impl ProjectRoots {
    /// The given directories as text.
    #[must_use]
    pub fn new<I, S>(dirs: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self(dirs.into_iter().map(Into::into).collect())
    }

    /// The directories as text.
    #[must_use]
    pub fn as_slice(&self) -> &[String] {
        &self.0
    }
}

/// Why an effect needs an approval by the rule of the zones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reason {
    /// The catalog gives the command an effect outside the local file system.
    ExternalEffect,
    /// The catalog marks the command (or its selected action) irreversible.
    IrreversibleEffect,
    /// The operation runs with elevated rights.
    ElevatedRights,
    /// A target lies in a system directory.
    SystemPath(String),
    /// A target lies in the home directory outside the project.
    HomePath(String),
    /// A target lies outside the free zone.
    OutsidePath(String),
}

impl Reason {
    /// The reason as a short phrase.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::ExternalEffect => "external effect".to_owned(),
            Self::IrreversibleEffect => "irreversible effect".to_owned(),
            Self::ElevatedRights => "elevated rights".to_owned(),
            Self::SystemPath(path) => format!("system directory `{path}`"),
            Self::HomePath(path) => format!("home directory outside the project `{path}`"),
            Self::OutsidePath(path) => format!("outside the free zone `{path}`"),
        }
    }
}

/// The reasons why an effect needs an approval and how many targets lie
/// outside the free zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Verdict {
    pub(crate) reasons: Vec<Reason>,
    /// Number of changes with a target outside the free zone.
    pub(crate) outside: u64,
}

/// Where a target lies with respect to the free zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Free,
    System,
    Home,
    Outside,
}

/// The free zone of a call.
struct FreeZone {
    roots: Vec<String>,
    /// Whether the call declares a boundary: a project or `scope.free_dirs`.
    declared: bool,
    paths: PathContext,
}

impl FreeZone {
    fn of(ctx: &ExecCtx) -> Self {
        let scope = &ctx.config().scope;
        let mut project: Vec<String> = Vec::new();
        if let Some(base) = ctx.options().base.as_deref() {
            project.push(base.to_owned());
        }
        if let Some(roots) = ctx.extensions().get::<ProjectRoots>() {
            project.extend(roots.as_slice().iter().cloned());
        }
        let declared = !project.is_empty() || !scope.free_dirs.is_empty();
        let mut roots = project;
        roots.extend(scope.free_dirs.iter().cloned());
        roots.push(ctx.host().info().temp.to_string_lossy().into_owned());
        let roots = roots
            .iter()
            .filter_map(|root| canonical(root))
            .collect::<Vec<_>>();
        Self {
            roots,
            declared,
            paths: PathContext::from_host(ctx.host()),
        }
    }

    fn place(&self, path: &str) -> Place {
        // A target in the native form of Windows (`C:\work\a.txt`) is judged
        // in the canonical form of the roots of the zone.
        let canonical_path = if path.contains('\\') {
            canonical(path)
        } else {
            None
        };
        let path = canonical_path.as_deref().unwrap_or(path);
        if !is_fs_path(path) {
            return if self.declared {
                Place::Outside
            } else {
                Place::Free
            };
        }
        if self
            .roots
            .iter()
            .any(|root| self.paths.is_within(path, root))
        {
            return Place::Free;
        }
        if self.paths.is_system_path(path) {
            return Place::System;
        }
        if self
            .paths
            .home()
            .is_some_and(|home| self.paths.is_within(path, home))
        {
            return Place::Home;
        }
        if self.declared {
            Place::Outside
        } else {
            Place::Free
        }
    }
}

/// Canonical form of a configured directory: `/` separators, no trailing
/// separator except for the root, an upper-case drive letter; `None` when
/// empty.
fn canonical(dir: &str) -> Option<String> {
    let mut text = dir.replace('\\', "/");
    if text.is_empty() {
        return None;
    }
    let trimmed = text.trim_end_matches('/').len();
    text.truncate(trimmed);
    if text.is_empty() {
        return Some("/".to_owned());
    }
    if let [drive, b':', ..] = text.as_bytes()
        && drive.is_ascii_alphabetic()
    {
        text[..1].make_ascii_uppercase();
    }
    Some(text)
}

/// Whether the operation runs with elevated rights.
fn elevated(ctx: &ExecCtx, stage: &PlannedStage) -> bool {
    ctx.options().privilege == Some(Privilege::Elevated)
        || ctx.extensions().get::<ElevatedRun>().is_some()
        || stage.stage.call_parameter("privilege") == Some("elevated")
        || stage.stage.call_parameter("as_user").is_some()
}

/// The paths of a change that the program writes, removes or moves.
fn touched(change: &Change) -> impl Iterator<Item = &str> {
    let source = (change.action == ChangeAction::Rename)
        .then(|| change.from.as_ref().map(|from| from.as_str()))
        .flatten();
    std::iter::once(change.path.as_str()).chain(source)
}

/// The judgement of the zones on the effect stage of a pipeline: the reasons
/// why it needs an approval, or `None` when it may run in the free zone.
///
/// `None` also when the rule is switched off (`scope.zones = false`).
pub(crate) fn review(ctx: &ExecCtx, stage: &PlannedStage, plan: &EffectPlan) -> Option<Verdict> {
    if !ctx.config().scope.zones {
        return None;
    }
    let mut reasons = Vec::new();
    // A stage that states what it reaches is judged by that, not by the
    // effect and the reversibility of its catalog entry: a fetch or a pull
    // writes in one repository, and a stop of a job of the own session
    // reaches no file.
    let confined = plan.reach.is_some();
    if stage.stage.effect == EffectKind::External && !confined {
        reasons.push(Reason::ExternalEffect);
    }
    if (stage.reversibility == Reversibility::Irreversible || !plan.irreversible.is_empty())
        && !confined
    {
        reasons.push(Reason::IrreversibleEffect);
    }
    if elevated(ctx, stage) {
        reasons.push(Reason::ElevatedRights);
    }
    let zone = FreeZone::of(ctx);
    let mut outside = 0_u64;
    let mut first: Option<Reason> = None;
    let judge = |path: &str| match zone.place(path) {
        Place::Free => None,
        Place::System => Some(Reason::SystemPath(path.to_owned())),
        Place::Home => Some(Reason::HomePath(path.to_owned())),
        Place::Outside => Some(Reason::OutsidePath(path.to_owned())),
    };
    for change in &plan.changes {
        // The target of a confined effect that is no file (`job:j1`) has no
        // place in the zones.
        let found = touched(change)
            .filter(|path| !confined || is_fs_path(path))
            .find_map(&judge);
        if let Some(reason) = found {
            outside += 1;
            first.get_or_insert(reason);
        }
    }
    for path in plan.reach.iter().flatten() {
        if let Some(reason) = judge(path) {
            outside += 1;
            first.get_or_insert(reason);
        }
    }
    reasons.extend(first);
    (!reasons.is_empty()).then_some(Verdict { reasons, outside })
}

#[cfg(test)]
mod tests {
    use nurt_contracts::value::Path;

    use super::*;

    #[test]
    fn a_rename_touches_its_source_and_its_destination() {
        let mut change = Change::new("/data/b.txt", ChangeAction::Rename);
        change.from = Some(Path::new("/srv/a.txt"));
        let paths: Vec<&str> = touched(&change).collect();
        assert_eq!(paths, ["/data/b.txt", "/srv/a.txt"]);
    }

    #[test]
    fn a_copy_touches_only_its_destination() {
        let mut change = Change::new("/data/b.txt", ChangeAction::Create);
        change.from = Some(Path::new("/srv/a.txt"));
        let paths: Vec<&str> = touched(&change).collect();
        assert_eq!(paths, ["/data/b.txt"]);
    }

    #[test]
    fn a_configured_directory_is_written_in_the_canonical_form() {
        assert_eq!(canonical("/srv/app/"), Some("/srv/app".to_owned()));
        assert_eq!(canonical("/"), Some("/".to_owned()));
        assert_eq!(
            canonical("c:\\work\\proj\\"),
            Some("C:/work/proj".to_owned())
        );
        assert_eq!(canonical(""), None);
    }

    #[test]
    fn a_windows_target_in_the_native_form_lies_in_its_root() {
        let zone = FreeZone {
            roots: vec!["C:/Users/user/AppData/Local/Temp".to_owned()],
            declared: true,
            paths: PathContext::new(nurt_contracts::env::Os::Windows).with_home("C:/Users/user"),
        };
        assert!(matches!(
            zone.place("C:\\Users\\user\\AppData\\Local\\Temp\\run\\state\\s1.json"),
            Place::Free
        ));
        assert!(matches!(
            zone.place("C:\\Users\\user\\Documents\\a.txt"),
            Place::Home
        ));
    }

    #[test]
    fn a_reason_is_a_short_phrase() {
        assert_eq!(Reason::ExternalEffect.text(), "external effect");
        assert_eq!(Reason::IrreversibleEffect.text(), "irreversible effect");
        assert_eq!(Reason::ElevatedRights.text(), "elevated rights");
        assert_eq!(
            Reason::SystemPath("/etc/hosts".to_owned()).text(),
            "system directory `/etc/hosts`"
        );
        assert_eq!(
            Reason::HomePath("/home/user/a".to_owned()).text(),
            "home directory outside the project `/home/user/a`"
        );
        assert_eq!(
            Reason::OutsidePath("/srv/a".to_owned()).text(),
            "outside the free zone `/srv/a`"
        );
    }

    #[test]
    fn the_roots_of_a_project_are_kept_in_the_order_given() {
        let roots = ProjectRoots::new(["/a", "/b"]);
        assert_eq!(roots.as_slice(), ["/a".to_owned(), "/b".to_owned()]);
        assert!(ProjectRoots::default().as_slice().is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
