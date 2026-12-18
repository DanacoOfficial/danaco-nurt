// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::volumes
// Responsibility:   Log directories of volumes: eligibility, anchor selection and the registry of the account.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Log directories of volumes: eligibility, anchor selection and the
//! registry of the account.
//!
//! The log is kept separately on every volume, in a hidden directory on
//! the same file system as the targets, so that previous content is preserved
//! by renaming. A volume without an eligible class or without a writable
//! anchor has no log, and changes on it are reported as irreversible.

pub(crate) mod anchor;
pub mod command_log;
pub(crate) mod eligibility;
pub mod location;
pub(crate) mod registry;
pub(crate) mod relocate;
#[cfg(test)]
#[path = "fs_test.rs"]
pub(crate) mod testfs;

use std::sync::Arc;

use nurt_contracts::config::NurtTrashConfig;
use nurt_contracts::fs::{
    AbsPath, FileKind, Follow, FsErrorKind, FsResult, FsWrite, ScopePurpose, TxScope, VolumeInfo,
};
use nurt_contracts::log::{Eligibility, InactiveReason, OpId};

pub use self::command_log::log_dir;
pub use self::eligibility::evaluate as evaluate_eligibility;
pub use self::registry::{Registry, RegistryChange, VolumeRecord, state_dir};

use self::registry::Lookup;
use crate::store::{TrashLocation, VolumeTrashes, scope};

/// Operation of maintenance scopes: maintenance of trash directories and
/// state files belongs to no user operation, and operation numbers start at 1.
const MAINTENANCE_OP: OpId = OpId(0);

/// Scope for writes that maintain trash directories and state files.
pub(crate) fn maintenance_scope() -> TxScope {
    scope(MAINTENANCE_OP, ScopePurpose::Maintenance)
}

/// Log location of a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// Volume that contains the target.
    pub volume: VolumeInfo,
    /// Trash directory of the volume, or why there is none.
    pub place: TrashPlace,
}

/// Trash directory of a volume, or the reason why the volume has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrashPlace {
    /// The log is kept in `dir`.
    Active {
        /// Trash directory with its markers, format version file, volume
        /// description and layout directories.
        dir: AbsPath,
        /// Difference from the registry found while resolving, when any.
        change: Option<RegistryChange>,
    },
    /// The log is not kept on the volume.
    Inactive(InactiveReason),
}

/// Finds or creates the trash directory for `target`.
///
/// The volume of the target is classified first. An ineligible volume yields
/// an inactive place without touching the disk. A trash directory recorded
/// in the registry is used when it still exists. Otherwise the anchor is the
/// mount point or the highest writable ancestor of the target on the same
/// volume and mount. The trash directory is created there and the choice is
/// recorded. A volume without a usable anchor yields the reason `no_anchor`.
///
/// Admission decides liveness of the space service and free space.
///
/// # Errors
///
/// Fails with the error of the file system when the volume of the target
/// cannot be determined, when the registry cannot be read or written, or when
/// creating the trash directory fails for another reason than a refused
/// anchor. Callers keep the operation and report the target as changed
/// without preservation.
pub fn resolve(
    fs: &dyn FsWrite,
    config: &NurtTrashConfig,
    registry: &Registry,
    target: &AbsPath,
) -> FsResult<Resolved> {
    let volume = fs.volume(target)?;
    let within: Vec<AbsPath> = target.parent().into_iter().collect();
    let place = place(fs, config, registry, &volume, &within)?;
    Ok(Resolved { volume, place })
}

/// Log place of `volume`; anchors are searched at the mount point and
/// then along the paths of `within` from the top.
fn place(
    fs: &dyn FsWrite,
    config: &NurtTrashConfig,
    registry: &Registry,
    volume: &VolumeInfo,
    within: &[AbsPath],
) -> FsResult<TrashPlace> {
    if let Eligibility::Inactive(reason) = evaluate_eligibility(volume, config) {
        return Ok(TrashPlace::Inactive(reason));
    }
    let change = match registry.lookup(fs, volume)? {
        Lookup::Current(dir) => return current(fs, config, registry, volume, dir),
        Lookup::Relocated { dir, previous } => {
            let earlier = registry.previous_of(fs, &previous);
            registry.store(fs, record(volume, &dir, earlier))?;
            return Ok(TrashPlace::Active {
                dir,
                change: Some(RegistryChange::Remounted { previous }),
            });
        }
        Lookup::Changed(change) => change,
        Lookup::Unknown => RegistryChange::Created,
    };
    let previous = registry.previous_of(fs, &volume.mount);
    match select_trash(fs, config, volume, within)? {
        Some(dir) => {
            registry.store(fs, record(volume, &dir, previous))?;
            Ok(TrashPlace::Active {
                dir,
                change: Some(change),
            })
        }
        None => Ok(TrashPlace::Inactive(InactiveReason::NoAnchor)),
    }
}

/// Place of a volume whose recorded trash directory exists. The directory
/// is kept unless a better one is available: the system trash of the account
/// once the administrator prepared it. The entries are then moved into the
/// system trash and the old directory is recorded as its predecessor.
fn current(
    fs: &dyn FsWrite,
    config: &NurtTrashConfig,
    registry: &Registry,
    volume: &VolumeInfo,
    dir: AbsPath,
) -> FsResult<TrashPlace> {
    if !config.anchors.is_empty() || is_system_trash(fs, volume, &dir)? {
        return Ok(TrashPlace::Active { dir, change: None });
    }
    let target = match system_trash(fs, volume)? {
        Some(system) if system != dir => system,
        _ => return Ok(TrashPlace::Active { dir, change: None }),
    };
    if !relocate::move_entries(fs, &dir, &target)? {
        return Ok(TrashPlace::Active { dir, change: None });
    }
    let mut previous = registry.previous_of(fs, &volume.mount);
    if !previous.contains(&dir) {
        previous.push(dir.clone());
    }
    registry.store(fs, record(volume, &target, previous))?;
    Ok(TrashPlace::Active {
        dir: target,
        change: Some(RegistryChange::Moved { previous: dir }),
    })
}

/// Trash directory of the account on `volume`: the system directory when the
/// administrator prepared it, otherwise `nurt.trash` in the directory `.nurt`
/// at the highest writable directory of the volume.
fn select_trash(
    fs: &dyn FsWrite,
    config: &NurtTrashConfig,
    volume: &VolumeInfo,
    within: &[AbsPath],
) -> FsResult<Option<AbsPath>> {
    let holder = anchor::trash_dir_name(&config.dir_name, anchor::HOST_OS);
    if !config.anchors.is_empty() {
        return anchor::select_nested_listed(
            fs,
            volume,
            &listed_anchors(config),
            &holder,
            location::TRASH_NAME,
            anchor::HOST_OS,
        );
    }
    if let Some(dir) = system_trash(fs, volume)? {
        return Ok(Some(dir));
    }
    anchor::select_nested(
        fs,
        volume,
        within,
        &holder,
        location::TRASH_NAME,
        anchor::HOST_OS,
    )
}

/// Directories of the setting `nurt-trash.anchors`; an entry that is not an
/// absolute path is skipped, as the loading of the configuration already
/// refuses it.
pub(crate) fn listed_anchors(config: &NurtTrashConfig) -> Vec<AbsPath> {
    config
        .anchors
        .iter()
        .filter_map(|dir| AbsPath::new(std::path::PathBuf::from(dir)).ok())
        .collect()
}

/// System trash directory of the account on `volume`, completed with the
/// files of a trash directory; `None` when the administrator did not
/// prepare it or the file system compares no users.
fn system_trash(fs: &dyn FsWrite, volume: &VolumeInfo) -> FsResult<Option<AbsPath>> {
    let Some(owner) = fs.log_owner() else {
        return Ok(None);
    };
    let Some(root) = location::system_trash_root(fs, volume, anchor::HOST_OS)? else {
        return Ok(None);
    };
    match fs.volume(&root) {
        Ok(found) if found.id == volume.id && found.mount == volume.mount => {}
        Ok(_) => return Ok(None),
        Err(error) if absent(error.kind) => return Ok(None),
        Err(error) => return Err(error),
    }
    if location::account_dir(fs, &root, owner)?.is_none() {
        return Ok(None);
    }
    match anchor::ensure_trash_dir(fs, &root, &owner.to_string(), anchor::HOST_OS, volume) {
        Ok(dir) => Ok(Some(dir)),
        Err(error) if absent(error.kind) || error.kind == FsErrorKind::ReadOnly => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether `dir` is the system trash directory of the account on `volume`,
/// decided from the path alone, so that the usual lookup costs no file
/// system call beyond the registry.
fn is_system_trash(fs: &dyn FsWrite, volume: &VolumeInfo, dir: &AbsPath) -> FsResult<bool> {
    let Some(owner) = fs.log_owner() else {
        return Ok(false);
    };
    let Some(root) = location::system_trash_root(fs, volume, anchor::HOST_OS)? else {
        return Ok(false);
    };
    Ok(root.join_name(&owner.to_string())? == *dir)
}

/// Returns whether the error kind means that the path is absent.
fn absent(kind: FsErrorKind) -> bool {
    matches!(
        kind,
        FsErrorKind::NotFound | FsErrorKind::NotADirectory | FsErrorKind::PermissionDenied
    )
}

/// Builds the registry record of `volume` with the trash directory `dir` and the `previous` directories.
fn record(volume: &VolumeInfo, dir: &AbsPath, previous: Vec<AbsPath>) -> VolumeRecord {
    VolumeRecord {
        id: volume.id.clone(),
        mount: volume.mount.clone(),
        fs_type: volume.fs_type.clone(),
        log: dir.clone(),
        previous,
    }
}

/// Log directories of the account, located through the registry and
/// created on demand; the implementation of [`VolumeTrashes`] used by the
/// log store.
///
/// [`VolumeTrashes::locate`] receives a volume without a target path, so the
/// anchor search uses the mount point and then the configured `anchor_paths`
/// (for example the home directory of the account) that lie on the volume.
pub struct TrashDirectories {
    fs: Arc<dyn FsWrite>,
    config: NurtTrashConfig,
    registry: Registry,
    anchor_paths: Vec<AbsPath>,
    availability: Option<Arc<dyn VolumeAvailability>>,
}

/// Which volumes the current session leaves alone.
///
/// A recorded volume can be unreachable (an unmounted share, a stalled NFS or
/// SMB server) and the session then skips it. The log never reads the
/// trash directory of a skipped volume, so recovery and every listing of
/// the logs of the account do not wait for it. Implemented by the probe
/// of the space module; a closure over a path also implements it.
pub trait VolumeAvailability: Send + Sync {
    /// Whether `path` lies on a volume that the session skips.
    fn unavailable(&self, path: &AbsPath) -> bool;
}

impl<F: Fn(&AbsPath) -> bool + Send + Sync> VolumeAvailability for F {
    /// Returns whether the path is unavailable.
    fn unavailable(&self, path: &AbsPath) -> bool {
        self(path)
    }
}

impl TrashDirectories {
    /// Log directories over `fs` with the `[nurt-trash]` configuration, the
    /// registry of the account and the paths searched for an anchor when the
    /// mount point of a volume is not writable.
    #[must_use]
    pub fn new(
        fs: Arc<dyn FsWrite>,
        config: NurtTrashConfig,
        registry: Registry,
        anchor_paths: Vec<AbsPath>,
    ) -> Self {
        Self {
            fs,
            config,
            registry,
            anchor_paths,
            availability: None,
        }
    }

    /// Leaves the volumes that `availability` reports as unavailable out of
    /// [`VolumeTrashes::active`] and gives them no log in
    /// [`VolumeTrashes::locate`]; the registry keeps their records.
    #[must_use]
    pub fn with_availability(mut self, availability: Arc<dyn VolumeAvailability>) -> Self {
        self.availability = Some(availability);
        self
    }

    /// Returns whether the mount point is skipped.
    fn skipped(&self, mount: &AbsPath) -> bool {
        self.availability
            .as_ref()
            .is_some_and(|availability| availability.unavailable(mount))
    }
}

impl TrashDirectories {
    /// Trash directory of `volume`, searched at the mount point, along the
    /// configured anchor paths and then along `near` and its ancestors.
    fn locate_within(&self, volume: &VolumeInfo, near: Option<AbsPath>) -> TrashLocation {
        if self.skipped(&volume.mount) {
            return TrashLocation::Inactive(InactiveReason::NoAnchor);
        }
        let within: Vec<AbsPath> = self
            .anchor_paths
            .iter()
            .cloned()
            .chain(near)
            .filter(|path| path.starts_with(&volume.mount))
            .collect();
        match place(
            self.fs.as_ref(),
            &self.config,
            &self.registry,
            volume,
            &within,
        ) {
            Ok(TrashPlace::Active { dir, .. }) => TrashLocation::Active(dir),
            Ok(TrashPlace::Inactive(reason)) => TrashLocation::Inactive(reason),
            Err(_) => TrashLocation::Inactive(InactiveReason::NoAnchor),
        }
    }
}

impl VolumeTrashes for TrashDirectories {
    /// Trash directory of `volume`. A file system error while locating it
    /// leaves the volume without a log ([`InactiveReason::NoAnchor`]), so
    /// the operation proceeds without preservation.
    fn locate(&self, volume: &VolumeInfo) -> TrashLocation {
        self.locate_within(volume, None)
    }

    /// Trash directory of `volume`; the anchor search continues along the
    /// ancestors of `path` after the mount point and the configured paths.
    fn locate_near(&self, volume: &VolumeInfo, path: &AbsPath) -> TrashLocation {
        self.locate_within(volume, path.parent())
    }

    /// Trash of the volume of the state directory of the account, for the
    /// volumes that hold no trash: memory, network and removable volumes and
    /// volumes without an anchor. The previous content is then copied across
    /// volumes, so that `undo` works on every volume. A volume disabled by
    /// the configuration keeps no trash and has no fallback.
    fn fallback(&self, volume: &VolumeInfo) -> Option<(VolumeInfo, AbsPath)> {
        for anchor in &self.anchor_paths {
            let Ok(home) = self.fs.volume(anchor) else {
                continue;
            };
            if home.id == volume.id {
                continue;
            }
            if let TrashLocation::Active(dir) = self.locate_within(&home, None) {
                return Some((home, dir));
            }
        }
        None
    }

    /// The trash of the volume of the state directory first, then the trash of
    /// every other volume with a log: a volume without a trash keeps its
    /// undo when the state volume is full, read-only or otherwise unusable.
    fn fallbacks(&self, volume: &VolumeInfo) -> Vec<(VolumeInfo, AbsPath)> {
        let mut found: Vec<(VolumeInfo, AbsPath)> = self.fallback(volume).into_iter().collect();
        for dir in self.active() {
            let Ok(home) = self.fs.volume(&dir) else {
                continue;
            };
            if home.id != volume.id && !found.iter().any(|(known, _)| known.id == home.id) {
                found.push((home, dir));
            }
        }
        found
    }

    /// Recorded trash directories that exist, in path order; an unreadable
    /// registry yields none. The directories of skipped volumes are not read.
    fn active(&self) -> Vec<AbsPath> {
        let fs = self.fs.as_ref();
        let mut dirs: Vec<AbsPath> = self
            .registry
            .load(fs)
            .unwrap_or_default()
            .into_iter()
            .filter(|record| !self.skipped(&record.mount))
            .map(|record| record.log)
            .filter(|dir| {
                fs.metadata(dir, Follow::NoFollow)
                    .is_ok_and(|meta| meta.kind == FileKind::Directory)
            })
            .collect();
        dirs.sort();
        dirs.dedup();
        dirs
    }

    /// Returns the current directory for the recorded directory.
    fn current_dir(&self, recorded: &AbsPath) -> AbsPath {
        self.registry.current_dir(self.fs.as_ref(), recorded)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nurt_contracts::config::{NurtTrashConfig, VolumeOverride};
    use nurt_contracts::fs::{FsErrorKind, FsWrite, RenameMode, SpaceInfo, VolumeKind};
    use nurt_contracts::log::InactiveReason;

    use super::{
        Registry, RegistryChange, Resolved, TrashDirectories, TrashPlace, maintenance_scope,
        resolve,
    };
    use crate::store::{TrashLocation, VolumeTrashes};
    use crate::volumes::testfs::{TestFs, abs, volume_info};

    const SPACE: SpaceInfo = SpaceInfo {
        total: 1 << 30,
        available: 1 << 29,
        quota_remaining: None,
        quota_limit: None,
        purgeable_system: None,
    };

    /// Home volume with a read-only mount point, a writable data volume, a
    /// memory volume and the state directory on the home volume.
    fn setup() -> (TestFs, Registry) {
        let fs = TestFs::new();
        fs.add_volume(
            "/home",
            volume_info(1, "/home", "ext4", VolumeKind::Fixed),
            SPACE,
        );
        fs.add_volume(
            "/mnt/data",
            volume_info(2, "/mnt/data", "xfs", VolumeKind::Fixed),
            SPACE,
        );
        fs.add_volume(
            "/tmp",
            volume_info(3, "/tmp", "tmpfs", VolumeKind::Memory),
            SPACE,
        );
        fs.mkdir_p("/home/user/project");
        fs.deny_write("/home");
        (fs, Registry::new(abs("/home/user/.local/state/nurt")))
    }

    /// Returns the path of the trash directory of the resolved place; panics when the place is inactive.
    fn trash_dir(resolved: &Resolved) -> String {
        match &resolved.place {
            TrashPlace::Active { dir, .. } => dir.to_string(),
            TrashPlace::Inactive(reason) => panic!("inactive: {}", reason.as_str()),
        }
    }

    /// Trash directory below the anchor: `nurt.trash` in the directory
    /// `.nurt` (`.nurt.noindex` on macOS).
    fn expected_name() -> &'static str {
        if cfg!(target_os = "macos") {
            ".nurt.noindex/nurt.trash"
        } else {
            ".nurt/nurt.trash"
        }
    }

    /// Copies the registry of `from` into a new file system that sees other
    /// volumes.
    fn with_registry_of(from: &TestFs, to: &TestFs) {
        to.mkdir_p("/home/user/.local/state/nurt");
        to.write_file(
            "/home/user/.local/state/nurt/volumes.json",
            &from
                .read("/home/user/.local/state/nurt/volumes.json")
                .unwrap(),
        );
    }

    /// Covers the case: the setting `nurt-trash.anchors` keeps the trash in the
    /// listed directory of the volume, and a volume without a listed
    /// directory keeps none.
    #[test]
    fn listed_anchors_hold_the_trash_of_their_volume_only() {
        let (fs, registry) = setup();
        fs.mkdir_p("/mnt/data/app");
        let mut config = NurtTrashConfig::default();
        config.anchors = vec![nurt_testkit::paths::abs("/home/user/project")];
        let inside = resolve(&fs, &config, &registry, &abs("/home/user/project/a.txt")).unwrap();
        assert_eq!(
            trash_dir(&inside),
            nurt_testkit::paths::abs(&format!("/home/user/project/{}", expected_name()))
        );
        let elsewhere = resolve(&fs, &config, &registry, &abs("/mnt/data/app/b.txt")).unwrap();
        assert_eq!(
            elsewhere.place,
            TrashPlace::Inactive(InactiveReason::NoAnchor)
        );
    }

    /// The trash directories of `logs` as text, in their listing order.
    fn listed(logs: &TrashDirectories) -> Vec<String> {
        logs.active().iter().map(ToString::to_string).collect()
    }

    /// Covers the case: an instance with `nurt-trash.anchors` that shares the
    /// state directory of the account neither uses nor records the trash of
    /// the account, and lists only the trash in its anchors.
    #[test]
    fn an_instance_with_anchors_keeps_apart_from_the_trash_of_the_account() {
        let (fs, registry) = setup();
        let fs = Arc::new(fs);
        fs.mkdir_p("/mnt/data/app");
        let plain = NurtTrashConfig::default();
        let target = abs("/home/user/project/notes.txt");
        resolve(&*fs, &plain, &registry, &target).unwrap();
        resolve(&*fs, &plain, &registry, &abs("/mnt/data/app/b.txt")).unwrap();
        let volumes = "/home/user/.local/state/nurt/volumes.json";
        let recorded = fs.read(volumes);
        assert_eq!(registry.load(&*fs).unwrap().len(), 2);

        let mut config = NurtTrashConfig::default();
        config.anchors = vec![nurt_testkit::paths::abs("/home/user/project")];
        let sandbox = Registry::for_trash(abs("/home/user/.local/state/nurt"), &config);
        let anchored = nurt_testkit::paths::abs(&format!("/home/user/project/{}", expected_name()));
        let first = resolve(&*fs, &config, &sandbox, &target).unwrap();
        assert_eq!(trash_dir(&first), anchored);
        assert!(matches!(
            first.place,
            TrashPlace::Active {
                change: Some(RegistryChange::Created),
                ..
            }
        ));
        let again = resolve(&*fs, &config, &sandbox, &target).unwrap();
        assert!(matches!(
            again.place,
            TrashPlace::Active { change: None, .. }
        ));
        assert_eq!(fs.read(volumes), recorded, "volumes.json is the account's");

        let logs = TrashDirectories::new(
            fs.clone(),
            config,
            sandbox,
            vec![abs("/home/user/.local/state/nurt")],
        );
        assert_eq!(listed(&logs), vec![anchored]);
        let data = volume_info(2, "/mnt/data", "xfs", VolumeKind::Fixed);
        assert_eq!(
            logs.locate(&data),
            TrashLocation::Inactive(InactiveReason::NoAnchor)
        );
        assert_eq!(
            resolve(&*fs, &plain, &registry, &target).unwrap().place,
            TrashPlace::Active {
                dir: abs(&format!("/home/user/{}", expected_name())),
                change: None,
            }
        );
    }

    /// Covers the case: the trash of a volume lies in the first listed
    /// directory on it, also when a later listed one holds a trash already.
    #[test]
    fn the_first_listed_directory_of_a_volume_holds_its_trash() {
        let (fs, _) = setup();
        fs.mkdir_p("/home/user/other");
        let state = abs("/home/user/.local/state/nurt");
        let target = abs("/home/user/project/notes.txt");
        let mut later = NurtTrashConfig::default();
        later.anchors = vec![nurt_testkit::paths::abs("/home/user/other")];
        let earlier = resolve(
            &fs,
            &later,
            &Registry::for_trash(state.clone(), &later),
            &target,
        )
        .unwrap();
        assert_eq!(
            trash_dir(&earlier),
            nurt_testkit::paths::abs(&format!("/home/user/other/{}", expected_name()))
        );
        let mut both = NurtTrashConfig::default();
        both.anchors = vec![
            nurt_testkit::paths::abs("/home/user/project"),
            nurt_testkit::paths::abs("/home/user/other"),
        ];
        let registry = Registry::for_trash(state, &both);
        let first = nurt_testkit::paths::abs(&format!("/home/user/project/{}", expected_name()));
        assert_eq!(
            trash_dir(&resolve(&fs, &both, &registry, &target).unwrap()),
            first
        );
        let records = registry.load(&fs).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].log.to_string(), first);
    }

    /// Checks that volume resolution creates and records trash directory once.
    #[test]
    fn creates_and_records_trash_directory_once() {
        let (fs, registry) = setup();
        let config = NurtTrashConfig::default();
        let target = abs("/home/user/project/notes.txt");
        let first = resolve(&fs, &config, &registry, &target).unwrap();
        let dir = format!("/home/user/{}", expected_name());
        assert_eq!(
            first.place,
            TrashPlace::Active {
                dir: abs(&dir),
                change: Some(RegistryChange::Created),
            }
        );
        assert_eq!(registry.load(&fs).unwrap()[0].log, abs(&dir));

        let calls = fs.calls().len();
        let second = resolve(&fs, &config, &registry, &target).unwrap();
        assert_eq!(
            second.place,
            TrashPlace::Active {
                dir: abs(&dir),
                change: None,
            }
        );
        assert_eq!(fs.calls().len(), calls);
    }

    /// Checks that volume resolution reports ineligible volume without writing.
    #[test]
    fn reports_ineligible_volume_without_writing() {
        let (fs, registry) = setup();
        let resolved = resolve(
            &fs,
            &NurtTrashConfig::default(),
            &registry,
            &abs("/tmp/build/out.o"),
        )
        .unwrap();
        assert_eq!(
            resolved.place,
            TrashPlace::Inactive(InactiveReason::MemoryVolume)
        );
        assert_eq!(resolved.volume.mount, abs("/tmp"));
        assert!(fs.calls().is_empty());
    }

    /// Checks that volume resolution enables memory volume by per volume setting.
    #[test]
    fn enables_memory_volume_by_per_volume_setting() {
        let (fs, registry) = setup();
        let mut config = NurtTrashConfig::default();
        let mut settings = VolumeOverride::default();
        settings.enabled = Some(true);
        config
            .volume
            .insert(nurt_testkit::paths::abs("/tmp"), settings);
        let resolved = resolve(&fs, &config, &registry, &abs("/tmp/out.o")).unwrap();
        assert_eq!(
            trash_dir(&resolved),
            nurt_testkit::paths::abs(&format!("/tmp/{}", expected_name()))
        );
    }

    /// Checks that volume resolution reports no anchor when volume is not writable.
    #[test]
    fn reports_no_anchor_when_volume_is_not_writable() {
        let (fs, registry) = setup();
        fs.deny_write("/home/user");
        fs.deny_write("/home/user/project");
        let resolved = resolve(
            &fs,
            &NurtTrashConfig::default(),
            &registry,
            &abs("/home/user/project/notes.txt"),
        )
        .unwrap();
        assert_eq!(
            resolved.place,
            TrashPlace::Inactive(InactiveReason::NoAnchor)
        );
    }

    /// Checks that volume resolution recreates trash directory that disappeared.
    #[test]
    fn recreates_trash_directory_that_disappeared() {
        let (fs, registry) = setup();
        let config = NurtTrashConfig::default();
        let target = abs("/mnt/data/file");
        let first = resolve(&fs, &config, &registry, &target).unwrap();
        let dir = trash_dir(&first);
        fs.remove_all(&dir);
        let second = resolve(&fs, &config, &registry, &target).unwrap();
        assert_eq!(
            second.place,
            TrashPlace::Active {
                dir: abs(&dir),
                change: Some(RegistryChange::LogMissing {
                    previous: abs(&dir),
                }),
            }
        );
        assert!(fs.exists(&format!("{dir}/CACHEDIR.TAG")));
    }

    /// Checks that volume resolution detects another volume mounted at the same place.
    #[test]
    fn detects_another_volume_mounted_at_the_same_place() {
        let (fs, registry) = setup();
        let config = NurtTrashConfig::default();
        let target = abs("/mnt/data/file");
        resolve(&fs, &config, &registry, &target).unwrap();

        let replaced = TestFs::new();
        replaced.add_volume(
            "/home",
            volume_info(1, "/home", "ext4", VolumeKind::Fixed),
            SPACE,
        );
        replaced.add_volume(
            "/mnt/data",
            volume_info(5, "/mnt/data", "ext4", VolumeKind::Fixed),
            SPACE,
        );
        with_registry_of(&fs, &replaced);
        let resolved = resolve(&replaced, &config, &registry, &target).unwrap();
        let TrashPlace::Active {
            change: Some(RegistryChange::VolumeReplaced { previous }),
            ..
        } = resolved.place
        else {
            panic!("expected a replaced volume: {:?}", resolved.place);
        };
        assert_eq!(previous.dev, 2);
        assert_eq!(registry.load(&replaced).unwrap()[0].id.dev, 5);
    }

    /// Checks that volume resolution follows volume mounted at another place.
    #[test]
    fn follows_volume_mounted_at_another_place() {
        let (fs, registry) = setup();
        let config = NurtTrashConfig::default();
        resolve(&fs, &config, &registry, &abs("/mnt/data/file")).unwrap();

        let moved = TestFs::new();
        moved.add_volume(
            "/home",
            volume_info(1, "/home", "ext4", VolumeKind::Fixed),
            SPACE,
        );
        moved.add_volume(
            "/media/data",
            volume_info(2, "/media/data", "xfs", VolumeKind::Fixed),
            SPACE,
        );
        moved.mkdir_p(&format!("/media/data/{}", expected_name()));
        with_registry_of(&fs, &moved);
        let resolved = resolve(&moved, &config, &registry, &abs("/media/data/file")).unwrap();
        assert_eq!(
            resolved.place,
            TrashPlace::Active {
                dir: abs(&format!("/media/data/{}", expected_name())),
                change: Some(RegistryChange::Remounted {
                    previous: abs("/mnt/data"),
                }),
            }
        );
        assert_eq!(registry.load(&moved).unwrap().len(), 2);
    }

    /// Checks that volume resolution passes on file system failures.
    #[test]
    fn passes_on_file_system_failures() {
        let (fs, registry) = setup();
        let config = NurtTrashConfig::default();
        let failures = [
            ("volume", "/mnt/data", FsErrorKind::Io),
            ("open_read", "/home/user/.local", FsErrorKind::Io),
            ("lock_exclusive", "/home/user/.local", FsErrorKind::InUse),
        ];
        for (op, path, kind) in failures {
            fs.clear_failures();
            fs.fail(op, path, kind);
            let error = resolve(&fs, &config, &registry, &abs("/mnt/data/file")).unwrap_err();
            assert_eq!(error.kind, kind, "{op}");
        }
    }

    /// Checks that the log of an overlay lives in the upper layer and that directories of the lower layer need a copy.
    #[test]
    fn overlay_trash_lives_in_upper_layer_and_lower_directories_need_copy() {
        let fs = TestFs::new();
        fs.add_volume(
            "/",
            volume_info(8, "/", "overlay", VolumeKind::Overlay),
            SPACE,
        );
        fs.mkdir_p("/home/user");
        fs.mkdir_p("/usr/share/doc/tool");
        fs.write_file("/usr/share/doc/tool/README", b"lower layer content");
        fs.mark_lower("/usr/share/doc/tool");
        let registry = Registry::new(abs("/home/user/.local/state/nurt"));
        let resolved = resolve(
            &fs,
            &NurtTrashConfig::default(),
            &registry,
            &abs("/usr/share/doc/tool"),
        )
        .unwrap();
        let dir = trash_dir(&resolved);
        assert_eq!(
            dir,
            nurt_testkit::paths::abs(&format!("/{}", expected_name()))
        );

        let scope = maintenance_scope();
        let kept = abs(&format!("{dir}/ops/tool"));
        let error = fs
            .rename(
                &scope,
                &abs("/usr/share/doc/tool"),
                &kept,
                RenameMode::NoReplace,
            )
            .unwrap_err();
        assert_eq!(error.kind, FsErrorKind::CrossDevice);

        fs.create_dir(&scope, &kept, 0o700).unwrap();
        let copied = fs
            .copy_file(
                &scope,
                &abs("/usr/share/doc/tool/README"),
                &abs(&format!("{dir}/ops/tool/README")),
            )
            .unwrap();
        assert_eq!(copied, 19);
        assert_eq!(
            fs.read(&format!("{dir}/ops/tool/README")).unwrap(),
            b"lower layer content".to_vec()
        );
    }

    /// Checks that volume resolution locates logs for the log store.
    #[test]
    fn locates_logs_for_the_log_store() {
        let (fs, registry) = setup();
        let fs = Arc::new(fs);
        let logs = TrashDirectories::new(
            fs.clone(),
            NurtTrashConfig::default(),
            registry,
            vec![abs("/home/user"), abs("/mnt/data/other")],
        );
        let home = volume_info(1, "/home", "ext4", VolumeKind::Fixed);
        let data = volume_info(2, "/mnt/data", "xfs", VolumeKind::Fixed);
        let memory = volume_info(3, "/tmp", "tmpfs", VolumeKind::Memory);
        let home_dir = abs(&format!("/home/user/{}", expected_name()));
        let data_dir = abs(&format!("/mnt/data/{}", expected_name()));
        assert_eq!(logs.locate(&home), TrashLocation::Active(home_dir.clone()));
        assert_eq!(logs.locate(&data), TrashLocation::Active(data_dir.clone()));
        assert_eq!(
            logs.locate(&memory),
            TrashLocation::Inactive(InactiveReason::MemoryVolume)
        );
        assert_eq!(logs.active(), [home_dir, data_dir.clone()]);

        fs.remove_all(&data_dir.to_string());
        fs.deny_write("/mnt/data");
        assert_eq!(
            logs.locate(&data),
            TrashLocation::Inactive(InactiveReason::NoAnchor)
        );
        fs.fail("volume", "/mnt/data", FsErrorKind::Io);
        fs.fail("open_read", "/home/user/.local", FsErrorKind::Io);
        assert_eq!(
            logs.locate(&home),
            TrashLocation::Inactive(InactiveReason::NoAnchor)
        );
        assert!(logs.active().is_empty());
    }

    /// Checks that a volume without a trash has every other trash as a fallback.
    #[test]
    fn a_volume_without_a_trash_has_every_other_trash_as_a_fallback() {
        let (fs, registry) = setup();
        let fs = Arc::new(fs);
        let logs = TrashDirectories::new(
            fs.clone(),
            NurtTrashConfig::default(),
            registry,
            vec![abs("/home/user"), abs("/mnt/data/other")],
        );
        let home = volume_info(1, "/home", "ext4", VolumeKind::Fixed);
        let data = volume_info(2, "/mnt/data", "xfs", VolumeKind::Fixed);
        let memory = volume_info(3, "/tmp", "tmpfs", VolumeKind::Memory);
        let home_dir = abs(&format!("/home/user/{}", expected_name()));
        let data_dir = abs(&format!("/mnt/data/{}", expected_name()));
        logs.locate(&home);
        logs.locate(&data);
        let found = logs.fallbacks(&memory);
        assert_eq!(
            found
                .iter()
                .map(|(volume, dir)| (volume.id.dev, dir.clone()))
                .collect::<Vec<_>>(),
            [(1, home_dir.clone()), (2, data_dir.clone())]
        );
        assert_eq!(
            logs.fallback(&memory).map(|(volume, _)| volume.id.dev),
            Some(1)
        );
        // The volume that asks is never its own fallback.
        let for_data = logs.fallbacks(&data);
        assert_eq!(
            for_data
                .iter()
                .map(|(volume, _)| volume.id.dev)
                .collect::<Vec<_>>(),
            [1]
        );
    }

    /// Checks that a volume without a configured anchor gets its log near the target.
    #[test]
    fn a_volume_without_a_configured_anchor_gets_its_trash_near_the_target() {
        let (fs, registry) = setup();
        fs.add_volume("/", volume_info(4, "/", "ext4", VolumeKind::Fixed), SPACE);
        fs.mkdir_p("/var/tmp/work");
        fs.deny_write("/");
        fs.deny_write("/var");
        let fs = Arc::new(fs);
        let logs = TrashDirectories::new(
            fs.clone(),
            NurtTrashConfig::default(),
            registry,
            vec![abs("/home/user")],
        );
        let root = volume_info(4, "/", "ext4", VolumeKind::Fixed);
        assert_eq!(
            logs.locate(&root),
            TrashLocation::Inactive(InactiveReason::NoAnchor)
        );
        let dir = abs(&format!("/var/tmp/{}", expected_name()));
        assert_eq!(
            logs.locate_near(&root, &abs("/var/tmp/work/file.txt")),
            TrashLocation::Active(dir.clone())
        );
        assert_eq!(logs.locate(&root), TrashLocation::Active(dir));
    }

    /// Checks that skipped volumes are left out of the listing and get no log.
    #[test]
    fn skipped_volumes_are_left_out_of_the_listing_and_get_no_trash() {
        let (fs, registry) = setup();
        let fs = Arc::new(fs);
        let anchors = vec![abs("/home/user"), abs("/mnt/data/other")];
        let plain = TrashDirectories::new(
            fs.clone(),
            NurtTrashConfig::default(),
            registry.clone(),
            anchors.clone(),
        );
        let home = volume_info(1, "/home", "ext4", VolumeKind::Fixed);
        let data = volume_info(2, "/mnt/data", "xfs", VolumeKind::Fixed);
        plain.locate(&home);
        plain.locate(&data);
        let silent = abs("/mnt/data");
        let gated = TrashDirectories::new(
            fs.clone(),
            NurtTrashConfig::default(),
            registry.clone(),
            anchors,
        )
        .with_availability(Arc::new(move |mount: &nurt_contracts::fs::AbsPath| {
            *mount == silent
        }));
        let home_dir = abs(&format!("/home/user/{}", expected_name()));
        assert_eq!(plain.active().len(), 2);
        assert_eq!(gated.active(), std::slice::from_ref(&home_dir));
        assert_eq!(
            gated.locate(&data),
            TrashLocation::Inactive(InactiveReason::NoAnchor)
        );
        assert_eq!(gated.locate(&home), TrashLocation::Active(home_dir));
        assert_eq!(registry.load(&*fs).unwrap().len(), 2);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
