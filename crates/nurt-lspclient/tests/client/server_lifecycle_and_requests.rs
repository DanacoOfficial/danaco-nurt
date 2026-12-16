// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-lspclient::tests::client::server_lifecycle_and_requests
// Responsibility:   Tests of the launch, pool and shutdown of language servers and of the requests answered by them.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

pub(super) const NPM_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\typescript-language-server\\lib\\cli.mjs\" %*\r\n";

#[test]
pub(super) fn npm_wrapper_resolves_to_the_interpreter_and_script() {
    let shim = Path::new("/npm/typescript-language-server.cmd");
    let parsed = npm_shim(shim, NPM_SHIM, |_| false).unwrap();
    assert_eq!(
        parsed.script,
        Path::new("/npm/node_modules/typescript-language-server/lib/cli.mjs")
    );
    assert_eq!(parsed.interpreter, None);
    let local = npm_shim(shim, NPM_SHIM, |path| path.ends_with("node.exe")).unwrap();
    assert_eq!(local.interpreter, Some(PathBuf::from("/npm/node.exe")));
    let old_style = "@IF EXIST \"%~dp0\\node.exe\" (\r\n  \"%~dp0\\node.exe\"  \"%~dp0\\..\\pyright\\langserver.index.js\" %*\r\n)";
    let parsed = npm_shim(shim, old_style, |_| false).unwrap();
    assert_eq!(parsed.script, Path::new("/pyright/langserver.index.js"));
    assert!(npm_shim(shim, "@echo off\r\necho %1\r\n", |_| false).is_none());
    assert!(is_batch_file(Path::new("x.BAT")));
    assert!(!is_batch_file(Path::new("x.exe")));
}

#[test]
pub(super) fn batch_server_commands_are_replaced_by_a_direct_interpreter_call() {
    let dir = tempfile::tempdir().unwrap();
    let wrapper = dir.path().join("typescript-language-server.cmd");
    std::fs::write(&wrapper, NPM_SHIM).unwrap();
    let other = dir.path().join("custom.bat");
    std::fs::write(&other, "@echo off\r\nserver.exe %1\r\n").unwrap();
    let mock = Mock::new(Value::Null);
    let host = MockHost::new(&mock, &["node"]);
    host.programs
        .lock()
        .unwrap()
        .insert("typescript-language-server".to_owned(), wrapper.clone());
    host.programs
        .lock()
        .unwrap()
        .insert("custom".to_owned(), other);
    let command = vec![
        "typescript-language-server".to_owned(),
        "--stdio".to_owned(),
    ];
    let resolved = resolve_command(host.as_ref(), &command, dir.path()).unwrap();
    assert_eq!(resolved.name, "typescript-language-server");
    assert_eq!(resolved.program, "/opt/bin/node");
    assert_eq!(resolved.args[1], "--stdio");
    assert!(resolved.args[0].ends_with("cli.mjs"));
    let refused = resolve_command(host.as_ref(), &["custom".to_owned()], dir.path()).unwrap_err();
    assert!(matches!(refused, LspError::Unavailable { .. }));
    let missing =
        resolve_command(host.as_ref(), &["absent-ls".to_owned()], dir.path()).unwrap_err();
    assert!(matches!(missing, LspError::Missing { .. }));
    assert!(matches!(
        resolve_command(host.as_ref(), &[], dir.path()),
        Err(LspError::Missing { .. })
    ));
}

#[test]
pub(super) fn typescript_server_gets_the_host_tsserver_only_without_a_project_typescript() {
    let dir = tempfile::tempdir().unwrap();
    let install = dir.path().join("ts");
    std::fs::create_dir_all(install.join("bin")).unwrap();
    std::fs::create_dir_all(install.join("lib")).unwrap();
    std::fs::write(install.join("bin/tsserver"), "").unwrap();
    std::fs::write(install.join("lib/tsserver.js"), "").unwrap();
    let mock = Mock::new(Value::Null);
    let host = MockHost::new(&mock, &[]);
    host.programs
        .lock()
        .unwrap()
        .insert("tsserver".to_owned(), install.join("bin/tsserver"));
    let bare = dir.path().join("bare");
    std::fs::create_dir_all(&bare).unwrap();
    let own = dir.path().join("own");
    std::fs::create_dir_all(own.join("node_modules/typescript/lib")).unwrap();
    std::fs::write(own.join("node_modules/typescript/lib/tsserver.js"), "").unwrap();
    let settings = ClientSettings::from_config(&code_config());
    let options = init_options(
        &settings,
        "typescript",
        "typescript-language-server",
        &bare,
        host.as_ref(),
    )
    .unwrap();
    assert!(
        options["tsserver"]["path"]
            .as_str()
            .unwrap()
            .ends_with("tsserver.js")
    );
    assert!(
        init_options(
            &settings,
            "typescript",
            "typescript-language-server",
            &own,
            host.as_ref()
        )
        .is_none()
    );
    assert!(
        init_options(
            &settings,
            "python",
            "pyright-langserver",
            &bare,
            host.as_ref()
        )
        .is_none()
    );
    let mut code = code_config();
    code.servers.get_mut("typescript").unwrap().init = Some(json!({"preferences": {}}));
    let configured = ClientSettings::from_config(&code);
    assert_eq!(
        init_options(
            &configured,
            "typescript",
            "typescript-language-server",
            &bare,
            host.as_ref()
        ),
        Some(json!({"preferences": {}}))
    );
    assert!(host_tsserver_library(&dir.path().join("absent")).is_none());
}

// Pool and server lifecycle tests.

pub(super) fn acquire(
    pool: &ServerPool,
    language: &str,
    root: &Path,
) -> std::result::Result<nurt_lspclient::server::LanguageServer, LspError> {
    pool.acquire(&AcquireRequest {
        language,
        root,
        timeout: Duration::from_secs(5),
        cancel: &CancelToken::new(),
    })
}

#[test]
pub(super) fn pool_shares_one_start_between_concurrent_commands_and_answers_server_requests() {
    let s = setup();
    let pool = s.provider.pool();
    thread::scope(|scope| {
        let first =
            scope.spawn(|| acquire(pool, "python", &s.project.root).map(|server| server.pid()));
        let second =
            scope.spawn(|| acquire(pool, "python", &s.project.root).map(|server| server.pid()));
        assert_eq!(
            first.join().unwrap().unwrap(),
            second.join().unwrap().unwrap()
        );
    });
    assert_eq!(s.host.spawns(), 1);
    let initialize = &s.mock.messages("initialize")[0];
    assert_eq!(initialize["params"]["rootUri"], s.project.uri(""));
    assert!(s.mock.wait_for("initialized"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while s.mock.responses().len() < 3 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let responses = s.mock.responses();
    let configuration = responses.iter().find(|item| item["id"] == "cfg-1").unwrap();
    assert_eq!(configuration["result"], json!([null, null]));
    assert!(
        responses
            .iter()
            .any(|item| item["id"] == "reg-1" && item["result"].is_null())
    );
    assert!(responses.iter().any(|item| item["id"] == "wdp-1"));
}

#[test]
pub(super) fn typescript_and_javascript_share_one_server() {
    let s = setup();
    let pool = s.provider.pool();
    let typescript = acquire(pool, "typescript", &s.project.root).unwrap();
    let javascript = acquire(pool, "javascript", &s.project.root).unwrap();
    assert_eq!(typescript.pid(), javascript.pid());
    assert_eq!(s.host.spawns(), 1);
    let status = pool.status();
    assert_eq!(status.len(), 1);
    assert_eq!(status[0].languages, vec!["javascript", "typescript"]);
    assert_eq!(status[0].server, "mock-ts");
    assert_eq!(
        status[0].server_name.as_deref(),
        Some("mock language server")
    );
    assert!(status[0].ready);
}

#[test]
pub(super) fn idle_server_stops_and_its_temporary_directory_is_removed() {
    let s = setup();
    let pool = s.provider.pool();
    acquire(pool, "python", &s.project.root).unwrap();
    let temp = s.host.temp_dirs();
    assert_eq!(temp.len(), 1);
    assert!(temp[0].is_dir());
    assert_eq!(pool.reap_idle(), 0);
    s.clock.advance(Duration::from_secs(601));
    assert_eq!(pool.reap_idle(), 1);
    assert!(pool.status().is_empty());
    assert!(!temp[0].exists());
    assert!(s.mock.wait_for("exit"));
    assert!(s.host.kills.load(Ordering::SeqCst) >= 1);
}

#[test]
pub(super) fn language_of_a_project_directory_comes_from_its_project_file_or_sources() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(nurt_lspclient::config::language_for_root(dir.path()), None);
    std::fs::write(dir.path().join("a.py"), "x = 1\n").unwrap();
    assert_eq!(
        nurt_lspclient::config::language_for_root(dir.path()),
        Some("python")
    );
    std::fs::write(dir.path().join("go.mod"), "module m\n").unwrap();
    assert_eq!(
        nurt_lspclient::config::language_for_root(dir.path()),
        Some("go")
    );
}

#[test]
pub(super) fn server_stops_when_its_project_root_no_longer_exists() {
    let s = setup();
    let pool = s.provider.pool();
    acquire(pool, "python", &s.project.root).unwrap();
    assert_eq!(pool.reap_idle(), 0);
    std::fs::remove_dir_all(&s.project.root).unwrap();
    assert_eq!(pool.reap_idle(), 1);
    assert!(pool.status().is_empty());
    assert!(s.mock.wait_for("exit"));
    assert!(s.host.kills.load(Ordering::SeqCst) >= 1);
}

#[test]
pub(super) fn dropping_the_provider_stops_its_servers() {
    let s = setup();
    acquire(s.provider.pool(), "python", &s.project.root).unwrap();
    let Setup {
        provider,
        mock,
        host,
        ..
    } = s;
    drop(provider);
    assert!(mock.wait_for("exit"));
    assert!(host.kills.load(Ordering::SeqCst) >= 1);
}

#[test]
pub(super) fn pool_limit_stops_the_least_recently_used_server() {
    let mut code = code_config();
    code.max_servers = 1;
    let s = setup_with(&code);
    let other = s.project.path("pkg");
    let pool = s.provider.pool();
    let first = acquire(pool, "python", &s.project.root).unwrap();
    s.clock.advance(Duration::from_secs(1));
    acquire(pool, "python", &other).unwrap();
    let status = pool.status();
    assert_eq!(status.len(), 1);
    assert_eq!(status[0].root, other);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !first.is_closed() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(first.is_closed());
}

#[test]
pub(super) fn refused_start_is_not_retried_before_the_retry_period() {
    let s = setup();
    s.host.refuse.store(true, Ordering::SeqCst);
    let pool = s.provider.pool();
    let error = acquire(pool, "python", &s.project.root).unwrap_err();
    assert!(error.to_string().contains("service limit"), "{error}");
    assert_eq!(s.host.spawns(), 1);
    assert!(acquire(pool, "python", &s.project.root).is_err());
    assert_eq!(s.host.spawns(), 1);
    s.host.refuse.store(false, Ordering::SeqCst);
    s.clock.advance(Duration::from_secs(301));
    acquire(pool, "python", &s.project.root).unwrap();
    assert_eq!(s.host.spawns(), 2);
    assert_eq!(pool.stop(Some("mock-py")), 1);
    assert_eq!(pool.stop(None), 0);
}

#[test]
pub(super) fn failed_initialization_reports_the_server_error() {
    let s = setup();
    s.mock.script.lock().unwrap().fail_initialize = true;
    let error = acquire(s.provider.pool(), "python", &s.project.root).unwrap_err();
    assert!(matches!(error, LspError::Unavailable { .. }));
    assert!(
        error.to_string().contains("cannot load the workspace"),
        "{error}"
    );
}

#[test]
pub(super) fn servers_outside_the_allowance_or_not_installed_are_missing() {
    let mut code = code_config();
    code.servers_allow = ServerAllow::Languages(vec!["go".to_owned()]);
    let s = setup_with(&code);
    let ctx = context(CancelToken::new());
    let error = s
        .provider
        .definition(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
        .unwrap_err();
    assert_eq!(error.kind, SemanticErrorKind::Unavailable);
    assert!(error.message.contains("servers_allow"));
    let gopls = semantic_error(acquire(s.provider.pool(), "go", &s.project.root).unwrap_err());
    assert_eq!(gopls.kind, SemanticErrorKind::Unavailable);
    assert_eq!(gopls.fix.as_deref(), config::install_hint("gopls"));
    assert_eq!(gopls.to_error().code(), ErrorCode::ExternalMissing);
    let unknown = s.provider.definition(
        &ctx,
        &s.project.scope(),
        &DocumentPosition {
            path: s.project.path("pyproject.toml"),
            position: TextPosition { line: 1, column: 1 },
        },
    );
    assert_eq!(unknown.unwrap_err().kind, SemanticErrorKind::Unavailable);
}

#[test]
pub(super) fn cancelled_request_is_cancelled_on_the_server() {
    let s = setup();
    s.mock.script.lock().unwrap().mute = true;
    let cancel = CancelToken::new();
    let trigger = cancel.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        trigger.cancel(CancelReason::Requested);
    });
    let ctx = context(cancel);
    let error = s
        .provider
        .definition(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
        .unwrap_err();
    canceller.join().unwrap();
    assert_eq!(error.kind, SemanticErrorKind::Cancelled);
    assert!(s.mock.wait_for("$/cancelRequest"));
    let request = s.mock.messages("textDocument/definition")[0]["id"].clone();
    assert_eq!(
        s.mock.messages("$/cancelRequest")[0]["params"]["id"],
        request
    );
}

#[test]
pub(super) fn slow_request_times_out_and_is_cancelled() {
    let s = setup();
    s.mock.script.lock().unwrap().delay = Duration::from_secs(3);
    s.mock
        .handle("textDocument/definition", |_| Ok(Value::Null));
    let ctx = context(CancelToken::new());
    let mut scope = s.project.scope();
    scope.timeout = Some(Duration::from_millis(300));
    let error = s
        .provider
        .definition(&ctx, &scope, &s.project.at("pkg/use.py", 5, 12))
        .unwrap_err();
    assert_eq!(error.kind, SemanticErrorKind::TimedOut);
    assert!(s.mock.wait_for("$/cancelRequest"));
}

#[test]
pub(super) fn server_end_reports_the_last_error_line() {
    let s = setup();
    s.mock.script.lock().unwrap().crash_on = Some("textDocument/definition".to_owned());
    let ctx = context(CancelToken::new());
    let error = s
        .provider
        .definition(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
        .unwrap_err();
    assert_eq!(error.kind, SemanticErrorKind::Failed);
    assert!(
        error.message.contains("fatal: index corrupted"),
        "{}",
        error.message
    );
    assert_eq!(error.to_error().code(), ErrorCode::ExternalFailed);
    let temp = s.host.temp_dirs();
    let deadline = Instant::now() + Duration::from_secs(5);
    while temp[0].exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!temp[0].exists());
    assert!(s.provider.pool().status().is_empty());
}

#[test]
pub(super) fn shutdown_stops_every_server() {
    let s = setup();
    acquire(s.provider.pool(), "python", &s.project.root).unwrap();
    acquire(s.provider.pool(), "typescript", &s.project.root).unwrap();
    assert_eq!(s.provider.shutdown(), 2);
    assert!(s.host.temp_dirs().iter().all(|dir| !dir.exists()));
}

// Provider request tests.

#[test]
pub(super) fn definition_converts_locations_and_location_links() {
    let s = setup();
    let shapes = s.project.uri("pkg/shapes.py");
    s.mock.handle("textDocument/definition", move |params| {
        assert_eq!(params["position"], json!({"line": 4, "character": 11}));
        Ok(json!([
            {"uri": shapes, "range": range(9, 4, 8)},
            {"targetUri": shapes, "targetRange": range(9, 0, 20), "targetSelectionRange": range(9, 4, 8)},
            {"uri": "untitled:1", "range": range(0, 0, 1)}
        ]))
    });
    let ctx = context(CancelToken::new());
    let found = s
        .provider
        .definition(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
        .unwrap();
    assert_eq!(
        found,
        vec![Location {
            path: s.project.path("pkg/shapes.py"),
            start: TextPosition {
                line: 10,
                column: 5
            },
            end: TextPosition {
                line: 10,
                column: 9
            },
        }]
    );
    let opened = s.mock.messages("textDocument/didOpen");
    assert_eq!(opened[0]["params"]["textDocument"]["languageId"], "python");
}

#[test]
pub(super) fn references_open_project_files_that_contain_the_name() {
    let s = setup();
    let (shapes, usage) = (s.project.uri("pkg/shapes.py"), s.project.uri("pkg/use.py"));
    s.mock.handle("textDocument/references", move |params| {
        assert_eq!(params["context"]["includeDeclaration"], true);
        Ok(json!([{"uri": shapes, "range": range(9, 4, 8)}, {"uri": usage, "range": range(4, 11, 15)}]))
    });
    let ctx = context(CancelToken::new());
    let found = s
        .provider
        .references(
            &ctx,
            &s.project.scope(),
            &s.project.at("pkg/use.py", 5, 12),
            true,
        )
        .unwrap();
    assert_eq!(found.len(), 2);
    let opened: Vec<String> = s
        .mock
        .messages("textDocument/didOpen")
        .iter()
        .map(|message| {
            message["params"]["textDocument"]["uri"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert!(opened.contains(&s.project.uri("pkg/shapes.py")));
    assert!(!opened.iter().any(|uri| uri.contains("node_modules")));
}

#[test]
pub(super) fn hover_joins_markup_and_marked_strings() {
    let s = setup();
    s.mock.handle("textDocument/hover", |_| {
        Ok(json!({"contents": [{"language": "python", "value": "def area(shape)"}, "Compute the area."], "range": range(4, 11, 15)}))
    });
    let ctx = context(CancelToken::new());
    let hover = s
        .provider
        .hover(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
        .unwrap()
        .unwrap();
    assert_eq!(
        hover.contents,
        "```python\ndef area(shape)\n```\n\nCompute the area."
    );
    assert_eq!(
        hover.range.unwrap().start,
        TextPosition {
            line: 5,
            column: 12
        }
    );
    s.mock.handle("textDocument/hover", |_| {
        Ok(json!({"contents": {"kind": "markdown", "value": "  "}}))
    });
    assert!(
        s.provider
            .hover(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
            .unwrap()
            .is_none()
    );
}

#[test]
pub(super) fn a_relative_path_is_refused_before_the_server_is_asked() {
    let s = setup();
    let requests = Arc::new(AtomicUsize::new(0));
    let counted = requests.clone();
    s.mock.handle("textDocument/hover", move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(json!({"contents": "x"}))
    });
    let ctx = context(CancelToken::new());
    let at = DocumentPosition {
        path: PathBuf::from("pkg/use.py"),
        position: TextPosition {
            line: 5,
            column: 12,
        },
    };
    let error = s.provider.hover(&ctx, &s.project.scope(), &at).unwrap_err();
    assert_eq!(error.kind, SemanticErrorKind::Failed);
    assert_eq!(requests.load(Ordering::SeqCst), 0);
}

#[test]
pub(super) fn implementations_type_definitions_and_unsupported_requests() {
    let s = setup();
    let shapes = s.project.uri("pkg/shapes.py");
    let again = shapes.clone();
    s.mock.handle("textDocument/implementation", move |_| {
        Ok(json!({"uri": shapes, "range": range(4, 6, 11)}))
    });
    s.mock.handle("textDocument/typeDefinition", move |_| {
        Ok(json!([{"uri": again, "range": range(4, 6, 11)}]))
    });
    let ctx = context(CancelToken::new());
    let at = s.project.at("pkg/use.py", 5, 17);
    assert_eq!(
        s.provider
            .implementations(&ctx, &s.project.scope(), &at)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        s.provider
            .type_definition(&ctx, &s.project.scope(), &at)
            .unwrap()[0]
            .start
            .line,
        5
    );
    s.mock.script.lock().unwrap().capabilities["typeDefinitionProvider"] = json!(false);
    s.provider.shutdown();
    let error = s
        .provider
        .type_definition(&ctx, &s.project.scope(), &at)
        .unwrap_err();
    assert_eq!(error.kind, SemanticErrorKind::Unsupported);
}

#[test]
pub(super) fn call_hierarchy_lists_callers_and_callees_with_call_sites() {
    let s = setup();
    let (shapes, usage) = (s.project.uri("pkg/shapes.py"), s.project.uri("pkg/use.py"));
    let item = json!({"name": "area", "kind": 12, "uri": shapes, "range": range(9, 0, 20), "selectionRange": range(9, 4, 8)});
    let prepared = item.clone();
    s.mock
        .handle("textDocument/prepareCallHierarchy", move |_| {
            Ok(json!([prepared]))
        });
    let caller = json!({"name": "main", "kind": 12, "uri": usage, "range": range(3, 0, 20), "selectionRange": range(3, 4, 8)});
    s.mock.handle("callHierarchy/incomingCalls", move |_| {
        Ok(json!([{"from": caller, "fromRanges": [range(4, 11, 15), range(4, 11, 15)]}]))
    });
    let callee = json!({"name": "LIMIT", "kind": 14, "uri": s.project.uri("pkg/shapes.py"), "range": range(1, 0, 5)});
    s.mock.handle("callHierarchy/outgoingCalls", move |_| {
        Ok(json!([{"to": callee, "fromRanges": [range(10, 11, 16)]}]))
    });
    let ctx = context(CancelToken::new());
    let at = s.project.at("pkg/shapes.py", 10, 5);
    let edges = s
        .provider
        .call_hierarchy(&ctx, &s.project.scope(), &at, CallDirection::Both)
        .unwrap();
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0].direction, CallDirection::Incoming);
    assert_eq!(edges[0].symbol.name, "main");
    assert_eq!(edges[0].calls.len(), 2);
    assert_eq!(edges[0].calls[0].path, s.project.path("pkg/use.py"));
    assert_eq!(edges[1].symbol.kind, SymbolKind::Constant);
    assert_eq!(edges[1].calls[0].path, s.project.path("pkg/shapes.py"));
    let incoming = s
        .provider
        .call_hierarchy(&ctx, &s.project.scope(), &at, CallDirection::Incoming)
        .unwrap();
    assert_eq!(incoming.len(), 1);
}

#[test]
pub(super) fn code_actions_carry_published_diagnostics_and_edits() {
    let s = setup();
    let diagnostic = json!({"range": range(4, 11, 15), "message": "area is unused", "severity": 2});
    s.mock.script.lock().unwrap().publish = Some(vec![diagnostic.clone()]);
    let usage = s.project.uri("pkg/use.py");
    s.mock.handle("textDocument/codeAction", move |params| {
        assert_eq!(params["context"]["diagnostics"][0]["message"], "area is unused");
        Ok(json!([
            {"title": "Organize imports", "command": "pyright.organizeimports"},
            {"title": "Rename to total", "kind": "quickfix", "isPreferred": true,
             "edit": {"changes": {usage.clone(): [{"range": range(4, 11, 15), "newText": "total"}]}}}
        ]))
    });
    let ctx = context(CancelToken::new());
    let location = Location {
        path: s.project.path("pkg/use.py"),
        start: TextPosition { line: 5, column: 1 },
        end: TextPosition {
            line: 5,
            column: 25,
        },
    };
    let actions = s
        .provider
        .code_actions(&ctx, &s.project.scope(), &location)
        .unwrap();
    assert_eq!(
        actions[0].command.as_deref(),
        Some("pyright.organizeimports")
    );
    assert!(actions[1].preferred);
    let edit = actions[1].edit.as_ref().unwrap();
    assert!(matches!(&edit.changes[0], DocumentChange::Text(change) if change.new_text == "total"));
}

#[test]
pub(super) fn published_diagnostics_are_converted_by_severity() {
    let s = setup();
    s.mock.script.lock().unwrap().publish = Some(vec![
        json!({"range": range(0, 5, 11), "message": "\"areas\" is\n not  defined", "severity": 1, "code": "reportUndefinedVariable", "source": "pyright"}),
        json!({"range": range(1, 0, 1), "message": "hint", "severity": 4, "code": 7}),
        json!({"message": "no range"}),
    ]);
    let ctx = context(CancelToken::new());
    let items = s
        .provider
        .diagnostics(
            &ctx,
            &s.project.scope(),
            &s.project.path("pkg/use.py"),
            None,
        )
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].severity, DiagnosticSeverity::Error);
    assert_eq!(items[0].message, "\"areas\" is not defined");
    assert_eq!(items[0].code.as_deref(), Some("reportUndefinedVariable"));
    assert_eq!(items[0].source.as_deref(), Some("pyright"));
    assert_eq!(items[1].severity, DiagnosticSeverity::Hint);
    assert_eq!(items[1].code.as_deref(), Some("7"));
}

#[test]
pub(super) fn pull_diagnostics_are_requested_from_servers_that_offer_them() {
    let s = setup();
    s.mock.script.lock().unwrap().capabilities["diagnosticProvider"] =
        json!({"interFileDependencies": false});
    s.mock.handle("textDocument/diagnostic", |_| Ok(json!({"kind": "full", "items": [{"range": range(2, 0, 1), "message": "pulled", "severity": 3}]})));
    let ctx = context(CancelToken::new());
    let items = s
        .provider
        .diagnostics(
            &ctx,
            &s.project.scope(),
            &s.project.path("pkg/use.py"),
            None,
        )
        .unwrap();
    assert_eq!(items[0].message, "pulled");
    assert_eq!(items[0].severity, DiagnosticSeverity::Info);
}

#[test]
pub(super) fn pull_diagnostics_registered_after_the_document_opens_are_requested_at_once() {
    // pyright announces no diagnosticProvider, registers textDocument/diagnostic
    // after didOpen and then publishes nothing: the wait for a publication
    // has to end with the registration, not with the time limit.
    let s = setup();
    s.mock.script.lock().unwrap().register_pull_after_open = Some(Duration::from_millis(200));
    s.mock.handle("textDocument/diagnostic", |_| Ok(json!({"kind": "full", "items": [{"range": range(2, 0, 1), "message": "pulled late", "severity": 1}]})));
    let ctx = context(CancelToken::new());
    let started = std::time::Instant::now();
    let items = s
        .provider
        .diagnostics(
            &ctx,
            &s.project.scope(),
            &s.project.path("pkg/use.py"),
            None,
        )
        .unwrap();
    assert_eq!(items[0].message, "pulled late");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[test]
pub(super) fn diagnostics_of_text_in_memory_are_replaced_by_the_disk_content_later() {
    let s = setup();
    s.mock.script.lock().unwrap().publish = Some(Vec::new());
    let ctx = context(CancelToken::new());
    let path = s.project.path("pkg/use.py");
    s.provider
        .diagnostics(&ctx, &s.project.scope(), &path, Some("broken(\n"))
        .unwrap();
    let opened = s.mock.messages("textDocument/didOpen");
    assert_eq!(
        opened.last().unwrap()["params"]["textDocument"]["text"],
        "broken(\n"
    );
    s.provider
        .diagnostics(
            &ctx,
            &s.project.scope(),
            &s.project.path("pkg/shapes.py"),
            None,
        )
        .unwrap();
    let changed = s.mock.messages("textDocument/didChange");
    assert_eq!(
        changed.last().unwrap()["params"]["contentChanges"][0]["text"],
        USE
    );
}

#[test]
pub(super) fn quiet_server_keeps_its_last_publication() {
    let s = setup();
    {
        let mut script = s.mock.script.lock().unwrap();
        script.publish = Some(vec![
            json!({"range": range(0, 0, 4), "message": "first", "severity": 2}),
        ]);
        script.publish_once = true;
    }
    let ctx = context(CancelToken::new());
    let path = s.project.path("pkg/use.py");
    assert_eq!(
        s.provider
            .diagnostics(&ctx, &s.project.scope(), &path, None)
            .unwrap()[0]
            .message,
        "first"
    );
    std::fs::write(&path, format!("{USE}# changed\n")).unwrap();
    let started = Instant::now();
    let items = s
        .provider
        .diagnostics(&ctx, &s.project.scope(), &path, None)
        .unwrap();
    assert_eq!(items[0].message, "first");
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(s.mock.messages("textDocument/didChange").len(), 1);
}

#[test]
pub(super) fn removed_documents_are_closed_before_the_next_request() {
    let s = setup();
    s.mock.handle("textDocument/definition", |_| Ok(json!([])));
    let ctx = context(CancelToken::new());
    s.provider
        .definition(
            &ctx,
            &s.project.scope(),
            &s.project.at("pkg/shapes.py", 10, 5),
        )
        .unwrap();
    std::fs::remove_file(s.project.path("pkg/shapes.py")).unwrap();
    s.provider
        .definition(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
        .unwrap();
    let closed = s.mock.messages("textDocument/didClose");
    assert_eq!(
        closed[0]["params"]["textDocument"]["uri"],
        s.project.uri("pkg/shapes.py")
    );
}

#[test]
pub(super) fn answers_during_project_loading_are_repeated_after_loading_ends() {
    let s = setup();
    s.mock.script.lock().unwrap().loading = Some(Duration::from_millis(400));
    let shapes = s.project.uri("pkg/shapes.py");
    s.mock.handle("textDocument/definition", move |_| {
        Ok(json!([{"uri": shapes, "range": range(9, 4, 8)}]))
    });
    let ctx = context(CancelToken::new());
    let found = s
        .provider
        .definition(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
        .unwrap();
    assert_eq!(found.len(), 1);
    assert!(s.mock.messages("textDocument/definition").len() >= 2);
}

#[test]
pub(super) fn a_failed_repetition_keeps_the_answer_given_during_project_loading() {
    let s = setup();
    {
        let mut script = s.mock.script.lock().unwrap();
        script.loading = Some(Duration::from_millis(400));
        script.answer_while_loading = true;
    }
    let shapes = s.project.uri("pkg/shapes.py");
    let calls = Arc::new(AtomicUsize::new(0));
    s.mock.handle("textDocument/definition", move |_| {
        if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            Ok(json!([{"uri": shapes, "range": range(9, 4, 8)}]))
        } else {
            Err("content modified".to_owned())
        }
    });
    let ctx = context(CancelToken::new());
    let found = s
        .provider
        .definition(&ctx, &s.project.scope(), &s.project.at("pkg/use.py", 5, 12))
        .unwrap();
    assert_eq!(found.len(), 1);
    assert!(s.mock.messages("textDocument/definition").len() >= 2);
}

#[test]
pub(super) fn loading_that_outlasts_the_time_limit_times_out() {
    let s = setup();
    s.mock.script.lock().unwrap().loading = Some(Duration::from_secs(30));
    s.mock.handle("textDocument/definition", |_| Ok(json!([])));
    let ctx = context(CancelToken::new());
    let mut scope = s.project.scope();
    scope.timeout = Some(Duration::from_millis(400));
    let error = s
        .provider
        .definition(&ctx, &scope, &s.project.at("pkg/use.py", 5, 12))
        .unwrap_err();
    assert_eq!(error.kind, SemanticErrorKind::TimedOut);
    assert!(error.message.contains("loading"));
}

#[test]
pub(super) fn document_and_workspace_symbols_are_flattened() {
    let s = setup();
    s.mock.handle("textDocument/documentSymbol", |_| {
        Ok(json!([{"name": "Shape", "kind": 5, "range": range(4, 0, 30), "selectionRange": range(4, 6, 11),
                   "children": [{"name": "describe", "kind": 6, "detail": "(self)", "range": range(5, 4, 30), "selectionRange": range(5, 8, 16)}]}]))
    });
    let shapes = s.project.uri("pkg/shapes.py");
    s.mock.handle("workspace/symbol", move |params| {
        assert_eq!(params["query"], "are");
        Ok(json!([{"name": "area", "kind": 12, "location": {"uri": shapes, "range": range(9, 4, 8)}, "containerName": "shapes"},
                  {"name": "areas", "kind": 13, "location": {"uri": shapes}}]))
    });
    let ctx = context(CancelToken::new());
    let symbols = s
        .provider
        .document_symbols(&ctx, &s.project.scope(), &s.project.path("pkg/shapes.py"))
        .unwrap();
    assert_eq!(symbols.len(), 2);
    assert_eq!(symbols[1].container.as_deref(), Some("Shape"));
    assert_eq!(symbols[1].depth, 1);
    assert_eq!(symbols[1].kind, SymbolKind::Method);
    assert_eq!(symbols[1].detail.as_deref(), Some("(self)"));
    let mut scope = s.project.scope();
    scope.language = Some(nurt_contracts::services::LanguageId::new("python").unwrap());
    let found = s.provider.workspace_symbols(&ctx, &scope, "are").unwrap();
    assert_eq!(found[0].container.as_deref(), Some("shapes"));
    assert_eq!(found[1].location.start, TextPosition { line: 1, column: 1 });
    let by_root = s
        .provider
        .workspace_symbols(&ctx, &s.project.scope(), "are")
        .unwrap();
    assert_eq!(by_root.len(), found.len());
}

#[test]
pub(super) fn rename_returns_the_workspace_change() {
    let s = setup();
    let (shapes, usage) = (s.project.uri("pkg/shapes.py"), s.project.uri("pkg/use.py"));
    s.mock.handle("textDocument/rename", move |params| {
        assert_eq!(params["newName"], "surface");
        Ok(
            json!({"changes": {shapes.clone(): [{"range": range(9, 4, 8), "newText": "surface"}],
                              usage.clone(): [{"range": range(4, 11, 15), "newText": "surface"}]}}),
        )
    });
    let ctx = context(CancelToken::new());
    let change = s
        .provider
        .rename(
            &ctx,
            &s.project.scope(),
            &s.project.at("pkg/use.py", 5, 12),
            "surface",
        )
        .unwrap();
    assert_eq!(change.changes.len(), 2);
}

#[test]
pub(super) fn server_status_reports_running_and_available_servers() {
    let s = setup();
    let ctx = context(CancelToken::new());
    let before = s.provider.server_status(&ctx, None);
    assert_eq!(before.len(), 4);
    assert!(before.iter().all(|status| !status.running));
    let go = before
        .iter()
        .find(|status| status.language.as_str() == "go")
        .unwrap();
    assert!(!go.found);
    assert!(go.allowed);
    acquire(s.provider.pool(), "typescript", &s.project.root).unwrap();
    let python = nurt_contracts::services::LanguageId::new("javascript").unwrap();
    let after = s.provider.server_status(&ctx, Some(&python));
    assert_eq!(after.len(), 1);
    assert!(after[0].running);
    assert_eq!(after[0].root.as_deref(), Some(s.project.root.as_path()));
    assert!(after[0].pid.is_some());
    assert_eq!(
        after[0].server_name.as_deref(),
        Some("mock language server")
    );
    assert!(before.iter().all(|status| status.server_name.is_none()));
}

// Position conversion tests.

#[test]
pub(super) fn columns_are_converted_between_characters_and_code_units() {
    let text = "s = \"é😀\"; area()\n";
    let position = TextPosition {
        line: 1,
        column: 12,
    };
    let utf16 = to_lsp(Some(text), position, PositionUnit::Utf16);
    assert_eq!(utf16, json!({"line": 0, "character": 12}));
    assert_eq!(
        to_lsp(Some(text), position, PositionUnit::Utf8)["character"],
        15
    );
    assert_eq!(
        to_lsp(Some(text), position, PositionUnit::Utf32)["character"],
        11
    );
    assert_eq!(
        from_lsp(Some(text), &utf16, PositionUnit::Utf16),
        Some(position)
    );
    assert_eq!(
        from_lsp(
            None,
            &json!({"line": 2, "character": 3}),
            PositionUnit::Utf16
        ),
        Some(TextPosition { line: 3, column: 4 })
    );
    assert_eq!(
        to_lsp(
            Some("ab"),
            TextPosition { line: 1, column: 6 },
            PositionUnit::Utf16
        )["character"],
        5
    );
    assert!(from_lsp(Some(text), &json!({"line": 0}), PositionUnit::Utf16).is_none());
}

#[test]
pub(super) fn identifiers_kinds_and_hover_contents_are_read() {
    assert_eq!(
        word_at("x = area(1)", TextPosition { line: 1, column: 6 }).as_deref(),
        Some("area")
    );
    assert_eq!(
        word_at("x = area(1)", TextPosition { line: 1, column: 9 }).as_deref(),
        Some("area")
    );
    assert_eq!(
        word_at("x = area(1)", TextPosition { line: 1, column: 3 }),
        None
    );
    assert_eq!(word_at("x", TextPosition { line: 4, column: 1 }), None);
    assert_eq!(symbol_kind(5), SymbolKind::Class);
    assert_eq!(symbol_kind(23), SymbolKind::Struct);
    assert_eq!(symbol_kind(99), SymbolKind::Other);
    assert_eq!(hover_text(&json!("plain")), "plain");
    assert_eq!(hover_text(&json!({"kind": "plaintext", "value": "v"})), "v");
    assert_eq!(hover_text(&Value::Null), "");
}

#[test]
pub(super) fn dropping_the_last_handle_stops_the_server_and_removes_its_temporary_directory() {
    use nurt_lspclient::server::{LanguageServer, ServerSpec};

    let s = setup();
    let spec = ServerSpec {
        name: "mock-py".to_owned(),
        program: "/opt/bin/mock-py".to_owned(),
        args: Vec::new(),
        root: s.project.root.clone(),
        init_options: None,
        env: Vec::new(),
    };
    let server = LanguageServer::spawn(s.host.as_ref(), &spec).unwrap();
    server
        .initialize(None, Duration::from_secs(5), &CancelToken::new())
        .unwrap();
    let clone = server.clone();
    drop(server);
    assert!(!clone.is_closed());
    assert!(!s.mock.methods().iter().any(|method| method == "exit"));
    drop(clone);
    assert!(s.mock.wait_for("exit"));
    let temp = s.host.temp_dirs();
    let deadline = Instant::now() + Duration::from_secs(5);
    while temp[0].exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!temp[0].exists());
    assert!(s.host.kills.load(Ordering::SeqCst) >= 1);
}

#[test]
pub(super) fn shutdown_sends_exit_after_the_server_answered_shutdown() {
    use nurt_lspclient::server::{LanguageServer, ServerSpec};

    let s = setup();
    let spec = ServerSpec {
        name: "mock-py".to_owned(),
        program: "/opt/bin/mock-py".to_owned(),
        args: Vec::new(),
        root: s.project.root.clone(),
        init_options: None,
        env: Vec::new(),
    };
    let server = LanguageServer::spawn(s.host.as_ref(), &spec).unwrap();
    server
        .initialize(None, Duration::from_secs(5), &CancelToken::new())
        .unwrap();
    server.shutdown();
    assert!(server.is_closed());
    assert!(s.mock.wait_for("exit"));
    let methods = s.mock.methods();
    let shutdown = methods.iter().position(|method| method == "shutdown");
    let exit = methods.iter().position(|method| method == "exit");
    assert!(shutdown.is_some() && shutdown < exit, "{methods:?}");
    server.shutdown();
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
