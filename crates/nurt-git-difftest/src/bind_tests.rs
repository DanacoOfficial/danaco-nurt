// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-difftest/src/bind_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (bind_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn table(text: &str) -> toml::Table {
    toml::from_str(text).unwrap()
}

fn root() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from("C:/case/repo")
    } else {
        PathBuf::from("/case/repo")
    }
}

#[test]
fn the_built_in_catalog_lists_every_git_command() {
    let catalog = Catalog::git().unwrap();
    for name in [
        "git.status",
        "git.merge",
        "git.push",
        "git.stash",
        "git.worktree",
    ] {
        assert!(catalog.command(name).is_some(), "{name}");
    }
}

#[test]
fn adds_the_repository_and_explicit_defaults() {
    let catalog = Catalog::git().unwrap();
    let binding = catalog
        .bind("git.merge", &table("branch = \"topic\""), &root())
        .unwrap();
    let args = &binding.args;
    assert!(binding.unknown.is_empty());
    assert_eq!(args.value("branch"), Some(&Value::Text("topic".into())));
    assert_eq!(args.value("action"), Some(&Value::Enum("start".into())));
    assert!(args.is_defaulted("action"));
    assert_eq!(args.value("no_commit"), Some(&Value::Bool(false)));
    assert_eq!(args.get("message"), Some(&ArgValue::Absent));
    assert_eq!(
        args.value("repo"),
        Some(&Value::Path(
            AbsPath::new(root()).unwrap().to_language_string()
        ))
    );
}

#[test]
fn wraps_the_repository_in_a_list_when_the_parameter_is_a_list() {
    let catalog = Catalog::git().unwrap();
    let binding = catalog
        .bind("git.status", &toml::Table::new(), &root())
        .unwrap();
    assert!(matches!(binding.args.value("repo"), Some(Value::List(items)) if items.len() == 1));
    assert_eq!(binding.args.value("limit"), Some(&Value::Int(200)));
}

#[test]
fn resolves_relative_paths_against_the_repository() {
    let catalog = Catalog::git().unwrap();
    let binding = catalog
        .bind(
            "git.stash",
            &table("action = \"push\"\npaths = [\"a.txt\", \"dir/b\"]"),
            &root(),
        )
        .unwrap();
    let Some(Value::List(paths)) = binding.args.value("paths") else {
        panic!("paths are not a list");
    };
    assert!(matches!(&paths[1], Value::Path(path) if path.ends_with("/case/repo/dir/b")));
}

#[test]
fn rejects_values_of_the_wrong_type() {
    let catalog = Catalog::git().unwrap();
    let error = catalog
        .bind("git.merge", &table("action = \"rewind\""), &root())
        .unwrap_err();
    assert!(error.contains("parameter `action`"), "{error}");
    let error = catalog
        .bind("git.merge", &table("no_commit = 1"), &root())
        .unwrap_err();
    assert!(error.contains("bool"), "{error}");
    assert!(
        catalog
            .bind("git.frobnicate", &toml::Table::new(), &root())
            .is_err()
    );
}

#[test]
fn binds_parameters_missing_from_the_catalog_by_their_toml_type() {
    let catalog = Catalog::git().unwrap();
    let binding = catalog
        .bind("git.push", &table("extra = [1, \"x\"]"), &root())
        .unwrap();
    assert!(binding.unknown.contains(&"extra".to_owned()));
    assert_eq!(
        binding.args.value("extra"),
        Some(&Value::List(vec![Value::Int(1), Value::Text("x".into())]))
    );
}

#[test]
fn converts_regex_range_instant_and_union_values() {
    let path = root();
    let regex_type: ParamType = "regex".parse().unwrap();
    let converted = convert(&regex_type, &toml::Value::String("/a+/i".into()), &path).unwrap();
    assert!(
        matches!(converted, Value::Regex(regex) if regex.pattern == "a+" && regex.flags.case_insensitive)
    );
    let range_type: ParamType = "range".parse().unwrap();
    assert!(convert(&range_type, &toml::Value::String("2..5".into()), &path).is_ok());
    assert!(convert(&range_type, &toml::Value::String("x".into()), &path).is_err());
    let instant_type: ParamType = "instant".parse().unwrap();
    let converted = convert(
        &instant_type,
        &toml::Value::String("2026-01-01T00:00:00Z".into()),
        &path,
    )
    .unwrap();
    assert_eq!(
        converted,
        Value::Instant(Instant::from_unix_seconds(1_767_225_600).unwrap())
    );
    let union: ParamType = "text | list<text>".parse().unwrap();
    let list = toml::Value::Array(vec![toml::Value::String("a".into())]);
    assert!(matches!(
        convert(&union, &list, &path).unwrap(),
        Value::List(_)
    ));
}

#[test]
fn unquotes_text_defaults() {
    assert_eq!(unquote("\"HEAD\""), "HEAD");
    assert_eq!(unquote("\"a\\\"b\""), "a\"b");
    let ty: ParamType = "text".parse().unwrap();
    assert!(default_value(&ty, "10mb", DefaultKind::Size).is_err());
}

#[test]
fn host_exposes_the_scenario_environment() {
    let home = root();
    let env = GitEnv::new(
        &home,
        ScenarioClock::parse("2026-01-01T12:00:00+02:00").unwrap(),
    );
    let host = ScenarioHost::new(
        &env,
        &home,
        &home,
        ScenarioClock::parse("2026-01-01T12:00:00+02:00").unwrap(),
    );
    assert_eq!(host.info().timezone, "Etc/GMT-2");
    assert_eq!(
        host.env_var("GIT_AUTHOR_NAME"),
        Some(OsString::from(crate::git::IDENTITY_NAME))
    );
    assert_eq!(host.env_vars().len(), env.vars().len());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
