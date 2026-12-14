// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-typescript/tests/decide.rs
// Responsibility:   Flags, module kinds and the rules for node_modules of TypeScript support.
// Dependencies:     nurt_node_typescript
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Flags, module kinds and the rules for `node_modules` of TypeScript support.
//!
//! The `node_modules` cases follow `test/es-module/test-typescript.mjs` of
//! Node.js 26.14.0: a private package is stripped only with
//! `--experimental-strip-private-modules`, a nested `package.json` cannot make
//! a package private, a private package bundled in a public one is refused,
//! and a public package is refused with or without the flag.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

use std::path::Path;

use nurt_node_typescript::{
    Decision, ModuleKind, PackageType, TypeScriptErrorCode, TypeScriptExtension, TypeScriptFlag,
    TypeScriptOptions, decide, is_inside_private_package, is_typescript_path,
    is_under_node_modules,
};

/// The packages of a tree: `Some(true)` private, `Some(false)` public, `None`
/// without `package.json`.
fn packages(root: &Path) -> Option<bool> {
    match root.to_str()? {
        "/work/node_modules/private-pkg"
        | "/work/node_modules/bundler-pkg/node_modules/bundled-private"
        | "/work/node_modules/@scope/scoped-private" => Some(true),
        "/work/node_modules/foo"
        | "/work/node_modules/bundler-pkg"
        | "/work/node_modules/fake-private-pkg" => Some(false),
        _ => None,
    }
}

fn with_private_modules() -> TypeScriptOptions {
    TypeScriptOptions {
        strip_private_modules: true,
        ..TypeScriptOptions::default()
    }
}

fn decide_default(path: &str, package_type: PackageType) -> Decision {
    decide(
        Path::new(path),
        &TypeScriptOptions::default(),
        package_type,
        &packages,
    )
    .unwrap()
}

#[test]
fn the_defaults_are_those_of_node_26() {
    let options = TypeScriptOptions::default();
    assert!(options.strip_types);
    assert!(!options.strip_private_modules);
}

#[test]
fn flags_are_recognized_by_their_exact_text() {
    let table = [
        ("--strip-types", Some(TypeScriptFlag::EnableStripTypes)),
        (
            "--experimental-strip-types",
            Some(TypeScriptFlag::EnableStripTypes),
        ),
        ("--no-strip-types", Some(TypeScriptFlag::DisableStripTypes)),
        (
            "--no-experimental-strip-types",
            Some(TypeScriptFlag::DisableStripTypes),
        ),
        (
            "--experimental-strip-private-modules",
            Some(TypeScriptFlag::EnableStripPrivateModules),
        ),
        (
            "--no-experimental-strip-private-modules",
            Some(TypeScriptFlag::DisableStripPrivateModules),
        ),
        ("--strip-types=false", None),
        ("--experimental-transform-types", None),
        ("--strip", None),
        ("file.ts", None),
    ];
    for (argument, expected) in table {
        assert_eq!(TypeScriptFlag::parse(argument), expected, "{argument}");
    }
}

#[test]
fn the_removed_flag_is_named() {
    assert!(TypeScriptFlag::is_removed_flag(
        "--experimental-transform-types"
    ));
    assert!(!TypeScriptFlag::is_removed_flag(
        "--experimental-strip-types"
    ));
}

#[test]
fn the_flag_without_effect_keeps_stripping_on() {
    let options = TypeScriptOptions::from_arguments(["--experimental-strip-types"]);
    assert_eq!(options, TypeScriptOptions::default());
}

#[test]
fn both_spellings_turn_stripping_off() {
    for flag in ["--no-strip-types", "--no-experimental-strip-types"] {
        let options = TypeScriptOptions::from_arguments([flag]);
        assert!(!options.strip_types, "{flag}");
    }
}

#[test]
fn the_last_occurrence_of_a_flag_wins() {
    let off_then_on =
        TypeScriptOptions::from_arguments(["--no-strip-types", "--experimental-strip-types"]);
    assert!(off_then_on.strip_types);
    let on_then_off =
        TypeScriptOptions::from_arguments(["--experimental-strip-types", "--no-strip-types"]);
    assert!(!on_then_off.strip_types);
}

#[test]
fn other_arguments_are_ignored() {
    let options = TypeScriptOptions::from_arguments([
        "--no-warnings",
        "file.ts",
        "--experimental-strip-private-modules",
        "--",
    ]);
    assert!(options.strip_types);
    assert!(options.strip_private_modules);
}

#[test]
fn the_type_field_of_package_json_maps_to_a_package_type() {
    assert_eq!(
        PackageType::from_package_json_type(Some("module")),
        PackageType::Module
    );
    assert_eq!(
        PackageType::from_package_json_type(Some("commonjs")),
        PackageType::CommonJs
    );
    assert_eq!(
        PackageType::from_package_json_type(Some("esm")),
        PackageType::None
    );
    assert_eq!(PackageType::from_package_json_type(None), PackageType::None);
}

#[test]
fn only_ts_mts_and_cts_are_typescript() {
    let table = [
        ("/work/a.ts", true),
        ("/work/a.mts", true),
        ("/work/a.cts", true),
        ("/work/types.d.ts", true),
        ("/work/a.tsx", false),
        ("/work/a.js", false),
        ("/work/a.TS", false),
        ("/work/.ts", false),
        ("/work/dir.ts/file", false),
    ];
    for (path, expected) in table {
        assert_eq!(is_typescript_path(Path::new(path)), expected, "{path}");
    }
}

#[test]
fn the_module_kind_follows_extension_and_package_type() {
    use PackageType as Package;
    use TypeScriptExtension::{Cts, Mts, Ts};
    let table = [
        (Ts, Package::None, ModuleKind::Detect),
        (Ts, Package::Module, ModuleKind::Module),
        (Ts, Package::CommonJs, ModuleKind::CommonJs),
        (Mts, Package::None, ModuleKind::Module),
        (Mts, Package::Module, ModuleKind::Module),
        (Mts, Package::CommonJs, ModuleKind::Module),
        (Cts, Package::None, ModuleKind::CommonJs),
        (Cts, Package::Module, ModuleKind::CommonJs),
        (Cts, Package::CommonJs, ModuleKind::CommonJs),
    ];
    for (extension, package_type, expected) in table {
        assert_eq!(extension.module_kind(package_type), expected);
    }
}

#[test]
fn the_format_names_are_those_of_the_module_loader() {
    assert_eq!(ModuleKind::Module.format_name(), Some("module-typescript"));
    assert_eq!(
        ModuleKind::CommonJs.format_name(),
        Some("commonjs-typescript")
    );
    assert_eq!(ModuleKind::Detect.format_name(), None);
}

#[test]
fn node_modules_needs_a_separator_on_both_sides() {
    let table = [
        ("/p/node_modules/foo/a.ts", true),
        ("/p/node_modules/", true),
        ("C:\\p\\node_modules\\foo\\a.ts", true),
        ("node_modules/foo/a.ts", false),
        ("/p/my_node_modules/a.ts", false),
        ("/p/node_modules", false),
        ("/p/src/a.ts", false),
    ];
    for (path, expected) in table {
        assert_eq!(is_under_node_modules(Path::new(path)), expected, "{path}");
    }
}

#[test]
fn a_typescript_file_outside_node_modules_is_stripped_by_extension_and_type() {
    assert_eq!(
        decide_default("/work/a.ts", PackageType::Module),
        Decision::Strip {
            extension: TypeScriptExtension::Ts,
            kind: ModuleKind::Module,
            in_node_modules: false,
        }
    );
    assert_eq!(
        decide_default("/work/a.mts", PackageType::CommonJs),
        Decision::Strip {
            extension: TypeScriptExtension::Mts,
            kind: ModuleKind::Module,
            in_node_modules: false,
        }
    );
    assert_eq!(
        decide_default("/work/a.cts", PackageType::Module),
        Decision::Strip {
            extension: TypeScriptExtension::Cts,
            kind: ModuleKind::CommonJs,
            in_node_modules: false,
        }
    );
    assert_eq!(
        decide_default("/work/a.ts", PackageType::None),
        Decision::Strip {
            extension: TypeScriptExtension::Ts,
            kind: ModuleKind::Detect,
            in_node_modules: false,
        }
    );
}

#[test]
fn other_extensions_are_left_to_the_loader() {
    assert_eq!(
        decide_default("/work/a.js", PackageType::None),
        Decision::NotTypeScript
    );
    assert_eq!(
        decide_default("/work/a.tsx", PackageType::None),
        Decision::NotTypeScript
    );
}

#[test]
fn turning_stripping_off_refuses_typescript_with_the_unknown_extension_error() {
    let options = TypeScriptOptions::from_arguments(["--no-strip-types"]);
    let error = decide(
        Path::new("/work/a.ts"),
        &options,
        PackageType::None,
        &packages,
    )
    .unwrap_err();
    assert_eq!(error.code(), TypeScriptErrorCode::UnknownFileExtension);
    assert_eq!(
        error.message(),
        "Unknown file extension \".ts\" for /work/a.ts"
    );
    let other = decide(
        Path::new("/work/a.js"),
        &options,
        PackageType::None,
        &packages,
    );
    assert_eq!(other, Ok(Decision::NotTypeScript));
}

#[test]
fn a_file_below_node_modules_is_refused_by_default() {
    for path in [
        "/work/node_modules/foo/foo.ts",
        "/work/node_modules/private-pkg/private-pkg.ts",
    ] {
        let error = decide(
            Path::new(path),
            &TypeScriptOptions::default(),
            PackageType::Module,
            &packages,
        )
        .unwrap_err();
        assert_eq!(
            error.code(),
            TypeScriptErrorCode::UnsupportedNodeModulesStripping,
            "{path}"
        );
        assert_eq!(
            error.message(),
            format!(
                "Stripping types is currently unsupported for files under node_modules, for \"{path}\""
            )
        );
    }
}

#[test]
fn a_private_package_is_stripped_with_the_flag_and_reports_node_modules() {
    let decision = decide(
        Path::new("/work/node_modules/private-pkg/private-pkg.ts"),
        &with_private_modules(),
        PackageType::Module,
        &packages,
    )
    .unwrap();
    assert_eq!(
        decision,
        Decision::Strip {
            extension: TypeScriptExtension::Ts,
            kind: ModuleKind::Module,
            in_node_modules: true,
        }
    );
}

#[test]
fn a_scoped_private_package_is_stripped_with_the_flag() {
    let decision = decide(
        Path::new("/work/node_modules/@scope/scoped-private/index.ts"),
        &with_private_modules(),
        PackageType::CommonJs,
        &packages,
    );
    assert!(matches!(
        decision,
        Ok(Decision::Strip {
            in_node_modules: true,
            ..
        })
    ));
}

#[test]
fn a_public_package_is_refused_even_with_the_flag() {
    let error = decide(
        Path::new("/work/node_modules/foo/foo.ts"),
        &with_private_modules(),
        PackageType::None,
        &packages,
    )
    .unwrap_err();
    assert_eq!(
        error.code(),
        TypeScriptErrorCode::UnsupportedNodeModulesStripping
    );
}

#[test]
fn a_nested_package_json_cannot_make_a_package_private() {
    let path = Path::new("/work/node_modules/fake-private-pkg/lib/fake-private-pkg.ts");
    assert!(!is_inside_private_package(path, &|root: &Path| {
        // The nested `lib/package.json` would say private, but only the root counts.
        assert_eq!(root, Path::new("/work/node_modules/fake-private-pkg"));
        packages(root)
    }));
}

#[test]
fn a_private_package_bundled_in_a_public_one_is_refused() {
    let path = Path::new("/work/node_modules/bundler-pkg/node_modules/bundled-private/b.ts");
    assert!(!is_inside_private_package(path, &packages));
}

#[test]
fn a_path_without_any_package_json_is_refused() {
    assert!(!is_inside_private_package(
        Path::new("/work/node_modules/unknown/x.ts"),
        &packages
    ));
    assert!(!is_inside_private_package(
        Path::new("/work/node_modules"),
        &packages
    ));
}

#[test]
fn a_store_directory_without_package_json_in_the_chain_is_skipped() {
    let lookup = |root: &Path| match root.to_str() {
        Some("/work/node_modules/.store/private-pkg@1/node_modules/private-pkg") => Some(true),
        _ => None,
    };
    let inside = Path::new("/work/node_modules/.store/private-pkg@1/node_modules/private-pkg/x.ts");
    assert!(is_inside_private_package(inside, &lookup));
    let outside = Path::new("/work/node_modules/.store/private-pkg@1/node_modules/other/x.ts");
    assert!(!is_inside_private_package(outside, &lookup));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
