// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::config::tests
// Responsibility:   Tests of config.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// A variable of release 0.1.12 and earlier is refused with its new name
/// instead of being ignored.
#[test]
fn a_former_variable_names_its_new_name() {
    let former = format!("{FORMER_VARIABLE}_MAX_AGE");
    let error = env_layer([(former.as_str(), "7d")], ':').unwrap_err();
    assert!(
        error.to_string().contains("`NURT_TRASH_MAX_AGE`"),
        "{error}"
    );
    let steps = format!("{FORMER_VARIABLE}_MAX_OPS");
    assert_eq!(
        renamed_variable(&steps).as_deref(),
        Some("NURT_LOG_MAX_OPS")
    );
    assert_eq!(
        renamed_variable(FORMER_VARIABLE).as_deref(),
        Some("NURT_TRASH")
    );
    assert_eq!(renamed_variable("NURT_TRASH_MAX_AGE"), None);
}

/// Covers the case: writes sizes with the largest exact unit of both families.
#[test]
fn writes_sizes_with_the_largest_exact_unit_of_both_families() {
    let cases = [
        (1_000_000_000_000_u64, "1tb"),
        (4_000_000_000, "4gb"),
        (1_500_000_000_000, "1500gb"),
        (1 << 41, "2tib"),
        (1_000_000, "1mb"),
        (1_500, "1500b"),
    ];
    for (bytes, text) in cases {
        let size = SizeSetting::from_bytes(bytes);
        assert_eq!(size.to_string(), text);
        assert_eq!(text.parse::<SizeSetting>().unwrap(), size);
    }
}

/// Covers the case: size and duration extremes round trip.
#[test]
fn size_and_duration_extremes_round_trip() {
    let size = SizeSetting::from_bytes(u64::MAX);
    assert_eq!(size.to_string().parse::<SizeSetting>().unwrap(), size);
    let duration = DurationSetting::from_millis(u64::MAX);
    assert_eq!(
        duration.to_string().parse::<DurationSetting>().unwrap(),
        duration
    );
    assert!("18446744073709551616b".parse::<SizeSetting>().is_err());
    assert!("18446744073709551616ms".parse::<DurationSetting>().is_err());
    assert!("30500000000000000w".parse::<DurationSetting>().is_err());
}

/// Covers the case: environment integer accepts the full unsigned range.
#[test]
fn environment_integer_accepts_the_full_unsigned_range() {
    let layer = env_layer([("NURT_MAX_RECORDS", "18446744073709551615")], ':').unwrap();
    let resolved = resolve(&[layer], false).unwrap();
    assert_eq!(resolved.config.limits.max_records, u64::MAX);
}

/// Covers the case: environment integer that is not a number is reported with its key.
#[test]
fn environment_integer_that_is_not_a_number_is_reported_with_its_key() {
    let layer = env_layer([("NURT_SPACE_POLL_MS", "fast")], ':').unwrap();
    let error = resolve(&[layer], false).unwrap_err();
    assert_eq!(error.key.as_deref(), Some("space.poll_ms"));
    assert_eq!(error.level, Some(ConfigLevel::Environment));
}

/// Checks that project file cannot set log keys of an untrusted project.
#[test]
fn project_file_cannot_set_log_keys_of_an_untrusted_project() {
    let values: Map<String, Json> =
        serde_json::from_str(r#"{"nurt-log": {"max_ops": 5}, "output": {"head": 3}}"#).unwrap();
    let layers = [ConfigLayer::new(ConfigLevel::Project, ".nurt.toml", values)];
    let untrusted = resolve(&layers, false).unwrap();
    assert_eq!(untrusted.config.nurt_log.max_ops, StepLimit::Limited(30));
    let kinds: Vec<_> = untrusted.notes.iter().map(|note| note.kind).collect();
    assert_eq!(
        kinds,
        [
            ConfigNoteKind::TrashConfigIgnored,
            ConfigNoteKind::ProjectConfigIgnored
        ]
    );
    let trusted = resolve(&layers, true).unwrap();
    assert_eq!(trusted.config.nurt_log.max_ops, StepLimit::Limited(5));
    assert_eq!(trusted.source("nurt-log.max_ops"), ConfigLevel::Project);
}

/// Covers the case: trust keys are ignored at project and runtime levels.
#[test]
fn trust_keys_are_ignored_at_project_and_runtime_levels() {
    for level in [ConfigLevel::Project, ConfigLevel::Runtime] {
        let values: Map<String, Json> =
            serde_json::from_str(r#"{"scope": {"trusted_projects": ["/home/user/repo"]}}"#)
                .unwrap();
        let layers = [ConfigLayer::new(level, "layer", values)];
        assert!(trusted_projects(&layers).unwrap().is_empty());
    }
}

/// Covers the case: age limit bounds are inclusive.
#[test]
fn age_limit_bounds_are_inclusive() {
    assert!("10s".parse::<AgeLimit>().is_ok());
    assert!("9s".parse::<AgeLimit>().is_err());
    assert!("365d".parse::<AgeLimit>().is_ok());
    assert!("365d1ms".parse::<AgeLimit>().is_err());
    assert!("52w1d".parse::<AgeLimit>().is_ok());
}

/// Covers the case: unknown keys are reported and the other keys are applied.
#[test]
fn unknown_keys_are_reported_and_the_other_keys_are_applied() {
    let values: Map<String, Json> =
        serde_json::from_str(r#"{"nosuch": {"x": 1}, "output": {"head": 7}}"#).unwrap();
    let layers = [ConfigLayer::new(ConfigLevel::User, "nurt.toml", values)];
    let resolved = resolve(&layers, false).unwrap();
    assert_eq!(resolved.config.output.head, 7);
    assert_eq!(resolved.source("output.head"), ConfigLevel::User);
    assert_eq!(resolved.notes.len(), 1);
    assert_eq!(resolved.notes[0].kind, ConfigNoteKind::UnknownKey);
    assert_eq!(resolved.notes[0].key, "nosuch.x");
}

/// Covers the case: a key of a table in the list `programs.catalogs` that the
/// entry does not define is reported with the index of the entry, and the
/// entry is applied.
#[test]
fn unknown_keys_of_a_catalog_entry_are_reported() {
    let values: Map<String, Json> = serde_json::from_str(
        r#"{"programs": {"catalogs": ["/home/user/a.json",
            {"path": "/home/user/b.json", "priority": 2, "enabled": true},
            {"path": "/home/user/c.json", "prioirty": 3, "enabeld": false}]}}"#,
    )
    .unwrap();
    let layers = [ConfigLayer::new(ConfigLevel::User, "nurt.toml", values)];
    let resolved = resolve(&layers, false).unwrap();
    assert_eq!(resolved.config.programs.catalogs.len(), 3);
    let keys: Vec<(&str, ConfigNoteKind)> = resolved
        .notes
        .iter()
        .map(|note| (note.key.as_str(), note.kind))
        .collect();
    assert_eq!(
        keys,
        [
            ("programs.catalogs[2].prioirty", ConfigNoteKind::UnknownKey),
            ("programs.catalogs[2].enabeld", ConfigNoteKind::UnknownKey),
        ]
    );
    assert!(resolved.notes.iter().all(|note| note.origin == "nurt.toml"));
}

/// Checks that a value given for a table names the key level and origin.
#[test]
fn a_value_given_for_a_table_names_the_key_level_and_origin() {
    let values: Map<String, Json> = serde_json::from_str(r#"{"nurt-trash": 5}"#).unwrap();
    let layers = [ConfigLayer::new(ConfigLevel::User, "nurt.toml", values)];
    let error = resolve(&layers, false).unwrap_err();
    assert_eq!(error.key.as_deref(), Some("nurt-trash"));
    assert_eq!(error.level, Some(ConfigLevel::User));
    assert_eq!(error.origin.as_deref(), Some("nurt.toml"));
}

/// Checks that a key of the former section of release 0.1.12 names its new key in
/// `nurt-log` or `nurt-trash`.
#[test]
fn a_key_of_the_former_section_names_the_new_key() {
    for (former, renamed) in [
        (r#"{"journal": {"max_ops": 5}}"#, "nurt-log.max_ops"),
        (r#"{"journal": {"max_age": "1h"}}"#, "nurt-trash.max_age"),
        (
            r#"{"journal": {"floor": {"max_ops": 5}}}"#,
            "nurt-log.floor.max_ops",
        ),
    ] {
        let values: Map<String, Json> = serde_json::from_str(former).unwrap();
        let layers = [ConfigLayer::new(ConfigLevel::User, "nurt.toml", values)];
        let error = resolve(&layers, false).unwrap_err();
        assert!(
            error.message.contains(renamed),
            "{former}: {}",
            error.message
        );
    }
}

/// Checks that higher levels win regardless of the order of the layers.
#[test]
fn higher_levels_win_regardless_of_the_order_of_the_layers() {
    let layer = |level, text: &str| {
        let values: Map<String, Json> = serde_json::from_str(text).unwrap();
        ConfigLayer::new(level, "layer", values)
    };
    let layers = [
        layer(ConfigLevel::Environment, r#"{"nurt-log": {"max_ops": 50}}"#),
        layer(
            ConfigLevel::User,
            r#"{"nurt-log": {"max_ops": 40}, "run": {"timeout": "10s"}}"#,
        ),
        layer(ConfigLevel::User, r#"{"run": {"timeout": "20s"}}"#),
    ];
    let resolved = resolve(&layers, false).unwrap();
    assert_eq!(resolved.config.nurt_log.max_ops, StepLimit::Limited(50));
    assert_eq!(
        resolved.source("nurt-log.max_ops"),
        ConfigLevel::Environment
    );
    assert_eq!(resolved.config.run.timeout.as_millis(), 20_000);
}

/// Checks that settings of one volume are keyed by the mount point.
#[test]
fn settings_of_one_volume_are_keyed_by_the_mount_point() {
    let values: Map<String, Json> =
        serde_json::from_str(r#"{"nurt-trash": {"volume": {"/mnt/a.b": {"max_ops": 5}}}}"#)
            .unwrap();
    let key = r#"nurt-trash.volume."/mnt/a.b".max_ops"#;
    let user = [ConfigLayer::new(
        ConfigLevel::User,
        "nurt.toml",
        values.clone(),
    )];
    let resolved = resolve(&user, false).unwrap();
    let volume = resolved.config.nurt_trash.volume.get("/mnt/a.b").unwrap();
    assert_eq!(volume.max_ops, Some(StepLimit::Limited(5)));
    assert_eq!(resolved.source(key), ConfigLevel::User);
    let project = [ConfigLayer::new(ConfigLevel::Project, ".nurt.toml", values)];
    let ignored = resolve(&project, false).unwrap();
    assert!(ignored.config.nurt_trash.volume.is_empty());
    assert_eq!(ignored.notes[0].kind, ConfigNoteKind::TrashConfigIgnored);
    assert_eq!(ignored.notes[0].key, key);
}

/// Checks that keys are written with quotes where toml requires them.
#[test]
fn keys_are_written_with_quotes_where_toml_requires_them() {
    let segments = ["a", "b c", "d\"e", "f\\g", ""].map(String::from);
    assert_eq!(display_key(&segments), r#"a."b c"."d\"e"."f\\g"."""#);
}

#[test]
fn environment_layer_reads_lists_booleans_and_rejects_other_booleans() {
    let layer = env_layer(
        [
            ("NURT_PROJECT_ROOTS", "/home/user/a::/home/user/b: "),
            ("NURT_SYNTAX_TOLERANT", "NO"),
            ("NURT_THREADS", " 4 "),
        ],
        ':',
    )
    .unwrap();
    let resolved = resolve(&[layer], false).unwrap();
    assert_eq!(
        resolved.config.scope.project_roots,
        ["/home/user/a", "/home/user/b"]
    );
    assert!(!resolved.config.syntax.tolerant);
    assert_eq!(resolved.config.limits.threads, Some(4));
    let error = env_layer([("NURT_SYNTAX_TOLERANT", "maybe")], ':').unwrap_err();
    assert_eq!(error.key.as_deref(), Some("syntax.tolerant"));
}

#[test]
fn every_environment_variable_sets_a_known_key() {
    let known = known_keys().unwrap();
    for var in ENV_VARS {
        assert!(known.iter().any(|key| key == var.key), "{}", var.key);
    }
    assert!(known.iter().any(|key| key == "nurt-trash.pin_max_age"));
    assert!(known.iter().any(|key| key == "nurt-trash.volume"));
    assert!(
        !known
            .iter()
            .any(|key| key.starts_with("nurt-trash.volume."))
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
