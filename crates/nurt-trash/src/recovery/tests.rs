// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::recovery::tests
// Responsibility:   Tests of recovery.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

const OLD_ID: FileId = FileId {
    volume: 1,
    low: 100,
    high: 0,
};
const NEW_ID: FileId = FileId {
    volume: 1,
    low: 200,
    high: 0,
};
const COPY_ID: FileId = FileId {
    volume: 1,
    low: 300,
    high: 0,
};

/// Previous file: 10 bytes, written at t = 1000, identity 100.
fn old_file() -> Facts {
    Facts {
        kind: Some(FileKind::File),
        size: Some(10),
        modified_ns: Some(1_000),
        file_id: Some(OLD_ID),
        hash: None,
    }
}

/// New content written by the interrupted operation.
fn new_file() -> Facts {
    Facts {
        size: Some(12),
        modified_ns: Some(2_000),
        file_id: Some(NEW_ID),
        ..old_file()
    }
}

/// Complete copy of the previous file under a new identity.
fn copy_of_old() -> Facts {
    Facts {
        modified_ns: Some(3_000),
        file_id: Some(COPY_ID),
        ..old_file()
    }
}

/// Builds the scene of the target from the facts of the target, the blob and the staged file.
fn scene(target: Option<Facts>, blob: Option<Facts>, staged: Option<Facts>) -> TargetScene {
    TargetScene {
        existed: true,
        before: old_file(),
        target,
        blob,
        staged,
    }
}

/// Covers the case: untouched target is kept for every strategy.
#[test]
fn untouched_target_is_kept_for_every_strategy() {
    for mode in [
        PreserveMode::Moved,
        PreserveMode::Exchange,
        PreserveMode::ReplaceBackup,
        PreserveMode::Hardlink,
        PreserveMode::Clone,
        PreserveMode::Copy,
    ] {
        let action = decide_content(mode, &scene(Some(old_file()), None, None));
        assert_eq!(action, ContentAction::Keep, "{mode:?}");
    }
}

/// Covers the case: moved target is moved back without displacement.
#[test]
fn moved_target_is_moved_back_without_displacement() {
    let action = decide_content(PreserveMode::Moved, &scene(None, Some(old_file()), None));
    assert_eq!(
        action,
        ContentAction::Restore {
            from: Holder::Blob,
            displace: false
        }
    );
}

/// Covers the case: exchange before move to block restores from staged name.
#[test]
fn exchange_before_move_to_block_restores_from_staged_name() {
    let action = decide_content(
        PreserveMode::Exchange,
        &scene(Some(new_file()), None, Some(old_file())),
    );
    assert_eq!(
        action,
        ContentAction::Restore {
            from: Holder::Staged,
            displace: true
        }
    );
}

/// Covers the case: exchange staged new content is not mistaken for old.
#[test]
fn exchange_staged_new_content_is_not_mistaken_for_old() {
    let action = decide_content(
        PreserveMode::Exchange,
        &scene(Some(old_file()), None, Some(new_file())),
    );
    assert_eq!(action, ContentAction::Keep);
}

/// Covers the case: exchange after move to block restores from block.
#[test]
fn exchange_after_move_to_block_restores_from_block() {
    let action = decide_content(
        PreserveMode::Exchange,
        &scene(Some(new_file()), Some(old_file()), None),
    );
    assert_eq!(
        action,
        ContentAction::Restore {
            from: Holder::Blob,
            displace: true
        }
    );
}

/// Covers the case: hard link block shares identity with untouched target.
#[test]
fn hard_link_block_shares_identity_with_untouched_target() {
    let action = decide_content(
        PreserveMode::Hardlink,
        &scene(Some(old_file()), Some(old_file()), None),
    );
    assert_eq!(action, ContentAction::Keep);
}

/// Covers the case: replace backup with missing target name restores backup.
#[test]
fn replace_backup_with_missing_target_name_restores_backup() {
    let action = decide_content(
        PreserveMode::ReplaceBackup,
        &scene(None, Some(old_file()), Some(new_file())),
    );
    assert_eq!(
        action,
        ContentAction::Restore {
            from: Holder::Blob,
            displace: false
        }
    );
}

/// Covers the case: copy block restores after switch.
#[test]
fn copy_block_restores_after_switch() {
    for mode in [PreserveMode::Clone, PreserveMode::Copy] {
        let action = decide_content(mode, &scene(Some(new_file()), Some(copy_of_old()), None));
        assert_eq!(
            action,
            ContentAction::Restore {
                from: Holder::Blob,
                displace: true
            }
        );
    }
}

/// Covers the case: in place write is detected by modification time.
#[test]
fn in_place_write_is_detected_by_modification_time() {
    let written_in_place = Facts {
        modified_ns: Some(2_000),
        ..old_file()
    };
    let action = decide_content(
        PreserveMode::Copy,
        &scene(Some(written_in_place), Some(copy_of_old()), None),
    );
    assert_eq!(
        action,
        ContentAction::Restore {
            from: Holder::Blob,
            displace: true
        }
    );
}

/// Covers the case: copy block of wrong size is not used.
#[test]
fn copy_block_of_wrong_size_is_not_used() {
    let truncated = Facts {
        size: Some(4),
        ..copy_of_old()
    };
    let action = decide_content(
        PreserveMode::Copy,
        &scene(Some(new_file()), Some(truncated), None),
    );
    assert_eq!(action, ContentAction::Lost);
}

/// Covers the case: changed target without previous content is lost.
#[test]
fn changed_target_without_previous_content_is_lost() {
    let action = decide_content(PreserveMode::Moved, &scene(Some(new_file()), None, None));
    assert_eq!(action, ContentAction::Lost);
}

/// Covers the case: target with the recorded identity and another modification time is not kept.
#[test]
fn target_with_the_recorded_identity_and_another_modification_time_is_not_kept() {
    let touched = Facts {
        modified_ns: Some(3_000),
        ..old_file()
    };
    let action = decide_content(
        PreserveMode::Exchange,
        &scene(Some(touched), None, Some(new_file())),
    );
    assert_eq!(action, ContentAction::Lost);
    let untouched = decide_content(
        PreserveMode::Exchange,
        &scene(Some(old_file()), None, Some(new_file())),
    );
    assert_eq!(untouched, ContentAction::Keep);
}

/// Covers the case: created target is displaced and absent one kept.
#[test]
fn created_target_is_displaced_and_absent_one_kept() {
    let created = TargetScene {
        existed: false,
        target: Some(new_file()),
        ..TargetScene::default()
    };
    assert_eq!(
        decide_content(PreserveMode::Created, &created),
        ContentAction::DisplaceCreated
    );
    assert_eq!(
        decide_content(PreserveMode::Copy, &created),
        ContentAction::DisplaceCreated
    );
    let absent = TargetScene::default();
    assert_eq!(
        decide_content(PreserveMode::Created, &absent),
        ContentAction::Keep
    );
    assert_eq!(
        decide_content(PreserveMode::Exchange, &absent),
        ContentAction::Keep
    );
}

/// Covers the case: known hash decides when identity is missing.
#[test]
fn known_hash_decides_when_identity_is_missing() {
    let hash = ContentHash([7; 32]);
    let before = Facts {
        kind: Some(FileKind::File),
        size: Some(10),
        hash: Some(hash),
        ..Facts::default()
    };
    let unknown_target = Facts {
        kind: Some(FileKind::File),
        size: Some(10),
        ..Facts::default()
    };
    let mut scene = TargetScene {
        existed: true,
        before,
        target: Some(unknown_target),
        blob: Some(unknown_target),
        staged: None,
    };
    assert_eq!(
        decide_content(PreserveMode::Exchange, &scene),
        ContentAction::NeedHashes
    );
    scene.target = Some(Facts {
        hash: Some(ContentHash([8; 32])),
        ..unknown_target
    });
    scene.blob = Some(Facts {
        hash: Some(hash),
        ..unknown_target
    });
    assert_eq!(
        decide_content(PreserveMode::Exchange, &scene),
        ContentAction::Restore {
            from: Holder::Blob,
            displace: true
        }
    );
    scene.target = Some(Facts {
        hash: Some(hash),
        ..unknown_target
    });
    assert_eq!(
        decide_content(PreserveMode::Exchange, &scene),
        ContentAction::Keep
    );
}

/// Covers the case: untouched target without identity is hashed before a copy block is used.
#[test]
fn untouched_target_without_identity_is_hashed_before_a_copy_block_is_used() {
    let hash = ContentHash([7; 32]);
    let before = Facts {
        kind: Some(FileKind::File),
        size: Some(10),
        hash: Some(hash),
        ..Facts::default()
    };
    let same_size = Facts {
        kind: Some(FileKind::File),
        size: Some(10),
        modified_ns: Some(1_000),
        file_id: Some(OLD_ID),
        hash: None,
    };
    let mut scene = TargetScene {
        existed: true,
        before,
        target: Some(same_size),
        blob: Some(Facts {
            file_id: Some(COPY_ID),
            ..same_size
        }),
        staged: None,
    };
    assert_eq!(
        decide_content(PreserveMode::Copy, &scene),
        ContentAction::NeedHashes
    );
    scene.target = Some(Facts {
        hash: Some(hash),
        ..same_size
    });
    assert_eq!(
        decide_content(PreserveMode::Copy, &scene),
        ContentAction::Keep
    );
}

/// Covers the case: directory identity ignores modification time.
#[test]
fn directory_identity_ignores_modification_time() {
    let before = Facts {
        kind: Some(FileKind::Directory),
        file_id: Some(OLD_ID),
        modified_ns: Some(1),
        ..Facts::default()
    };
    let moved = Facts {
        modified_ns: Some(5),
        ..before
    };
    let scene = TargetScene {
        existed: true,
        before,
        target: None,
        blob: Some(moved),
        staged: None,
    };
    assert_eq!(
        decide_content(PreserveMode::Moved, &scene),
        ContentAction::Restore {
            from: Holder::Blob,
            displace: false
        }
    );
}

/// Covers the case: kind change is a difference.
#[test]
fn kind_change_is_a_difference() {
    let link = Facts {
        kind: Some(FileKind::Symlink),
        ..old_file()
    };
    let action = decide_content(
        PreserveMode::Moved,
        &scene(Some(link), Some(old_file()), None),
    );
    assert_eq!(
        action,
        ContentAction::Restore {
            from: Holder::Blob,
            displace: true
        }
    );
}

/// Covers the case: strategies without content are not decided here.
#[test]
fn strategies_without_content_are_not_decided_here() {
    for mode in [
        PreserveMode::None,
        PreserveMode::Meta,
        PreserveMode::Append,
        PreserveMode::Rename,
        PreserveMode::Value,
        PreserveMode::Ref,
        PreserveMode::External,
    ] {
        assert_eq!(
            decide_content(mode, &scene(Some(new_file()), Some(old_file()), None)),
            ContentAction::Lost
        );
    }
}

/// Covers the case: equal hashes are the same and different hashes are different.
#[test]
fn equal_hashes_are_the_same_and_different_hashes_are_different() {
    let recorded = Facts {
        hash: Some(ContentHash([1; 32])),
        ..old_file()
    };
    let same = Facts {
        hash: Some(ContentHash([1; 32])),
        file_id: Some(COPY_ID),
        ..old_file()
    };
    let other = Facts {
        hash: Some(ContentHash([2; 32])),
        ..old_file()
    };
    for identity in [Identity::Original, Identity::Copy] {
        assert_eq!(likeness(&recorded, &same, identity), Likeness::Same);
        assert_eq!(likeness(&recorded, &other, identity), Likeness::Different);
    }
}

/// Covers the case: another kind is different for both identities.
#[test]
fn another_kind_is_different_for_both_identities() {
    let directory = Facts {
        kind: Some(FileKind::Directory),
        ..old_file()
    };
    for identity in [Identity::Original, Identity::Copy] {
        assert_eq!(
            likeness(&old_file(), &directory, identity),
            Likeness::Different
        );
    }
}

/// Covers the case: target restored from a copy is decided by its hash.
#[test]
fn target_restored_from_a_copy_is_decided_by_its_hash() {
    let hash = ContentHash([7; 32]);
    let before = Facts {
        hash: Some(hash),
        ..old_file()
    };
    let restored = Facts {
        file_id: Some(COPY_ID),
        modified_ns: Some(5),
        ..old_file()
    };
    let scene = TargetScene {
        existed: true,
        before,
        target: Some(restored),
        ..TargetScene::default()
    };
    for mode in [PreserveMode::Copy, PreserveMode::Clone] {
        assert_eq!(decide_content(mode, &scene), ContentAction::NeedHashes);
        let same = TargetScene {
            target: Some(Facts {
                hash: Some(hash),
                ..restored
            }),
            ..scene
        };
        assert_eq!(decide_content(mode, &same), ContentAction::Keep);
        let changed = TargetScene {
            target: Some(Facts {
                hash: Some(ContentHash([8; 32])),
                ..restored
            }),
            ..scene
        };
        assert_eq!(decide_content(mode, &changed), ContentAction::Lost);
    }
    assert_eq!(
        decide_content(PreserveMode::Moved, &scene),
        ContentAction::Lost
    );
}

/// Covers the case: copy identity is decided by size and then by hash.
#[test]
fn copy_identity_is_decided_by_size_and_then_by_hash() {
    let sized = Facts {
        kind: Some(FileKind::File),
        size: Some(10),
        ..Facts::default()
    };
    let longer = Facts {
        size: Some(11),
        ..sized
    };
    assert_eq!(likeness(&sized, &sized, Identity::Copy), Likeness::Same);
    assert_eq!(
        likeness(&sized, &longer, Identity::Copy),
        Likeness::Different
    );
    let hashed = Facts {
        kind: Some(FileKind::File),
        hash: Some(ContentHash([3; 32])),
        ..Facts::default()
    };
    let unhashed = Facts {
        kind: Some(FileKind::File),
        size: Some(10),
        ..Facts::default()
    };
    assert_eq!(
        likeness(&hashed, &unhashed, Identity::Copy),
        Likeness::Undecided
    );
    let nothing = Facts {
        kind: Some(FileKind::File),
        ..Facts::default()
    };
    assert_eq!(
        likeness(&nothing, &unhashed, Identity::Copy),
        Likeness::Different
    );
}

/// Covers the case: original identity without file identity is decided by size and hash.
#[test]
fn original_identity_without_file_identity_is_decided_by_size_and_hash() {
    let sized = Facts {
        kind: Some(FileKind::File),
        size: Some(10),
        ..Facts::default()
    };
    let longer = Facts {
        size: Some(11),
        ..sized
    };
    assert_eq!(
        likeness(&sized, &longer, Identity::Original),
        Likeness::Different
    );
    assert_eq!(
        likeness(&sized, &sized, Identity::Original),
        Likeness::Different
    );
    let hashed = Facts {
        hash: Some(ContentHash([4; 32])),
        ..sized
    };
    assert_eq!(
        likeness(&hashed, &sized, Identity::Original),
        Likeness::Undecided
    );
}

/// Covers the case: original identity with a missing modification time is the same file.
#[test]
fn original_identity_with_a_missing_modification_time_is_the_same_file() {
    let recorded = Facts {
        modified_ns: None,
        ..old_file()
    };
    assert_eq!(
        likeness(&recorded, &old_file(), Identity::Original),
        Likeness::Same
    );
    let other_file = Facts {
        file_id: Some(NEW_ID),
        ..old_file()
    };
    assert_eq!(
        likeness(&old_file(), &other_file, Identity::Original),
        Likeness::Different
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
