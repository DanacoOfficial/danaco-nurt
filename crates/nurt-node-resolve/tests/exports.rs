// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/tests/exports.rs
// Responsibility:   Tests of the exports and imports fields: conditions, patterns, targets, self-reference.
// Dependencies:     nurt_node_resolve
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `exports` and `imports` on an in-memory file system. The cases
//! follow `test/es-module` and `test/fixtures/node_modules` of the Node.js
//! repository: conditions in the order of the keys, subpath patterns,
//! `null` targets, fallback arrays, invalid targets, self-reference and
//! `#imports`.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

mod common;

use common::{build_resolver, build_resolver_with, esm_error, esm_url};
use nurt_node_resolve::{
    CjsParent, CjsResolution, CjsResolveOptions, ErrorCode, pattern_key_compare,
};

const PARENT: &str = "file:///app/index.mjs";

fn cjs_file(resolver: &nurt_node_resolve::Resolver, request: &str) -> String {
    match resolver
        .cjs_resolve(
            request,
            &CjsParent::module("/app/index.js"),
            &CjsResolveOptions::default(),
        )
        .expect("the request resolves")
    {
        CjsResolution::File(path) => path,
        CjsResolution::Builtin(id) => panic!("unexpected built-in module {id}"),
    }
}

#[test]
fn string_exports_is_the_main_entry() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"name":"pkg","exports":"./main.js"}"#,
        );
        fs.add_file("/app/node_modules/pkg/main.js", "");
        fs.add_file("/app/index.mjs", "");
    });
    assert_eq!(
        esm_url(&resolver, "pkg", PARENT),
        "file:///app/node_modules/pkg/main.js"
    );
}

#[test]
fn conditions_are_matched_in_the_order_of_the_keys() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/first/package.json",
            r#"{"exports":{".":{"import":"./esm.mjs","default":"./other.js"}}}"#,
        );
        fs.add_file(
            "/app/node_modules/second/package.json",
            r#"{"exports":{".":{"default":"./other.js","import":"./esm.mjs"}}}"#,
        );
        for package in ["first", "second"] {
            fs.add_file(&format!("/app/node_modules/{package}/esm.mjs"), "");
            fs.add_file(&format!("/app/node_modules/{package}/other.js"), "");
        }
    });
    assert_eq!(
        esm_url(&resolver, "first", PARENT),
        "file:///app/node_modules/first/esm.mjs"
    );
    assert_eq!(
        esm_url(&resolver, "second", PARENT),
        "file:///app/node_modules/second/other.js"
    );
}

#[test]
fn import_and_require_select_different_files() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/dual/package.json",
            r#"{"name":"dual","exports":{".":{"import":"./dist/index.mjs","require":"./dist/index.cjs"}}}"#,
        );
        fs.add_file("/app/node_modules/dual/dist/index.mjs", "");
        fs.add_file("/app/node_modules/dual/dist/index.cjs", "");
    });
    assert_eq!(
        esm_url(&resolver, "dual", PARENT),
        "file:///app/node_modules/dual/dist/index.mjs"
    );
    assert_eq!(
        cjs_file(&resolver, "dual"),
        "/app/node_modules/dual/dist/index.cjs"
    );
}

#[test]
fn module_sync_follows_the_require_module_option() {
    let setup = |fs: &mut nurt_node_resolve::MemoryFs| {
        fs.add_file(
            "/app/node_modules/sync/package.json",
            r#"{"exports":{".":{"module-sync":"./sync.mjs","require":"./plain.cjs","default":"./plain.js"}}}"#,
        );
        for name in ["sync.mjs", "plain.cjs", "plain.js"] {
            fs.add_file(&format!("/app/node_modules/sync/{name}"), "");
        }
    };
    let enabled = build_resolver(setup);
    assert_eq!(
        cjs_file(&enabled, "sync"),
        "/app/node_modules/sync/sync.mjs"
    );
    assert_eq!(
        esm_url(&enabled, "sync", PARENT),
        "file:///app/node_modules/sync/sync.mjs"
    );

    let disabled = build_resolver_with(setup, |options| options.require_module = false);
    assert_eq!(
        cjs_file(&disabled, "sync"),
        "/app/node_modules/sync/plain.cjs"
    );
    assert_eq!(
        esm_url(&disabled, "sync", PARENT),
        "file:///app/node_modules/sync/plain.js"
    );
}

#[test]
fn user_conditions_extend_the_set() {
    let setup = |fs: &mut nurt_node_resolve::MemoryFs| {
        fs.add_file(
            "/app/node_modules/custom/package.json",
            r#"{"exports":{".":{"development":"./dev.js","default":"./prod.js"}}}"#,
        );
        fs.add_file("/app/node_modules/custom/dev.js", "");
        fs.add_file("/app/node_modules/custom/prod.js", "");
    };
    let plain = build_resolver(setup);
    assert_eq!(
        esm_url(&plain, "custom", PARENT),
        "file:///app/node_modules/custom/prod.js"
    );
    let tuned = build_resolver_with(setup, |options| {
        options.user_conditions.push("development".to_string())
    });
    assert_eq!(
        esm_url(&tuned, "custom", PARENT),
        "file:///app/node_modules/custom/dev.js"
    );
    assert_eq!(
        cjs_file(&tuned, "custom"),
        "/app/node_modules/custom/dev.js"
    );
}

#[test]
fn node_addons_condition_can_be_disabled() {
    let setup = |fs: &mut nurt_node_resolve::MemoryFs| {
        fs.add_file(
            "/app/node_modules/native/package.json",
            r#"{"exports":{"node-addons":"./addon.js","default":"./wasm.js"}}"#,
        );
        fs.add_file("/app/node_modules/native/addon.js", "");
        fs.add_file("/app/node_modules/native/wasm.js", "");
    };
    let with_addons = build_resolver(setup);
    assert_eq!(
        esm_url(&with_addons, "native", PARENT),
        "file:///app/node_modules/native/addon.js"
    );
    let without = build_resolver_with(setup, |options| options.no_addons = true);
    assert_eq!(
        esm_url(&without, "native", PARENT),
        "file:///app/node_modules/native/wasm.js"
    );
}

#[test]
fn subpath_pattern_expands_the_star() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{"./features/*":"./src/features/*.js"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/src/features/a/b.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "pkg/features/a/b", PARENT),
        "file:///app/node_modules/pkg/src/features/a/b.js"
    );
    assert_eq!(
        cjs_file(&resolver, "pkg/features/a/b"),
        "/app/node_modules/pkg/src/features/a/b.js"
    );
}

#[test]
fn most_specific_pattern_wins_and_null_blocks() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{"./features/*":"./src/*.js","./features/private/*":null,"./features/private/open":"./src/open.js"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/src/x.js", "");
        fs.add_file("/app/node_modules/pkg/src/open.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "pkg/features/x", PARENT),
        "file:///app/node_modules/pkg/src/x.js"
    );
    assert_eq!(
        esm_url(&resolver, "pkg/features/private/open", PARENT),
        "file:///app/node_modules/pkg/src/open.js"
    );
    let error = esm_error(&resolver, "pkg/features/private/y", PARENT);
    assert_eq!(error.code, ErrorCode::PackagePathNotExported);
    assert_eq!(
        error.message,
        "Package subpath './features/private/y' is not defined by \"exports\" in /app/node_modules/pkg/package.json imported from /app/index.mjs"
    );
}

#[test]
fn pattern_with_a_suffix_requires_the_suffix() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{"./*.js":"./lib/*.js"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/lib/a.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "pkg/a.js", PARENT),
        "file:///app/node_modules/pkg/lib/a.js"
    );
    assert_eq!(
        esm_error(&resolver, "pkg/a.json", PARENT).code,
        ErrorCode::PackagePathNotExported
    );
}

#[test]
fn null_main_target_reports_no_main() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{".":null}}"#,
        );
    });
    let error = esm_error(&resolver, "pkg", PARENT);
    assert_eq!(error.code, ErrorCode::PackagePathNotExported);
    assert_eq!(
        error.message,
        "No \"exports\" main defined in /app/node_modules/pkg/package.json imported from /app/index.mjs"
    );
}

#[test]
fn unlisted_subpath_is_not_exported() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{".":"./main.js"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/main.js", "");
        fs.add_file("/app/node_modules/pkg/internal.js", "");
    });
    let error = esm_error(&resolver, "pkg/internal.js", PARENT);
    assert_eq!(error.code, ErrorCode::PackagePathNotExported);
    assert_eq!(
        error.message,
        "Package subpath './internal.js' is not defined by \"exports\" in /app/node_modules/pkg/package.json imported from /app/index.mjs"
    );
}

#[test]
fn fallback_array_skips_invalid_targets() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{".":["not-relative","./ok.js"],"./bad":["a","b"]}}"#,
        );
        fs.add_file("/app/node_modules/pkg/ok.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "pkg", PARENT),
        "file:///app/node_modules/pkg/ok.js"
    );
    let error = esm_error(&resolver, "pkg/bad", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidPackageTarget);
    assert_eq!(
        error.message,
        "Invalid \"exports\" target \"b\" defined for './bad' in the package config /app/node_modules/pkg/package.json imported from /app/index.mjs; targets must start with \"./\""
    );
}

#[test]
fn target_outside_the_package_is_invalid() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{".":"../escape.js","./a":"./../x.js"}}"#,
        );
    });
    let main = esm_error(&resolver, "pkg", PARENT);
    assert_eq!(main.code, ErrorCode::InvalidPackageTarget);
    assert_eq!(
        main.message,
        "Invalid \"exports\" main target \"../escape.js\" defined in the package config /app/node_modules/pkg/package.json imported from /app/index.mjs; targets must start with \"./\""
    );
    let subpath = esm_error(&resolver, "pkg/a", PARENT);
    assert_eq!(subpath.code, ErrorCode::InvalidPackageTarget);
    assert_eq!(
        subpath.message,
        "Invalid \"exports\" target \"./../x.js\" defined for './a' in the package config /app/node_modules/pkg/package.json imported from /app/index.mjs"
    );
}

#[test]
fn dot_and_node_modules_segments_in_targets_are_invalid() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{"./a":"./x/../y.js","./b":"./node_modules/x.js","./c":"./%2e%2e/y.js","./d":"./NODE_MODULES/x.js"}}"#,
        );
    });
    for subpath in ["a", "b", "c", "d"] {
        let error = esm_error(&resolver, &format!("pkg/{subpath}"), PARENT);
        assert_eq!(
            error.code,
            ErrorCode::InvalidPackageTarget,
            "subpath {subpath}"
        );
    }
}

#[test]
fn pattern_match_with_dot_segments_is_rejected() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{"./*":"./lib/*.js"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/lib/ok.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "pkg/ok", PARENT),
        "file:///app/node_modules/pkg/lib/ok.js"
    );
    let error = esm_error(&resolver, "pkg/../etc", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidModuleSpecifier);
    assert_eq!(
        error.message,
        "Invalid module \"./../etc\" request is not a valid match in pattern \"./*\" for the \"exports\" resolution of /app/node_modules/pkg/package.json imported from /app/index.mjs"
    );
    let hidden = esm_error(&resolver, "pkg/node_modules/x", PARENT);
    assert_eq!(hidden.code, ErrorCode::InvalidModuleSpecifier);
}

#[test]
fn mixed_subpath_and_condition_keys_are_an_invalid_config() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{".":"./a.js","import":"./b.js"}}"#,
        );
    });
    let error = esm_error(&resolver, "pkg", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidPackageConfig);
    assert!(
        error.message.starts_with(
            "Invalid package config /app/node_modules/pkg/package.json while importing file:///app/index.mjs. \"exports\" cannot contain some keys starting with '.' and some not."
        ),
        "{}",
        error.message
    );
}

#[test]
fn numeric_condition_keys_are_an_invalid_config() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{".":{"1":"./a.js","default":"./b.js"}}}"#,
        );
    });
    let error = esm_error(&resolver, "pkg", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidPackageConfig);
    assert_eq!(
        error.message,
        "Invalid package config /app/node_modules/pkg/package.json while importing file:///app/index.mjs. \"exports\" cannot contain numeric property keys."
    );
}

#[test]
fn keys_that_end_with_a_slash_do_not_map_folders() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{"./data/":"./data/"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/data/x.json", "{}");
    });
    for specifier in ["pkg/data/x.json", "pkg/data/"] {
        let error = esm_error(&resolver, specifier, PARENT);
        assert_eq!(error.code, ErrorCode::PackagePathNotExported, "{specifier}");
    }
}

#[test]
fn self_reference_resolves_through_exports() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/package.json",
            r#"{"name":"self-pkg","exports":{".":"./lib/index.js","./feature":"./lib/feature.js"}}"#,
        );
        fs.add_file("/app/lib/index.js", "");
        fs.add_file("/app/lib/feature.js", "");
        fs.add_file("/app/src/a.mjs", "");
    });
    assert_eq!(
        esm_url(&resolver, "self-pkg", "file:///app/src/a.mjs"),
        "file:///app/lib/index.js"
    );
    assert_eq!(
        esm_url(&resolver, "self-pkg/feature", "file:///app/src/a.mjs"),
        "file:///app/lib/feature.js"
    );
    let error = esm_error(&resolver, "self-pkg/hidden", "file:///app/src/a.mjs");
    assert_eq!(error.code, ErrorCode::PackagePathNotExported);

    let found = resolver
        .cjs_resolve(
            "self-pkg/feature",
            &CjsParent::module("/app/src/a.js"),
            &CjsResolveOptions::default(),
        )
        .expect("the self-reference resolves");
    assert_eq!(
        found,
        CjsResolution::File("/app/lib/feature.js".to_string())
    );
}

#[test]
fn self_reference_needs_exports() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/package.json",
            r#"{"name":"self-pkg","main":"./lib/index.js"}"#,
        );
        fs.add_file("/app/lib/index.js", "");
        fs.add_file("/app/src/a.mjs", "");
    });
    let error = esm_error(&resolver, "self-pkg", "file:///app/src/a.mjs");
    assert_eq!(error.code, ErrorCode::ModuleNotFound);
    assert_eq!(
        error.message,
        "Cannot find package 'self-pkg' imported from /app/src/a.mjs"
    );
}

#[test]
fn imports_select_conditions_patterns_and_packages() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/package.json",
            r##"{"name":"app","imports":{"#dep":{"node":"dep-node-native","default":"./polyfill.js"},"#internal/*":"./src/internal/*.js","#exact":"./exact.js"}}"##,
        );
        fs.add_file(
            "/app/node_modules/dep-node-native/package.json",
            r#"{"main":"entry.js"}"#,
        );
        fs.add_file("/app/node_modules/dep-node-native/entry.js", "");
        fs.add_file("/app/polyfill.js", "");
        fs.add_file("/app/src/internal/util.js", "");
        fs.add_file("/app/exact.js", "");
        fs.add_file("/app/index.mjs", "");
    });
    assert_eq!(
        esm_url(&resolver, "#dep", PARENT),
        "file:///app/node_modules/dep-node-native/entry.js"
    );
    assert_eq!(
        esm_url(&resolver, "#internal/util", PARENT),
        "file:///app/src/internal/util.js"
    );
    assert_eq!(esm_url(&resolver, "#exact", PARENT), "file:///app/exact.js");

    let found = resolver
        .cjs_resolve(
            "#internal/util",
            &CjsParent::module("/app/index.js"),
            &CjsResolveOptions::default(),
        )
        .expect("the import resolves for require");
    assert_eq!(
        found,
        CjsResolution::File("/app/src/internal/util.js".to_string())
    );
}

#[test]
fn imports_without_the_node_condition_fall_back_to_default() {
    let resolver = build_resolver_with(
        |fs| {
            fs.add_file(
                "/app/package.json",
                r##"{"imports":{"#dep":{"browser":"./browser.js","default":"./polyfill.js"}}}"##,
            );
            fs.add_file("/app/polyfill.js", "");
            fs.add_file("/app/browser.js", "");
        },
        |options| options.user_conditions.push("browser".to_string()),
    );
    assert_eq!(esm_url(&resolver, "#dep", PARENT), "file:///app/browser.js");
}

#[test]
fn imports_report_what_is_not_defined() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/package.json", r##"{"imports":{"#a":"./a.js"}}"##);
        fs.add_file("/other/x.mjs", "");
    });
    let missing = esm_error(&resolver, "#nope", PARENT);
    assert_eq!(missing.code, ErrorCode::PackageImportNotDefined);
    assert_eq!(
        missing.message,
        "Package import specifier \"#nope\" is not defined in package /app/package.json imported from /app/index.mjs"
    );
    let outside = esm_error(&resolver, "#a", "file:///other/x.mjs");
    assert_eq!(
        outside.message,
        "Package import specifier \"#a\" is not defined imported from /other/x.mjs"
    );
    let bare = esm_error(&resolver, "#", PARENT);
    assert_eq!(bare.code, ErrorCode::InvalidModuleSpecifier);
    assert_eq!(
        bare.message,
        "Invalid module \"#\" is not a valid internal imports specifier name imported from /app/index.mjs"
    );
    let slash = esm_error(&resolver, "#a/", PARENT);
    assert_eq!(slash.code, ErrorCode::InvalidModuleSpecifier);
}

#[test]
fn imports_targets_must_stay_inside_the_package() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/package.json",
            r##"{"imports":{"#up":"../outside.js","#abs":"/abs.js","#url":"node:fs"}}"##,
        );
    });
    for specifier in ["#up", "#abs", "#url"] {
        let error = esm_error(&resolver, specifier, PARENT);
        assert_eq!(error.code, ErrorCode::InvalidPackageTarget, "{specifier}");
        assert!(
            error.message.starts_with(&format!(
                "Invalid \"imports\" target \"{}\" defined for '{specifier}' in the package config /app/package.json imported from /app/index.mjs",
                match specifier {
                    "#up" => "../outside.js",
                    "#abs" => "/abs.js",
                    _ => "node:fs",
                }
            )),
            "{}",
            error.message
        );
    }
}

#[test]
fn pattern_key_compare_orders_by_specificity() {
    assert_eq!(pattern_key_compare("./a/*", "./*"), -1);
    assert_eq!(pattern_key_compare("./*", "./a/*"), 1);
    assert_eq!(pattern_key_compare("./a*", "./a*.js"), 1);
    assert_eq!(pattern_key_compare("./a*.js", "./a*"), -1);
    assert_eq!(pattern_key_compare("./x/*", "./y/*"), 0);
    assert_eq!(pattern_key_compare("", "./*"), 1);
    assert_eq!(pattern_key_compare("./exact", "./*"), -1);
}

#[test]
fn require_uses_exports_and_ignores_main() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"main":"other.js","exports":{".":"./lib/main.js","./feature":"./lib/feature.js"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/other.js", "");
        fs.add_file("/app/node_modules/pkg/lib/main.js", "");
        fs.add_file("/app/node_modules/pkg/lib/feature.js", "");
    });
    assert_eq!(
        cjs_file(&resolver, "pkg"),
        "/app/node_modules/pkg/lib/main.js"
    );
    assert_eq!(
        cjs_file(&resolver, "pkg/feature"),
        "/app/node_modules/pkg/lib/feature.js"
    );
}

#[test]
fn require_cannot_reach_files_that_exports_hides() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{".":"./lib/main.js"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/lib/main.js", "");
        fs.add_file("/app/node_modules/pkg/lib/feature.js", "");
    });
    for request in ["pkg/lib/feature.js", "pkg/package.json"] {
        let error = resolver
            .cjs_resolve(
                request,
                &CjsParent::module("/app/index.js"),
                &CjsResolveOptions::default(),
            )
            .expect_err("the file is not exported");
        assert_eq!(error.code, ErrorCode::PackagePathNotExported, "{request}");
    }
    let error = resolver
        .cjs_resolve(
            "pkg/lib/feature.js",
            &CjsParent::module("/app/index.js"),
            &CjsResolveOptions::default(),
        )
        .expect_err("the file is not exported");
    assert_eq!(
        error.message,
        "Package subpath './lib/feature.js' is not defined by \"exports\" in /app/node_modules/pkg/package.json"
    );
}

#[test]
fn scoped_packages_resolve_and_names_are_validated() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/@scope/pkg/package.json",
            r#"{"exports":{".":"./i.js"}}"#,
        );
        fs.add_file("/app/node_modules/@scope/pkg/i.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "@scope/pkg", PARENT),
        "file:///app/node_modules/@scope/pkg/i.js"
    );
    assert_eq!(
        cjs_file(&resolver, "@scope/pkg"),
        "/app/node_modules/@scope/pkg/i.js"
    );
    let error = esm_error(&resolver, "@scope", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidModuleSpecifier);
    assert_eq!(
        error.message,
        "Invalid module \"@scope\" is not a valid package name imported from /app/index.mjs"
    );
}

#[test]
fn null_exports_field_counts_as_absent() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"main":"m.js","exports":null}"#,
        );
        fs.add_file("/app/node_modules/pkg/m.js", "");
        fs.add_file("/app/node_modules/pkg/other.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "pkg", PARENT),
        "file:///app/node_modules/pkg/m.js"
    );
    assert_eq!(
        esm_url(&resolver, "pkg/other.js", PARENT),
        "file:///app/node_modules/pkg/other.js"
    );
}

#[test]
fn encoded_separators_in_a_pattern_match_are_rejected() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/pkg/package.json",
            r#"{"exports":{"./*":"./lib/*.js"}}"#,
        );
        fs.add_file("/app/node_modules/pkg/lib/a.js", "");
    });
    let error = esm_error(&resolver, "pkg/a%2Fb", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidModuleSpecifier);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
