// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/tests/cjs.rs
// Responsibility:   Tests of CommonJS resolution: extensions, main, node_modules, global folders, errors, symbolic links, Windows paths and file formats.
// Dependencies:     nurt_node_resolve
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `require.resolve` on an in-memory file system. The cases follow
//! `test/parallel/test-module-*` and `test/fixtures/node_modules` of the
//! Node.js repository: the order of the extensions, the `main` field and its
//! deprecation warning, the walk up the `node_modules` directories, the
//! global folders, the `paths` option, `MODULE_NOT_FOUND` with its require
//! stack, symbolic links, requests with a trailing slash, Windows separators
//! and the format of a file that `require` loads.

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::result_large_err,
    reason = "tests report a failure by panicking and return the error of the resolver"
)]

mod common;

use common::{build_resolver, build_resolver_with, build_windows_resolver};
use nurt_node_resolve::{
    CjsParent, CjsResolution, CjsResolveOptions, ErrorCode, ErrorKind, FileFormat, MemoryFs,
    ModuleFormat, PathStyle, ResolveError, ResolveOptions, Resolver,
};

const PARENT_FILE: &str = "/app/index.js";

fn resolve(resolver: &Resolver, request: &str) -> Result<CjsResolution, ResolveError> {
    resolver.cjs_resolve(
        request,
        &CjsParent::module(PARENT_FILE),
        &CjsResolveOptions::default(),
    )
}

fn file_of(resolver: &Resolver, request: &str) -> String {
    match resolve(resolver, request) {
        Ok(CjsResolution::File(path)) => path,
        Ok(other) => panic!("expected a file for {request}, got {other:?}"),
        Err(error) => panic!(
            "the request {request} does not resolve: {}",
            error.to_node_string()
        ),
    }
}

fn error_of(resolver: &Resolver, request: &str) -> ResolveError {
    resolve(resolver, request).expect_err("the request does not resolve")
}

fn with_files(files: &[&str]) -> Resolver {
    build_resolver(|fs| {
        for file in files {
            fs.add_file(file, "");
        }
    })
}

fn with_files_stripping_types(files: &[&str]) -> Resolver {
    build_resolver_with(
        |fs| {
            for file in files {
                fs.add_file(file, "");
            }
        },
        |options| options.strip_types = true,
    )
}

#[test]
fn a_file_with_the_exact_name_wins_over_the_extensions() {
    let resolver = with_files(&["/app/a", "/app/a.js"]);
    assert_eq!(file_of(&resolver, "./a"), "/app/a");
}

#[test]
fn extensions_are_tried_in_the_order_js_json_node() {
    let all = with_files(&["/app/a.node", "/app/a.json", "/app/a.js"]);
    assert_eq!(file_of(&all, "./a"), "/app/a.js");
    let without_js = with_files(&["/app/a.node", "/app/a.json"]);
    assert_eq!(file_of(&without_js, "./a"), "/app/a.json");
    let only_addon = with_files(&["/app/a.node"]);
    assert_eq!(file_of(&only_addon, "./a"), "/app/a.node");
}

#[test]
fn an_extension_in_the_request_is_taken_as_written() {
    let resolver = with_files(&["/app/a.js", "/app/a.json"]);
    assert_eq!(file_of(&resolver, "./a.json"), "/app/a.json");
    assert_eq!(file_of(&resolver, "/app/a.js"), "/app/a.js");
}

#[test]
fn typescript_extensions_are_tried_only_when_types_are_stripped() {
    let plain = with_files(&["/app/a.ts"]);
    assert_eq!(
        error_of(&plain, "./a").code,
        ErrorCode::CommonJsModuleNotFound
    );
    let stripping = with_files_stripping_types(&["/app/a.ts"]);
    assert_eq!(file_of(&stripping, "./a"), "/app/a.ts");
}

#[test]
fn typescript_extensions_follow_the_node_extensions_in_the_order_ts_mts_cts() {
    let javascript_first = with_files_stripping_types(&["/app/a.ts", "/app/a.node", "/app/a.js"]);
    assert_eq!(file_of(&javascript_first, "./a"), "/app/a.js");
    let addon_first = with_files_stripping_types(&["/app/a.cts", "/app/a.mts", "/app/a.node"]);
    assert_eq!(file_of(&addon_first, "./a"), "/app/a.node");
    let ts_first = with_files_stripping_types(&["/app/a.cts", "/app/a.mts", "/app/a.ts"]);
    assert_eq!(file_of(&ts_first, "./a"), "/app/a.ts");
    let mts_first = with_files_stripping_types(&["/app/a.cts", "/app/a.mts"]);
    assert_eq!(file_of(&mts_first, "./a"), "/app/a.mts");
    let only_cts = with_files_stripping_types(&["/app/a.cts"]);
    assert_eq!(file_of(&only_cts, "./a"), "/app/a.cts");
}

#[test]
fn a_directory_resolves_to_its_index_file_in_the_order_js_json_node() {
    let all = with_files(&["/app/d/index.node", "/app/d/index.json", "/app/d/index.js"]);
    assert_eq!(file_of(&all, "./d"), "/app/d/index.js");
    let json = with_files(&["/app/d/index.node", "/app/d/index.json"]);
    assert_eq!(file_of(&json, "./d"), "/app/d/index.json");
    let addon = with_files(&["/app/d/index.node"]);
    assert_eq!(file_of(&addon, "./d"), "/app/d/index.node");
}

#[test]
fn a_file_wins_over_a_directory_of_the_same_name() {
    let resolver = with_files(&["/app/lib.js", "/app/lib/index.js"]);
    assert_eq!(file_of(&resolver, "./lib"), "/app/lib.js");
}

#[test]
fn a_directory_without_index_and_main_does_not_resolve() {
    let resolver = build_resolver(|fs| {
        fs.add_directory("/app/empty");
        fs.add_file("/app/empty/readme.txt", "");
    });
    assert_eq!(
        error_of(&resolver, "./empty").code,
        ErrorCode::CommonJsModuleNotFound
    );
}

#[test]
fn the_main_field_names_the_entry_of_a_package_directory() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/m/package.json",
            r#"{"main":"lib/entry.js"}"#,
        );
        fs.add_file("/app/node_modules/m/lib/entry.js", "");
        fs.add_file("/app/node_modules/m/index.js", "");
    });
    assert_eq!(file_of(&resolver, "m"), "/app/node_modules/m/lib/entry.js");
}

#[test]
fn the_main_field_takes_extensions_and_index_files() {
    let without_extension = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/m/package.json",
            r#"{"main":"./lib/entry"}"#,
        );
        fs.add_file("/app/node_modules/m/lib/entry.js", "");
    });
    assert_eq!(
        file_of(&without_extension, "m"),
        "/app/node_modules/m/lib/entry.js"
    );
    let directory = build_resolver(|fs| {
        fs.add_file("/app/node_modules/m/package.json", r#"{"main":"lib"}"#);
        fs.add_file("/app/node_modules/m/lib/index.js", "");
    });
    assert_eq!(file_of(&directory, "m"), "/app/node_modules/m/lib/index.js");
}

#[test]
fn an_empty_main_field_falls_back_to_the_index_file() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/m/package.json", r#"{"main":""}"#);
        fs.add_file("/app/node_modules/m/index.js", "");
    });
    assert_eq!(file_of(&resolver, "m"), "/app/node_modules/m/index.js");
}

#[test]
fn a_package_without_main_resolves_to_its_index_file() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/m/package.json", r#"{"name":"m"}"#);
        fs.add_file("/app/node_modules/m/index.js", "");
    });
    assert_eq!(file_of(&resolver, "m"), "/app/node_modules/m/index.js");
}

#[test]
fn an_invalid_main_field_falls_back_to_index_and_warns_with_dep0128() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/m/package.json",
            r#"{"main":"missing.js"}"#,
        );
        fs.add_file("/app/node_modules/m/index.js", "");
    });
    assert_eq!(file_of(&resolver, "m"), "/app/node_modules/m/index.js");
    let warnings = resolver.take_warnings();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].code, "DEP0128");
    assert_eq!(warnings[0].name, "DeprecationWarning");
    assert_eq!(
        warnings[0].message,
        "Invalid 'main' field in '/app/node_modules/m/package.json' of 'missing.js'. \
         Please either fix that or report it to the module author"
    );
    assert!(resolver.take_warnings().is_empty());
}

#[test]
fn an_invalid_main_field_without_index_is_module_not_found_with_a_hint() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/m/package.json",
            r#"{"main":"missing.js"}"#,
        );
    });
    let error = error_of(&resolver, "m");
    assert_eq!(error.code, ErrorCode::CommonJsModuleNotFound);
    assert_eq!(
        error.message,
        "Cannot find module '/app/node_modules/m/missing.js'. \
         Please verify that the package.json has a valid \"main\" entry"
    );
    assert_eq!(
        error.path.as_deref(),
        Some("/app/node_modules/m/package.json")
    );
    assert_eq!(error.request_path.as_deref(), Some("m"));
}

#[test]
fn a_malformed_package_json_is_an_invalid_package_config() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/broken/package.json", "{");
        fs.add_file("/app/node_modules/broken/index.js", "");
    });
    assert_eq!(
        error_of(&resolver, "broken").code,
        ErrorCode::InvalidPackageConfig
    );
}

#[test]
fn exports_win_over_main_in_a_package_of_node_modules() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/p/package.json",
            r#"{"exports":"./exported.js","main":"main.js"}"#,
        );
        fs.add_file("/app/node_modules/p/exported.js", "");
        fs.add_file("/app/node_modules/p/main.js", "");
    });
    assert_eq!(file_of(&resolver, "p"), "/app/node_modules/p/exported.js");
}

#[test]
fn a_subpath_that_exports_does_not_define_is_not_exported() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/p/package.json",
            r#"{"exports":{".":"./index.js"}}"#,
        );
        fs.add_file("/app/node_modules/p/index.js", "");
        fs.add_file("/app/node_modules/p/other.js", "");
    });
    assert_eq!(file_of(&resolver, "p"), "/app/node_modules/p/index.js");
    assert_eq!(
        error_of(&resolver, "p/other").code,
        ErrorCode::PackagePathNotExported
    );
}

#[test]
fn node_modules_directories_are_searched_from_the_requesting_directory_up() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/src/deep/node_modules/near/index.js", "");
        fs.add_file("/app/node_modules/near/index.js", "");
        fs.add_file("/app/node_modules/far/index.js", "");
        fs.add_file("/node_modules/root/index.js", "");
    });
    let parent = CjsParent::module("/app/src/deep/main.js");
    let options = CjsResolveOptions::default();
    let found = |request: &str| match resolver.cjs_resolve(request, &parent, &options) {
        Ok(CjsResolution::File(path)) => path,
        other => panic!("the request {request} does not resolve to a file: {other:?}"),
    };
    assert_eq!(found("near"), "/app/src/deep/node_modules/near/index.js");
    assert_eq!(found("far"), "/app/node_modules/far/index.js");
    assert_eq!(found("root"), "/node_modules/root/index.js");
}

#[test]
fn node_module_paths_skip_directories_named_node_modules() {
    let resolver = with_files(&[]);
    assert_eq!(
        resolver.node_module_paths("/app/src"),
        vec![
            "/app/src/node_modules".to_string(),
            "/app/node_modules".to_string(),
            "/node_modules".to_string(),
        ]
    );
    assert_eq!(
        resolver.node_module_paths("/app/node_modules/dep"),
        vec![
            "/app/node_modules/dep/node_modules".to_string(),
            "/app/node_modules".to_string(),
            "/node_modules".to_string(),
        ]
    );
}

#[test]
fn packages_with_a_scope_and_their_subpaths_resolve() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/@scope/pkg/index.js", "");
        fs.add_file("/app/node_modules/@scope/pkg/lib/util.js", "");
        fs.add_file("/app/node_modules/plain/lib/util.js", "");
    });
    assert_eq!(
        file_of(&resolver, "@scope/pkg"),
        "/app/node_modules/@scope/pkg/index.js"
    );
    assert_eq!(
        file_of(&resolver, "@scope/pkg/lib/util"),
        "/app/node_modules/@scope/pkg/lib/util.js"
    );
    assert_eq!(
        file_of(&resolver, "plain/lib/util.js"),
        "/app/node_modules/plain/lib/util.js"
    );
}

#[test]
fn a_built_in_module_wins_over_a_package_of_the_same_name() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/fs/index.js", "");
    });
    assert_eq!(
        resolve(&resolver, "fs").expect("fs resolves"),
        CjsResolution::Builtin("fs".to_string())
    );
    assert_eq!(
        resolve(&resolver, "node:fs").expect("node:fs resolves"),
        CjsResolution::Builtin("fs".to_string())
    );
    assert_eq!(
        resolve(&resolver, "path").expect("path resolves"),
        CjsResolution::Builtin("path".to_string())
    );
}

#[test]
fn an_unknown_module_with_the_node_prefix_is_an_unknown_built_in() {
    let resolver = with_files(&[]);
    let error = error_of(&resolver, "node:nope");
    assert_eq!(error.code, ErrorCode::UnknownBuiltinModule);
    assert_eq!(error.kind, ErrorKind::Error);
    assert_eq!(error.message, "No such built-in module: node:nope");
}

#[test]
fn require_resolve_looks_for_a_file_after_an_unknown_node_prefix() {
    let resolver = with_files(&[]);
    let options = CjsResolveOptions {
        for_require_resolve: true,
        ..CjsResolveOptions::default()
    };
    let error = resolver
        .cjs_resolve("node:nope", &CjsParent::module(PARENT_FILE), &options)
        .expect_err("the request does not resolve");
    assert_eq!(error.code, ErrorCode::CommonJsModuleNotFound);
    assert_eq!(
        error.message,
        "Cannot find module 'node:nope'\nRequire stack:\n- /app/index.js"
    );
}

#[test]
fn module_not_found_lists_the_require_stack() {
    let resolver = with_files(&[]);
    let parent = CjsParent {
        require_stack: vec!["/app/a.js".to_string(), "/app/main.js".to_string()],
        ..CjsParent::module("/app/a.js")
    };
    let error = resolver
        .cjs_resolve("./nope", &parent, &CjsResolveOptions::default())
        .expect_err("the request does not resolve");
    assert_eq!(error.code, ErrorCode::CommonJsModuleNotFound);
    assert_eq!(error.code.as_str(), "MODULE_NOT_FOUND");
    assert_eq!(error.kind, ErrorKind::Error);
    assert_eq!(
        error.message,
        "Cannot find module './nope'\nRequire stack:\n- /app/a.js\n- /app/main.js"
    );
    assert_eq!(
        error.require_stack,
        vec!["/app/a.js".to_string(), "/app/main.js".to_string()]
    );
    assert_eq!(
        error.to_node_string(),
        "Error: Cannot find module './nope'\nRequire stack:\n- /app/a.js\n- /app/main.js"
    );
}

#[test]
fn module_not_found_without_a_parent_has_no_require_stack() {
    let resolver = with_files(&[]);
    let error = resolver
        .cjs_resolve_main("./missing.js")
        .expect_err("the entry point does not exist");
    assert_eq!(error.code, ErrorCode::CommonJsModuleNotFound);
    assert_eq!(error.message, "Cannot find module './missing.js'");
    assert!(error.require_stack.is_empty());
}

#[test]
fn the_main_entry_point_is_resolved_from_the_working_directory() {
    let resolver = with_files(&["/app/main.js", "/app/tool/cli.js"]);
    assert_eq!(
        resolver
            .cjs_resolve_main("./main.js")
            .expect("main resolves"),
        CjsResolution::File("/app/main.js".to_string())
    );
    assert_eq!(
        resolver.cjs_resolve_main("./main").expect("main resolves"),
        CjsResolution::File("/app/main.js".to_string())
    );
    assert_eq!(
        resolver
            .cjs_resolve_main("tool/cli.js")
            .map_err(|error| error.code),
        Err(ErrorCode::CommonJsModuleNotFound)
    );
}

#[test]
fn global_paths_list_node_path_the_home_folders_and_the_prefix() {
    let resolver = build_resolver_with(
        |_| {},
        |options| {
            options.node_path = vec!["/shared".to_string(), "relative".to_string()];
            options.home_dir = Some("/home/user".to_string());
            options.exec_path = Some("/opt/node/bin/node".to_string());
        },
    );
    assert_eq!(
        resolver.global_paths(),
        [
            "/shared",
            "/app/relative",
            "/home/user/.node_modules",
            "/home/user/.node_libraries",
            "/opt/node/lib/node",
        ]
    );
}

#[test]
fn global_paths_are_empty_without_sources_and_when_disabled() {
    let bare = build_resolver(|_| {});
    assert!(bare.global_paths().is_empty());
    let disabled = build_resolver_with(
        |_| {},
        |options| {
            options.node_path = vec!["/shared".to_string()];
            options.home_dir = Some("/home/user".to_string());
            options.no_global_search_paths = true;
        },
    );
    assert!(disabled.global_paths().is_empty());
}

#[test]
fn global_paths_of_windows_use_the_prefix_of_the_executable_directory() {
    let resolver = build_windows_resolver(
        |_| {},
        |options| {
            options.node_path = vec!["D:\\shared".to_string()];
            options.home_dir = Some("C:\\Users\\user".to_string());
            options.exec_path = Some("C:\\node\\node.exe".to_string());
        },
    );
    assert_eq!(
        resolver.global_paths(),
        [
            "D:\\shared",
            "C:\\Users\\user\\.node_modules",
            "C:\\Users\\user\\.node_libraries",
            "C:\\node\\lib\\node",
        ]
    );
}

#[test]
fn the_environment_supplies_node_path_and_the_home_directory() {
    let posix = ResolveOptions::new(PathStyle::POSIX, "/app").with_environment(|key| match key {
        "HOME" => Some("/home/user".to_string()),
        "NODE_PATH" => Some("/a:/b".to_string()),
        _ => None,
    });
    assert_eq!(posix.home_dir.as_deref(), Some("/home/user"));
    assert_eq!(posix.node_path, ["/a", "/b"]);
    let windows =
        ResolveOptions::new(PathStyle::WINDOWS, "C:\\app").with_environment(|key| match key {
            "USERPROFILE" => Some("C:\\Users\\user".to_string()),
            "NODE_PATH" => Some("C:\\a;C:\\b".to_string()),
            _ => None,
        });
    assert_eq!(windows.home_dir.as_deref(), Some("C:\\Users\\user"));
    assert_eq!(windows.node_path, ["C:\\a", "C:\\b"]);
    let empty = ResolveOptions::new(PathStyle::POSIX, "/app").with_environment(|key| match key {
        "HOME" => Some(String::new()),
        _ => None,
    });
    assert_eq!(empty.home_dir, None);
    assert!(empty.node_path.is_empty());
}

#[test]
fn a_bare_request_is_searched_in_node_path_and_the_home_folders() {
    let resolver = build_resolver_with(
        |fs| {
            fs.add_file("/shared/from_node_path/index.js", "");
            fs.add_file("/home/user/.node_modules/from_home/index.js", "");
            fs.add_file("/home/user/.node_libraries/from_libraries/index.js", "");
            fs.add_file("/opt/node/lib/node/from_prefix/index.js", "");
        },
        |options| {
            options.node_path = vec!["/shared".to_string()];
            options.home_dir = Some("/home/user".to_string());
            options.exec_path = Some("/opt/node/bin/node".to_string());
        },
    );
    assert_eq!(
        file_of(&resolver, "from_node_path"),
        "/shared/from_node_path/index.js"
    );
    assert_eq!(
        file_of(&resolver, "from_home"),
        "/home/user/.node_modules/from_home/index.js"
    );
    assert_eq!(
        file_of(&resolver, "from_libraries"),
        "/home/user/.node_libraries/from_libraries/index.js"
    );
    assert_eq!(
        file_of(&resolver, "from_prefix"),
        "/opt/node/lib/node/from_prefix/index.js"
    );
}

#[test]
fn node_modules_win_over_the_global_folders() {
    let resolver = build_resolver_with(
        |fs| {
            fs.add_file("/app/node_modules/dup/index.js", "");
            fs.add_file("/shared/dup/index.js", "");
        },
        |options| options.node_path = vec!["/shared".to_string()],
    );
    assert_eq!(file_of(&resolver, "dup"), "/app/node_modules/dup/index.js");
}

#[test]
fn the_global_folders_do_not_serve_relative_requests_and_can_be_disabled() {
    let resolver = build_resolver_with(
        |fs| {
            fs.add_file("/shared/dup/index.js", "");
        },
        |options| {
            options.node_path = vec!["/shared".to_string()];
            options.no_global_search_paths = true;
        },
    );
    assert_eq!(
        error_of(&resolver, "dup").code,
        ErrorCode::CommonJsModuleNotFound
    );
    assert_eq!(
        error_of(&resolver, "./dup").code,
        ErrorCode::CommonJsModuleNotFound
    );
}

#[test]
fn the_paths_option_replaces_the_default_lookup_of_a_bare_request() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/dep/index.js", "");
        fs.add_file("/other/node_modules/dep/index.js", "");
        fs.add_file("/app/node_modules/only_default/index.js", "");
    });
    let options = CjsResolveOptions {
        paths: Some(vec!["/other".to_string()]),
        ..CjsResolveOptions::default()
    };
    let parent = CjsParent::module(PARENT_FILE);
    assert_eq!(
        resolver
            .cjs_resolve("dep", &parent, &options)
            .expect("dep resolves"),
        CjsResolution::File("/other/node_modules/dep/index.js".to_string())
    );
    assert_eq!(
        resolver
            .cjs_resolve("only_default", &parent, &options)
            .map_err(|error| error.code),
        Err(ErrorCode::CommonJsModuleNotFound)
    );
}

#[test]
fn the_paths_option_serves_a_relative_request_from_each_listed_directory() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/x.js", "");
        fs.add_file("/other/x.js", "");
        fs.add_file("/third/y.js", "");
    });
    let options = CjsResolveOptions {
        paths: Some(vec!["/other".to_string(), "/third".to_string()]),
        ..CjsResolveOptions::default()
    };
    let parent = CjsParent::module(PARENT_FILE);
    assert_eq!(
        resolver
            .cjs_resolve("./x", &parent, &options)
            .expect("x resolves"),
        CjsResolution::File("/other/x.js".to_string())
    );
    assert_eq!(
        resolver
            .cjs_resolve("./y", &parent, &options)
            .expect("y resolves"),
        CjsResolution::File("/third/y.js".to_string())
    );
}

#[test]
fn the_module_paths_of_the_parent_replace_the_default_node_modules_walk() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/dep/index.js", "");
        fs.add_file("/custom/node_modules/dep/index.js", "");
    });
    let parent = CjsParent {
        paths: Some(vec!["/custom/node_modules".to_string()]),
        ..CjsParent::module(PARENT_FILE)
    };
    assert_eq!(
        resolver
            .cjs_resolve("dep", &parent, &CjsResolveOptions::default())
            .expect("dep resolves"),
        CjsResolution::File("/custom/node_modules/dep/index.js".to_string())
    );
}

#[test]
fn a_parent_directory_with_a_trailing_separator_serves_relative_requests() {
    let resolver = with_files(&["/app/x.js"]);
    let parent = CjsParent {
        filename: Some("/app/".to_string()),
        paths: None,
        require_stack: Vec::new(),
    };
    assert_eq!(
        resolver
            .cjs_resolve("./x", &parent, &CjsResolveOptions::default())
            .expect("x resolves"),
        CjsResolution::File("/app/x.js".to_string())
    );
}

#[test]
fn symbolic_links_resolve_to_real_paths_by_default() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/real.js", "");
        fs.add_symlink("/app/link.js", "/app/real.js");
        fs.add_file("/packages/dep/index.js", "");
        fs.add_symlink("/app/node_modules/dep", "/packages/dep");
    });
    assert_eq!(file_of(&resolver, "./link"), "/app/real.js");
    assert_eq!(file_of(&resolver, "./link.js"), "/app/real.js");
    assert_eq!(file_of(&resolver, "dep"), "/packages/dep/index.js");
}

#[test]
fn preserve_symlinks_keeps_the_path_of_the_link() {
    let resolver = build_resolver_with(
        |fs| {
            fs.add_file("/app/real.js", "");
            fs.add_symlink("/app/link.js", "/app/real.js");
            fs.add_file("/packages/dep/index.js", "");
            fs.add_symlink("/app/node_modules/dep", "/packages/dep");
        },
        |options| options.preserve_symlinks = true,
    );
    assert_eq!(file_of(&resolver, "./link"), "/app/link.js");
    assert_eq!(file_of(&resolver, "dep"), "/app/node_modules/dep/index.js");
}

#[test]
fn preserve_symlinks_main_applies_only_to_the_main_entry_point() {
    let build = |fs: &mut MemoryFs| {
        fs.add_file("/app/real.js", "");
        fs.add_symlink("/app/link.js", "/app/real.js");
    };
    let main_preserved =
        build_resolver_with(build, |options| options.preserve_symlinks_main = true);
    assert_eq!(
        main_preserved
            .cjs_resolve_main("./link.js")
            .expect("main resolves"),
        CjsResolution::File("/app/link.js".to_string())
    );
    assert_eq!(file_of(&main_preserved, "./link.js"), "/app/real.js");
    let only_modules = build_resolver_with(build, |options| options.preserve_symlinks = true);
    assert_eq!(
        only_modules
            .cjs_resolve_main("./link.js")
            .expect("main resolves"),
        CjsResolution::File("/app/real.js".to_string())
    );
}

#[test]
fn a_request_with_a_trailing_slash_names_a_directory() {
    let resolver = with_files(&["/app/lib.js", "/app/lib/index.js"]);
    assert_eq!(file_of(&resolver, "./lib/"), "/app/lib/index.js");
    assert_eq!(file_of(&resolver, "./lib"), "/app/lib.js");
    let only_file = with_files(&["/app/a.js"]);
    assert_eq!(
        error_of(&only_file, "./a/").code,
        ErrorCode::CommonJsModuleNotFound
    );
}

#[test]
fn dot_and_dot_dot_name_the_directory_of_the_parent_and_its_parent() {
    let resolver = with_files(&["/app/index.js", "/app/sub/index.js", "/app/sub/x.js"]);
    let parent = CjsParent::module("/app/sub/x.js");
    let options = CjsResolveOptions::default();
    assert_eq!(
        resolver
            .cjs_resolve(".", &parent, &options)
            .expect(". resolves"),
        CjsResolution::File("/app/sub/index.js".to_string())
    );
    assert_eq!(
        resolver
            .cjs_resolve("..", &parent, &options)
            .expect(".. resolves"),
        CjsResolution::File("/app/index.js".to_string())
    );
    assert_eq!(
        resolver
            .cjs_resolve("../sub/", &parent, &options)
            .expect("../sub/ resolves"),
        CjsResolution::File("/app/sub/index.js".to_string())
    );
    assert_eq!(
        resolver
            .cjs_resolve("../index", &parent, &options)
            .expect("../index resolves"),
        CjsResolution::File("/app/index.js".to_string())
    );
}

#[test]
fn an_absolute_request_is_not_searched_in_node_modules() {
    let resolver = with_files(&["/lib/abs.js", "/app/node_modules/lib/abs.js"]);
    assert_eq!(file_of(&resolver, "/lib/abs"), "/lib/abs.js");
    assert_eq!(
        error_of(&resolver, "/missing/abs").code,
        ErrorCode::CommonJsModuleNotFound
    );
}

#[test]
fn windows_requests_with_backslashes_are_relative() {
    let resolver = build_windows_resolver(
        |fs| {
            fs.add_file("C:\\app\\lib\\x.js", "");
            fs.add_file("C:\\app\\y.js", "");
        },
        |_| {},
    );
    let options = CjsResolveOptions::default();
    let from_app = CjsParent::module("C:\\app\\main.js");
    assert_eq!(
        resolver
            .cjs_resolve(".\\lib\\x", &from_app, &options)
            .expect(".\\lib\\x resolves"),
        CjsResolution::File("C:\\app\\lib\\x.js".to_string())
    );
    assert_eq!(
        resolver
            .cjs_resolve("./lib/x", &from_app, &options)
            .expect("./lib/x resolves"),
        CjsResolution::File("C:\\app\\lib\\x.js".to_string())
    );
    let from_lib = CjsParent::module("C:\\app\\lib\\x.js");
    assert_eq!(
        resolver
            .cjs_resolve("..\\y", &from_lib, &options)
            .expect("..\\y resolves"),
        CjsResolution::File("C:\\app\\y.js".to_string())
    );
}

#[test]
fn windows_node_modules_are_searched_up_to_the_drive_root() {
    let resolver = build_windows_resolver(
        |fs| {
            fs.add_file("C:\\node_modules\\top\\index.js", "");
        },
        |_| {},
    );
    assert_eq!(
        resolver.node_module_paths("C:\\app\\src"),
        vec![
            "C:\\app\\src\\node_modules".to_string(),
            "C:\\app\\node_modules".to_string(),
            "C:\\node_modules".to_string(),
        ]
    );
    assert_eq!(
        resolver
            .cjs_resolve(
                "top",
                &CjsParent::module("C:\\app\\src\\main.js"),
                &CjsResolveOptions::default()
            )
            .expect("top resolves"),
        CjsResolution::File("C:\\node_modules\\top\\index.js".to_string())
    );
}

fn format_of(resolver: &Resolver, path: &str) -> FileFormat {
    resolver
        .cjs_file_format(path)
        .expect("the format is determined")
}

#[test]
fn the_extension_fixes_the_format_of_cjs_mjs_json_and_node_files() {
    let resolver = with_files(&[]);
    assert_eq!(
        format_of(&resolver, "/app/a.cjs"),
        FileFormat::Known(ModuleFormat::CommonJs)
    );
    assert_eq!(
        format_of(&resolver, "/app/a.mjs"),
        FileFormat::Known(ModuleFormat::Module)
    );
    assert_eq!(
        format_of(&resolver, "/app/a.json"),
        FileFormat::Known(ModuleFormat::Json)
    );
    assert_eq!(
        format_of(&resolver, "/app/a.node"),
        FileFormat::Known(ModuleFormat::Addon)
    );
}

#[test]
fn the_package_type_decides_the_format_of_js_files_and_of_files_without_extension() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/esm/package.json", r#"{"type":"module"}"#);
        fs.add_file("/app/cjs/package.json", r#"{"type":"commonjs"}"#);
        fs.add_file("/app/cjs/nested/package.json", r#"{"type":"module"}"#);
        fs.add_file("/app/untyped/package.json", r#"{"name":"untyped"}"#);
    });
    assert_eq!(
        format_of(&resolver, "/app/esm/a.js"),
        FileFormat::Known(ModuleFormat::Module)
    );
    assert_eq!(
        format_of(&resolver, "/app/esm/bin/tool"),
        FileFormat::Known(ModuleFormat::Module)
    );
    assert_eq!(
        format_of(&resolver, "/app/cjs/a.js"),
        FileFormat::Known(ModuleFormat::CommonJs)
    );
    assert_eq!(
        format_of(&resolver, "/app/cjs/bin/tool"),
        FileFormat::Known(ModuleFormat::CommonJs)
    );
    assert_eq!(
        format_of(&resolver, "/app/cjs/nested/a.js"),
        FileFormat::Known(ModuleFormat::Module)
    );
    assert_eq!(
        format_of(&resolver, "/app/untyped/a.js"),
        FileFormat::NeedsDetection
    );
    assert_eq!(
        format_of(&resolver, "/app/untyped/bin/tool"),
        FileFormat::NeedsDetection
    );
    assert_eq!(
        format_of(&resolver, "/outside/a.js"),
        FileFormat::NeedsDetection
    );
}

#[test]
fn the_explicit_extensions_ignore_the_package_type() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/esm/package.json", r#"{"type":"module"}"#);
        fs.add_file("/app/cjs/package.json", r#"{"type":"commonjs"}"#);
    });
    assert_eq!(
        format_of(&resolver, "/app/esm/a.cjs"),
        FileFormat::Known(ModuleFormat::CommonJs)
    );
    assert_eq!(
        format_of(&resolver, "/app/cjs/a.mjs"),
        FileFormat::Known(ModuleFormat::Module)
    );
}

#[test]
fn an_unrecognized_extension_asks_for_detection() {
    let resolver = with_files(&[]);
    assert_eq!(
        format_of(&resolver, "/app/a.txt"),
        FileFormat::NeedsDetection
    );
    assert_eq!(
        format_of(&resolver, "/app/a.ts"),
        FileFormat::NeedsDetection
    );
}

#[test]
fn typescript_files_have_typescript_formats_when_types_are_stripped() {
    let resolver = build_resolver_with(
        |fs| {
            fs.add_file("/app/esm/package.json", r#"{"type":"module"}"#);
            fs.add_file("/app/cjs/package.json", r#"{"type":"commonjs"}"#);
        },
        |options| options.strip_types = true,
    );
    assert_eq!(
        format_of(&resolver, "/app/a.mts"),
        FileFormat::Known(ModuleFormat::ModuleTypeScript)
    );
    assert_eq!(
        format_of(&resolver, "/app/a.cts"),
        FileFormat::Known(ModuleFormat::CommonJsTypeScript)
    );
    assert_eq!(
        format_of(&resolver, "/app/esm/a.ts"),
        FileFormat::Known(ModuleFormat::ModuleTypeScript)
    );
    assert_eq!(
        format_of(&resolver, "/app/cjs/a.ts"),
        FileFormat::Known(ModuleFormat::CommonJsTypeScript)
    );
    assert_eq!(
        format_of(&resolver, "/app/untyped/a.ts"),
        FileFormat::NeedsDetection
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
