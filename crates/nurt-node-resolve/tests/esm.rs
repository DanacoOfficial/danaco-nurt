// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/tests/esm.rs
// Responsibility:   Tests of the ES module resolution: specifiers, formats, errors, symbolic links, Windows paths.
// Dependencies:     nurt_node_resolve
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `ESM_RESOLVE` on an in-memory file system. The cases follow
//! `test/es-module` of the Node.js repository: relative and absolute
//! specifiers, the format of a file, directory imports, missing modules with
//! the CommonJS hint, built-in modules, data URLs, encoded separators,
//! symbolic links and the Windows conventions.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

mod common;

use common::{build_resolver, build_resolver_with, build_windows_resolver, esm_error, esm_url};
use nurt_node_resolve::{ErrorCode, FileFormat, ModuleFormat};
use url::Url;

const PARENT: &str = "file:///app/index.mjs";

fn format_of(resolver: &nurt_node_resolve::Resolver, specifier: &str) -> FileFormat {
    resolver
        .esm_resolve(specifier, Some(PARENT))
        .expect("the specifier resolves")
        .format
}

#[test]
fn relative_specifiers_resolve_against_the_parent() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/index.mjs", "");
        fs.add_file("/app/lib/x.mjs", "");
        fs.add_file("/app/a b.mjs", "");
    });
    assert_eq!(
        esm_url(&resolver, "./lib/x.mjs", PARENT),
        "file:///app/lib/x.mjs"
    );
    assert_eq!(
        esm_url(&resolver, "../app/lib/x.mjs", PARENT),
        "file:///app/lib/x.mjs"
    );
    assert_eq!(
        esm_url(&resolver, "/app/lib/x.mjs", PARENT),
        "file:///app/lib/x.mjs"
    );
    assert_eq!(
        esm_url(&resolver, "file:///app/lib/x.mjs", PARENT),
        "file:///app/lib/x.mjs"
    );
    assert_eq!(
        esm_url(&resolver, "./a b.mjs", PARENT),
        "file:///app/a%20b.mjs"
    );
    assert_eq!(
        esm_url(&resolver, "./x.mjs", "file:///app/lib/y.mjs"),
        "file:///app/lib/x.mjs"
    );
}

#[test]
fn query_and_fragment_are_kept() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/lib/x.mjs", "");
    });
    assert_eq!(
        esm_url(&resolver, "./lib/x.mjs?v=1#frag", PARENT),
        "file:///app/lib/x.mjs?v=1#frag"
    );
    assert_eq!(
        esm_url(&resolver, "file:///app/lib/x.mjs?v=2", PARENT),
        "file:///app/lib/x.mjs?v=2"
    );
}

#[test]
fn the_main_entry_resolves_against_the_working_directory() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/main.mjs", "");
    });
    let resolution = resolver
        .esm_resolve("./main.mjs", None)
        .expect("the main entry resolves");
    assert_eq!(resolution.url.as_str(), "file:///app/main.mjs");
    assert_eq!(resolution.format, FileFormat::Known(ModuleFormat::Module));
}

#[test]
fn formats_follow_the_extension_and_the_package_type() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/a.mjs", "");
        fs.add_file("/app/b.cjs", "");
        fs.add_file("/app/c.json", "{}");
        fs.add_file("/app/d.wasm", "");
        fs.add_file("/app/e.js", "");
        fs.add_file("/app/typed/package.json", r#"{"type":"module"}"#);
        fs.add_file("/app/typed/f.js", "");
        fs.add_file("/app/typed/noext", "");
        fs.add_file(
            "/app/typed/bin",
            [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00],
        );
        fs.add_file("/app/commonjs/package.json", r#"{"type":"commonjs"}"#);
        fs.add_file("/app/commonjs/g.js", "");
        fs.add_file("/app/commonjs/noext", "");
        fs.add_file("/app/untyped/package.json", "{}");
        fs.add_file("/app/untyped/h.js", "");
        fs.add_file("/app/untyped/noext", "");
        fs.add_file("/app/i.txt", "");
        fs.add_file("/app/j.node", "");
    });
    let known = |format| FileFormat::Known(format);
    assert_eq!(format_of(&resolver, "./a.mjs"), known(ModuleFormat::Module));
    assert_eq!(
        format_of(&resolver, "./b.cjs"),
        known(ModuleFormat::CommonJs)
    );
    assert_eq!(format_of(&resolver, "./c.json"), known(ModuleFormat::Json));
    assert_eq!(format_of(&resolver, "./d.wasm"), known(ModuleFormat::Wasm));
    assert_eq!(
        format_of(&resolver, "./typed/f.js"),
        known(ModuleFormat::Module)
    );
    assert_eq!(
        format_of(&resolver, "./typed/noext"),
        known(ModuleFormat::Module)
    );
    assert_eq!(
        format_of(&resolver, "./typed/bin"),
        known(ModuleFormat::Wasm)
    );
    assert_eq!(
        format_of(&resolver, "./commonjs/g.js"),
        known(ModuleFormat::CommonJs)
    );
    assert_eq!(
        format_of(&resolver, "./commonjs/noext"),
        known(ModuleFormat::CommonJs)
    );
    assert_eq!(format_of(&resolver, "./i.txt"), FileFormat::Unknown);
    assert_eq!(format_of(&resolver, "./j.node"), FileFormat::Unknown);
}

#[test]
fn files_without_a_package_type_ask_for_syntax_detection() {
    let setup = |fs: &mut nurt_node_resolve::MemoryFs| {
        fs.add_file("/app/e.js", "");
        fs.add_file("/app/untyped/package.json", "{}");
        fs.add_file("/app/untyped/h.js", "");
        fs.add_file("/app/untyped/noext", "");
    };
    let resolver = build_resolver(setup);
    assert_eq!(format_of(&resolver, "./e.js"), FileFormat::NeedsDetection);
    assert_eq!(
        format_of(&resolver, "./untyped/h.js"),
        FileFormat::NeedsDetection
    );
    assert_eq!(
        format_of(&resolver, "./untyped/noext"),
        FileFormat::NeedsDetection
    );

    let without_detection = build_resolver_with(setup, |options| options.detect_module = false);
    assert_eq!(
        format_of(&without_detection, "./e.js"),
        FileFormat::Known(ModuleFormat::CommonJs)
    );
    assert_eq!(
        format_of(&without_detection, "./untyped/noext"),
        FileFormat::NeedsDetection
    );
}

#[test]
fn typescript_and_addon_formats_depend_on_options() {
    let setup = |fs: &mut nurt_node_resolve::MemoryFs| {
        fs.add_file("/app/k.mts", "");
        fs.add_file("/app/l.cts", "");
        fs.add_file("/app/typed/package.json", r#"{"type":"module"}"#);
        fs.add_file("/app/typed/m.ts", "");
        fs.add_file("/app/untyped/package.json", "{}");
        fs.add_file("/app/untyped/n.ts", "");
        fs.add_file("/app/j.node", "");
    };
    let plain = build_resolver(setup);
    assert_eq!(format_of(&plain, "./k.mts"), FileFormat::Unknown);
    assert_eq!(format_of(&plain, "./j.node"), FileFormat::Unknown);

    let tuned = build_resolver_with(setup, |options| {
        options.strip_types = true;
        options.addon_modules = true;
    });
    assert_eq!(
        format_of(&tuned, "./k.mts"),
        FileFormat::Known(ModuleFormat::ModuleTypeScript)
    );
    assert_eq!(
        format_of(&tuned, "./l.cts"),
        FileFormat::Known(ModuleFormat::CommonJsTypeScript)
    );
    assert_eq!(
        format_of(&tuned, "./typed/m.ts"),
        FileFormat::Known(ModuleFormat::ModuleTypeScript)
    );
    assert_eq!(
        format_of(&tuned, "./untyped/n.ts"),
        FileFormat::NeedsDetection
    );
    assert_eq!(
        format_of(&tuned, "./j.node"),
        FileFormat::Known(ModuleFormat::Addon)
    );
}

#[test]
fn an_unknown_extension_fails_at_load_time() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/i.txt", "");
    });
    let url = Url::parse("file:///app/i.txt").expect("a valid URL");
    assert_eq!(
        resolver.file_format(&url, true).expect("no error"),
        FileFormat::Unknown
    );
    let error = resolver
        .file_format(&url, false)
        .expect_err("the extension has no format");
    assert_eq!(error.code, ErrorCode::UnknownFileExtension);
    assert_eq!(
        error.message,
        "Unknown file extension \".txt\" for /app/i.txt"
    );
}

#[test]
fn a_missing_module_reports_the_url_and_the_commonjs_hint() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/lib/util.js", "");
    });
    let error = esm_error(&resolver, "./lib/util", PARENT);
    assert_eq!(error.code, ErrorCode::ModuleNotFound);
    assert_eq!(
        error.message,
        "Cannot find module '/app/lib/util' imported from /app/index.mjs\nDid you mean to import \"./lib/util.js\"?"
    );
    assert_eq!(error.url.as_deref(), Some("file:///app/lib/util"));

    let plain = esm_error(&resolver, "./lib/other.mjs", PARENT);
    assert_eq!(
        plain.message,
        "Cannot find module '/app/lib/other.mjs' imported from /app/index.mjs"
    );
}

#[test]
fn a_missing_package_is_reported_by_name() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/index.mjs", "");
    });
    let error = esm_error(&resolver, "nope", PARENT);
    assert_eq!(error.code, ErrorCode::ModuleNotFound);
    assert_eq!(
        error.message,
        "Cannot find package 'nope' imported from /app/index.mjs"
    );
    assert_eq!(
        error.to_node_string(),
        "Error [ERR_MODULE_NOT_FOUND]: Cannot find package 'nope' imported from /app/index.mjs"
    );
}

#[test]
fn a_directory_is_not_a_module() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/dir/readme.txt", "");
    });
    let error = esm_error(&resolver, "./dir", PARENT);
    assert_eq!(error.code, ErrorCode::UnsupportedDirImport);
    assert_eq!(
        error.message,
        "Directory import '/app/dir' is not supported resolving ES modules imported from /app/index.mjs"
    );
    assert_eq!(error.url.as_deref(), Some("file:///app/dir"));
    let slash = esm_error(&resolver, "./dir/", PARENT);
    assert_eq!(slash.code, ErrorCode::UnsupportedDirImport);
    assert_eq!(
        slash.message,
        "Directory import '/app/dir/' is not supported resolving ES modules imported from /app/index.mjs"
    );
}

#[test]
fn encoded_separators_are_rejected() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/a/b.mjs", "");
    });
    let error = esm_error(&resolver, "./a%2Fb.mjs", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidModuleSpecifier);
    assert_eq!(
        error.message,
        "Invalid module \"/app/a%2Fb.mjs\" must not include encoded \"/\" or \"\\\" characters imported from /app/index.mjs"
    );
    assert_eq!(
        esm_error(&resolver, "./a%5Cb.mjs", PARENT).code,
        ErrorCode::InvalidModuleSpecifier
    );
}

#[test]
fn built_in_modules_resolve_to_node_urls() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/index.mjs", "");
    });
    for (specifier, expected) in [
        ("fs", "node:fs"),
        ("fs/promises", "node:fs/promises"),
        ("node:fs", "node:fs"),
        ("node:test", "node:test"),
        ("node:sqlite", "node:sqlite"),
        ("node:sea", "node:sea"),
    ] {
        let resolution = resolver
            .esm_resolve(specifier, Some(PARENT))
            .expect("a built-in module resolves");
        assert_eq!(resolution.url.as_str(), expected, "{specifier}");
        assert_eq!(
            resolution.format,
            FileFormat::Known(ModuleFormat::Builtin),
            "{specifier}"
        );
    }
}

#[test]
fn prefix_only_modules_need_the_prefix() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/index.mjs", "");
    });
    for specifier in ["test", "sqlite", "sea", "test/reporters"] {
        let error = esm_error(&resolver, specifier, PARENT);
        assert_eq!(error.code, ErrorCode::ModuleNotFound, "{specifier}");
    }
    let tuned = build_resolver_with(
        |fs| {
            fs.add_file("/app/index.mjs", "");
        },
        |options| {
            options
                .disabled_options
                .push("--experimental-sqlite".to_string())
        },
    );
    let url = Url::parse("node:sqlite").expect("a valid URL");
    let error = tuned
        .check_load_url(&url, &[])
        .expect_err("node:sqlite is disabled");
    assert_eq!(error.code, ErrorCode::UnknownBuiltinModule);
}

#[test]
fn load_checks_reject_unknown_built_ins_and_schemes() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/index.mjs", "");
    });
    let builtin = Url::parse("node:nope").expect("a valid URL");
    assert_eq!(
        resolver
            .esm_resolve("node:nope", Some(PARENT))
            .expect("resolution does not check")
            .url,
        builtin
    );
    let error = resolver
        .check_load_url(&builtin, &[])
        .expect_err("no such module");
    assert_eq!(error.code, ErrorCode::UnknownBuiltinModule);
    assert_eq!(error.message, "No such built-in module: node:nope");

    let remote = resolver
        .esm_resolve("https://example.com/x.mjs", Some(PARENT))
        .expect("a remote URL is returned as is");
    assert_eq!(remote.url.as_str(), "https://example.com/x.mjs");
    let rejected = resolver
        .check_load_url(&remote.url, &[])
        .expect_err("the scheme is not supported");
    assert_eq!(rejected.code, ErrorCode::UnsupportedEsmUrlScheme);
    assert_eq!(
        rejected.message,
        "Only URLs with a scheme in: file, data, and node are supported by the default ESM loader. Received protocol 'https:'"
    );
    assert!(
        resolver
            .check_load_url(&remote.url, &["http", "https"])
            .is_ok()
    );
}

#[test]
fn data_urls_resolve_to_themselves() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/index.mjs", "");
    });
    let module = resolver
        .esm_resolve("data:text/javascript,export default 1", Some(PARENT))
        .expect("a data URL resolves");
    assert_eq!(module.format, FileFormat::Known(ModuleFormat::Module));
    let json = resolver
        .esm_resolve("data:application/json,{}", Some(PARENT))
        .expect("a data URL resolves");
    assert_eq!(json.format, FileFormat::Known(ModuleFormat::Json));
    let unknown = resolver
        .esm_resolve("data:text/plain,hello", Some(PARENT))
        .expect("a data URL resolves");
    assert_eq!(unknown.format, FileFormat::Unknown);
}

#[test]
fn main_field_extensions_and_index_files() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/exact/package.json",
            r#"{"main":"lib/entry.js"}"#,
        );
        fs.add_file("/app/node_modules/exact/lib/entry.js", "");
        fs.add_file(
            "/app/node_modules/noext/package.json",
            r#"{"main":"lib/entry"}"#,
        );
        fs.add_file("/app/node_modules/noext/lib/entry.js", "");
        fs.add_file(
            "/app/node_modules/indexed/package.json",
            r#"{"main":"lib"}"#,
        );
        fs.add_file("/app/node_modules/indexed/lib/index.js", "");
        fs.add_file("/app/node_modules/plain/index.js", "");
        fs.add_file("/app/node_modules/jsonmain/index.json", "{}");
        fs.add_file(
            "/app/node_modules/stale/package.json",
            r#"{"main":"missing.js"}"#,
        );
        fs.add_file("/app/node_modules/stale/index.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "exact", PARENT),
        "file:///app/node_modules/exact/lib/entry.js"
    );
    assert_eq!(
        esm_url(&resolver, "noext", PARENT),
        "file:///app/node_modules/noext/lib/entry.js"
    );
    assert_eq!(
        esm_url(&resolver, "indexed", PARENT),
        "file:///app/node_modules/indexed/lib/index.js"
    );
    assert_eq!(
        esm_url(&resolver, "plain", PARENT),
        "file:///app/node_modules/plain/index.js"
    );
    assert_eq!(
        esm_url(&resolver, "jsonmain", PARENT),
        "file:///app/node_modules/jsonmain/index.json"
    );
    assert_eq!(
        esm_url(&resolver, "stale", PARENT),
        "file:///app/node_modules/stale/index.js"
    );
}

#[test]
fn a_bare_subpath_without_exports_is_a_plain_file() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/pkg/package.json", "{}");
        fs.add_file("/app/node_modules/pkg/lib/file.mjs", "");
    });
    assert_eq!(
        esm_url(&resolver, "pkg/lib/file.mjs", PARENT),
        "file:///app/node_modules/pkg/lib/file.mjs"
    );
    let error = esm_error(&resolver, "pkg/lib/file", PARENT);
    assert_eq!(error.code, ErrorCode::ModuleNotFound);
}

#[test]
fn a_package_without_a_main_file_is_not_found() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/empty/package.json",
            r#"{"main":"gone.js"}"#,
        );
    });
    let error = esm_error(&resolver, "empty", PARENT);
    assert_eq!(error.code, ErrorCode::ModuleNotFound);
    assert_eq!(
        error.message,
        "Cannot find package '/app/node_modules/empty/gone.js' imported from /app/index.mjs"
    );
}

#[test]
fn legacy_main_resolution_of_an_es_module_package_warns() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/legacy/package.json",
            r#"{"type":"module","main":"lib/entry"}"#,
        );
        fs.add_file("/app/node_modules/legacy/lib/entry.js", "");
        fs.add_file("/app/node_modules/idx/package.json", r#"{"type":"module"}"#);
        fs.add_file("/app/node_modules/idx/index.js", "");
    });
    esm_url(&resolver, "legacy", PARENT);
    esm_url(&resolver, "idx", PARENT);
    let warnings = resolver.take_warnings();
    assert_eq!(warnings.len(), 2);
    assert_eq!(warnings[0].code, "DEP0151");
    assert_eq!(
        warnings[0].message,
        "Package /app/node_modules/legacy/ has a \"main\" field set to \"lib/entry\", excluding the full filename and extension to the resolved file at \"lib/entry.js\", imported from /app/index.mjs.\n Automatic extension resolution of the \"main\" field is deprecated for ES modules."
    );
    assert_eq!(
        warnings[1].message,
        "No \"main\" or \"exports\" field defined in the package.json for /app/node_modules/idx/ resolving the main entry point \"index.js\", imported from /app/index.mjs.\nDefault \"index\" lookups for the main are deprecated for ES modules."
    );
    assert!(resolver.take_warnings().is_empty());
}

#[test]
fn symbolic_links_resolve_to_real_paths_unless_preserved() {
    let setup = |fs: &mut nurt_node_resolve::MemoryFs| {
        fs.add_file("/app/real.mjs", "");
        fs.add_symlink("/app/link.mjs", "/app/real.mjs");
    };
    let resolver = build_resolver(setup);
    assert_eq!(
        esm_url(&resolver, "./link.mjs", PARENT),
        "file:///app/real.mjs"
    );
    let main = resolver
        .esm_resolve("./link.mjs", None)
        .expect("the main entry resolves");
    assert_eq!(main.url.as_str(), "file:///app/real.mjs");

    let preserving = build_resolver_with(setup, |options| options.preserve_symlinks = true);
    assert_eq!(
        esm_url(&preserving, "./link.mjs", PARENT),
        "file:///app/link.mjs"
    );
    let main = preserving
        .esm_resolve("./link.mjs", None)
        .expect("the main entry resolves");
    assert_eq!(main.url.as_str(), "file:///app/real.mjs");

    let preserving_main =
        build_resolver_with(setup, |options| options.preserve_symlinks_main = true);
    assert_eq!(
        esm_url(&preserving_main, "./link.mjs", PARENT),
        "file:///app/real.mjs"
    );
    let main = preserving_main
        .esm_resolve("./link.mjs", None)
        .expect("the main entry resolves");
    assert_eq!(main.url.as_str(), "file:///app/link.mjs");
}

#[test]
fn linked_packages_resolve_to_the_store() {
    let setup = |fs: &mut nurt_node_resolve::MemoryFs| {
        fs.add_file("/store/pkg/package.json", r#"{"main":"index.js"}"#);
        fs.add_file("/store/pkg/index.js", "");
        fs.add_symlink("/app/node_modules/pkg", "/store/pkg");
    };
    let resolver = build_resolver(setup);
    assert_eq!(
        esm_url(&resolver, "pkg", PARENT),
        "file:///store/pkg/index.js"
    );
    let preserving = build_resolver_with(setup, |options| options.preserve_symlinks = true);
    assert_eq!(
        esm_url(&preserving, "pkg", PARENT),
        "file:///app/node_modules/pkg/index.js"
    );
}

#[test]
fn relative_symbolic_links_are_followed() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/versions/1.0/lib.mjs", "");
        fs.add_symlink("/app/current", "versions/1.0");
    });
    assert_eq!(
        esm_url(&resolver, "./current/lib.mjs", PARENT),
        "file:///app/versions/1.0/lib.mjs"
    );
}

#[test]
fn an_invalid_package_json_names_the_importer() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/node_modules/bad/package.json", "{");
        fs.add_file("/app/node_modules/list/package.json", "[]");
        fs.add_file("/app/node_modules/named/package.json", r#"{"name":5}"#);
        fs.add_file("/app/node_modules/typed/package.json", r#"{"type":true}"#);
    });
    let error = esm_error(&resolver, "bad", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidPackageConfig);
    assert_eq!(
        error.message,
        "Invalid package config /app/node_modules/bad/package.json while importing \"bad\" from /app/index.mjs."
    );
    for package in ["list", "named", "typed"] {
        assert_eq!(
            esm_error(&resolver, package, PARENT).code,
            ErrorCode::InvalidPackageConfig,
            "{package}"
        );
    }
}

#[test]
fn an_unreadable_package_json_is_an_invalid_config() {
    let resolver = build_resolver(|fs| {
        fs.add_unreadable_file(
            "/app/node_modules/locked/package.json",
            std::io::ErrorKind::PermissionDenied,
        );
    });
    let error = esm_error(&resolver, "locked", PARENT);
    assert_eq!(error.code, ErrorCode::InvalidPackageConfig);
    assert_eq!(
        error.message,
        "Cannot read package config /app/node_modules/locked/package.json: permission denied."
    );
}

#[test]
fn a_byte_order_mark_is_skipped() {
    let resolver = build_resolver(|fs| {
        fs.add_file(
            "/app/node_modules/bom/package.json",
            b"\xEF\xBB\xBF{\"main\":\"m.js\"}",
        );
        fs.add_file("/app/node_modules/bom/m.js", "");
    });
    assert_eq!(
        esm_url(&resolver, "bom", PARENT),
        "file:///app/node_modules/bom/m.js"
    );
}

#[test]
fn results_are_cached_until_the_caches_are_cleared() {
    let resolver = build_resolver(|fs| {
        fs.add_file("/app/lib/x.mjs", "");
    });
    let first = esm_url(&resolver, "./lib/x.mjs", PARENT);
    let second = esm_url(&resolver, "./lib/x.mjs", PARENT);
    assert_eq!(first, second);
    resolver.clear_caches();
    assert_eq!(esm_url(&resolver, "./lib/x.mjs", PARENT), first);
}

#[test]
fn windows_paths_resolve_with_drive_letters() {
    let resolver = build_windows_resolver(
        |fs| {
            fs.add_file("C:\\app\\index.mjs", "");
            fs.add_file(
                "C:\\app\\node_modules\\pkg\\package.json",
                r#"{"main":"lib.js"}"#,
            );
            fs.add_file("C:\\app\\node_modules\\pkg\\lib.js", "");
            fs.add_file("C:\\App\\Mod.mjs", "");
        },
        |_| {},
    );
    let parent = "file:///C:/app/index.mjs";
    assert_eq!(
        esm_url(&resolver, "pkg", parent),
        "file:///C:/app/node_modules/pkg/lib.js"
    );
    assert_eq!(
        esm_url(&resolver, "./node_modules/pkg/lib.js", parent),
        "file:///C:/app/node_modules/pkg/lib.js"
    );
    assert_eq!(
        esm_url(&resolver, "./mod.mjs", "file:///C:/App/index.mjs"),
        "file:///C:/App/mod.mjs"
    );
}

#[test]
fn windows_absolute_paths_are_not_urls() {
    let resolver = build_windows_resolver(
        |fs| {
            fs.add_file("C:\\app\\index.mjs", "");
        },
        |_| {},
    );
    let resolution = resolver
        .esm_resolve("C:\\app\\other.mjs", Some("file:///C:/app/index.mjs"))
        .expect("the text parses as a URL with the scheme c");
    let error = resolver
        .check_load_url(&resolution.url, &[])
        .expect_err("the scheme is not supported");
    assert_eq!(error.code, ErrorCode::UnsupportedEsmUrlScheme);
    assert_eq!(
        error.message,
        "Only URLs with a scheme in: file, data, and node are supported by the default ESM loader. On Windows, absolute paths must be valid file:// URLs. Received protocol 'c:'"
    );
}

#[test]
fn windows_packages_use_exports_and_imports() {
    let resolver = build_windows_resolver(
        |fs| {
            fs.add_file(
                "C:\\app\\package.json",
                r##"{"name":"app","imports":{"#lib/*":"./src/*.js"}}"##,
            );
            fs.add_file("C:\\app\\src\\a.js", "");
            fs.add_file(
                "C:\\app\\node_modules\\@scope\\pkg\\package.json",
                r#"{"exports":{".":"./i.js","./sub/*":"./s/*.js"}}"#,
            );
            fs.add_file("C:\\app\\node_modules\\@scope\\pkg\\i.js", "");
            fs.add_file("C:\\app\\node_modules\\@scope\\pkg\\s\\x.js", "");
        },
        |_| {},
    );
    let parent = "file:///C:/app/index.mjs";
    assert_eq!(
        esm_url(&resolver, "#lib/a", parent),
        "file:///C:/app/src/a.js"
    );
    assert_eq!(
        esm_url(&resolver, "@scope/pkg", parent),
        "file:///C:/app/node_modules/@scope/pkg/i.js"
    );
    assert_eq!(
        esm_url(&resolver, "@scope/pkg/sub/x", parent),
        "file:///C:/app/node_modules/@scope/pkg/s/x.js"
    );
}

#[test]
fn unc_paths_resolve() {
    let resolver = build_windows_resolver(
        |fs| {
            fs.add_file("\\\\server\\share\\app\\index.mjs", "");
            fs.add_file("\\\\server\\share\\app\\lib.mjs", "");
        },
        |_| {},
    );
    assert_eq!(
        esm_url(&resolver, "./lib.mjs", "file://server/share/app/index.mjs"),
        "file://server/share/app/lib.mjs"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
