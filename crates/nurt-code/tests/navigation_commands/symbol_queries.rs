// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::tests::navigation_commands::symbol_queries
// Responsibility:   Tests of the commands references, hover, implementations, type definition, call hierarchy and code actions.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn references_from_syntax_analysis_carry_roles_in_path_order() {
    let project = Project::new();
    let ctx = plain_context();
    let found = references(
        run(
            &CodeReferences::new(None),
            &references_args(&project, &[]),
            &ctx,
        )
        .unwrap(),
    );
    let expected = vec![
        ("main.py".to_owned(), 1, 20, ReferenceRole::Import),
        ("main.py".to_owned(), 5, 12, ReferenceRole::Reference),
        ("shapes.py".to_owned(), 8, 16, ReferenceRole::Reference),
        ("shapes.py".to_owned(), 11, 5, ReferenceRole::Definition),
        ("shapes.py".to_owned(), 17, 12, ReferenceRole::Reference),
        ("shapes.py".to_owned(), 17, 32, ReferenceRole::Reference),
        (
            "tests/test_shapes.py".to_owned(),
            1,
            20,
            ReferenceRole::Import,
        ),
        (
            "tests/test_shapes.py".to_owned(),
            5,
            12,
            ReferenceRole::Test,
        ),
    ];
    assert_eq!(role_list(&project, &found), expected);
    assert!(
        found
            .iter()
            .all(|item| item.source == SymbolSource::Syntax && item.name == "scale")
    );
    let total = found.iter().find(|item| item.line == 17).unwrap();
    assert_eq!(total.container.as_deref(), None);
    assert_eq!(
        total.text.as_deref(),
        Some("return scale(len(items)) + scale(1)")
    );
    assert_eq!(fallback_details(&ctx).len(), 1);
}

#[test]
pub(super) fn references_of_a_symbol_are_found_from_a_directory_of_the_project() {
    let project = Project::new();
    let ctx = plain_context();
    let by_file = references(
        run(
            &CodeReferences::new(None),
            &references_args(&project, &[]),
            &ctx,
        )
        .unwrap(),
    );
    let by_directory_args = args(
        "code.references",
        &[
            ("path", path_value(&project.path(""))),
            ("symbol", word("scale")),
            ("language", word("python")),
        ],
    );
    let by_directory =
        references(run(&CodeReferences::new(None), &by_directory_args, &ctx).unwrap());
    assert_eq!(
        role_list(&project, &by_directory),
        role_list(&project, &by_file)
    );
    let without_symbol = args(
        "code.references",
        &[
            ("path", path_value(&project.path(""))),
            ("language", word("python")),
        ],
    );
    let error = run(&CodeReferences::new(None), &without_symbol, &ctx)
        .expect_err("a directory needs a symbol");
    assert_eq!(error.code, ErrorCode::MissingParam);
}

#[test]
pub(super) fn references_from_a_directory_detect_the_language_of_each_file() {
    let project = Project::new();
    let ctx = plain_context();
    let by_file = references(
        run(
            &CodeReferences::new(None),
            &references_args(&project, &[]),
            &ctx,
        )
        .unwrap(),
    );
    let detected_args = args(
        "code.references",
        &[
            ("path", path_value(&project.path(""))),
            ("symbol", word("scale")),
        ],
    );
    let detected = references(run(&CodeReferences::new(None), &detected_args, &ctx).unwrap());
    assert_eq!(
        role_list(&project, &detected),
        role_list(&project, &by_file)
    );
    std::fs::create_dir_all(project.path("notes")).unwrap();
    std::fs::write(project.path("notes/scale.unknown-extension"), "scale").unwrap();
    let unknown_args = args(
        "code.references",
        &[
            ("path", path_value(&project.path("notes"))),
            ("symbol", word("scale")),
        ],
    );
    let error = run(&CodeReferences::new(None), &unknown_args, &ctx)
        .expect_err("a directory without a known language has nothing to search");
    assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
}

pub(super) fn context_with_config(config: Config) -> ExecCtx {
    ExecCtx::builder(Arc::new(TestClock), Arc::new(TestHost::new()))
        .fs(Arc::new(StdFs))
        .services(Arc::new(Services::new().with_code(Arc::new(PyCode))))
        .config(Arc::new(config))
        .options(Arc::new(RequestOptions::default()))
        .build()
}

pub(super) fn unavailable_source_notes(ctx: &ExecCtx) -> Vec<String> {
    ctx.take_notes()
        .into_iter()
        .filter(|entry| entry.code == Notable::SourceUnavailable)
        .map(|entry| entry.detail.unwrap_or_default())
        .collect()
}

#[test]
pub(super) fn project_listing_cut_by_the_file_limit_is_noted() {
    let project = Project::new();
    let mut config = Config::default();
    config.code.index_max_files = 2;
    let ctx = context_with_config(config);
    let found = references(
        run(
            &CodeReferences::new(None),
            &references_args(&project, &[]),
            &ctx,
        )
        .unwrap(),
    );
    assert!(!found.is_empty());
    let notes = unavailable_source_notes(&ctx);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("code.index_max_files (2)"), "{notes:?}");
    let complete = plain_context();
    run(
        &CodeReferences::new(None),
        &references_args(&project, &[]),
        &complete,
    )
    .unwrap();
    assert!(unavailable_source_notes(&complete).is_empty());
}

#[test]
pub(super) fn references_leave_out_the_definition_on_request() {
    let project = Project::new();
    let found = references(
        run(
            &CodeReferences::new(None),
            &references_args(&project, &[("include_definition", Value::Bool(false))]),
            &plain_context(),
        )
        .unwrap(),
    );
    assert_eq!(found.len(), 7);
    assert!(
        found
            .iter()
            .all(|item| item.role != ReferenceRole::Definition)
    );
}

#[test]
pub(super) fn references_with_file_scope_stay_in_the_target_file() {
    let project = Project::new();
    let found = references(
        run(
            &CodeReferences::new(None),
            &references_args(&project, &[("scope", word("file"))]),
            &plain_context(),
        )
        .unwrap(),
    );
    let lines: Vec<(u64, u64)> = found.iter().map(|item| (item.line, item.column)).collect();
    assert_eq!(lines, vec![(8, 16), (11, 5), (17, 12), (17, 32)]);
    let error = failure(run(
        &CodeReferences::new(None),
        &references_args(&project, &[("scope", word("everywhere"))]),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

#[test]
pub(super) fn references_from_the_server_are_classified_and_deduplicated() {
    let project = Project::new();
    let main = project.path("main.py");
    let shapes = project.path("shapes.py");
    let test = project.path("tests/test_shapes.py");
    let script = Script {
        references: Ok(vec![
            location(&test, 5, 12, 5),
            location(&shapes, 11, 5, 5),
            location(&main, 1, 20, 5),
            location(&shapes, 8, 16, 5),
            location(&shapes, 8, 16, 5),
        ]),
        ..Script::unavailable()
    }
    .shared();
    let found = references(
        run(
            &CodeReferences::new(Some(script)),
            &references_args(&project, &[]),
            &plain_context(),
        )
        .unwrap(),
    );
    assert_eq!(
        role_list(&project, &found),
        vec![
            ("main.py".to_owned(), 1, 20, ReferenceRole::Import),
            ("shapes.py".to_owned(), 8, 16, ReferenceRole::Reference),
            ("shapes.py".to_owned(), 11, 5, ReferenceRole::Definition),
            (
                "tests/test_shapes.py".to_owned(),
                5,
                12,
                ReferenceRole::Test
            ),
        ]
    );
    assert!(found.iter().all(|item| item.source == SymbolSource::Lsp));
    assert_eq!(found[1].container.as_deref(), Some("Circle.area"));
    assert_eq!(found[3].container.as_deref(), Some("test_scale"));
}

#[test]
pub(super) fn references_in_stage_form_take_symbol_records_as_targets() {
    let project = Project::new();
    let ctx = plain_context();
    let definitions = run(
        &CodeDefinition::new(None),
        &definition_args(
            &project,
            "shapes.py",
            &[("symbol", word("total")), ("source", word("syntax"))],
        ),
        &ctx,
    )
    .unwrap();
    assert_eq!(definitions.len(), 1);
    let input = StageInput::records(RecordStream::from_records(definitions));
    let found = references(
        run_with(
            &CodeReferences::new(None),
            &args("code.references", &[("source", word("syntax"))]),
            input,
            &ctx,
        )
        .unwrap(),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].role, ReferenceRole::Definition);
    assert_eq!(found[0].name, "total");
}

pub(super) fn hover_args(project: &Project, extra: &[(&str, Value)]) -> BoundArgs {
    let mut pairs = vec![
        ("path", path_value(&project.path("main.py"))),
        ("line", Value::Int(5)),
        ("column", Value::Int(12)),
    ];
    pairs.extend(extra.iter().cloned());
    args("code.hover", &pairs)
}

pub(super) const HOVER_TEXT: &str = "```python\ndef scale(\n    value,\n) -> int\n```\n---\nDouble the value. Used by total and run.";

#[test]
pub(super) fn hover_shortens_the_server_answer_to_signature_and_first_sentence() {
    let project = Project::new();
    let script = Script {
        hover: Ok(Some(HoverInfo {
            contents: HOVER_TEXT.to_owned(),
            range: None,
        })),
        ..Script::unavailable()
    }
    .shared();
    let records = run(
        &CodeHover::new(Some(script)),
        &hover_args(&project, &[]),
        &plain_context(),
    )
    .unwrap();
    let hover = Hover::try_from(records.into_iter().next().unwrap()).unwrap();
    assert_eq!(hover.source, SymbolSource::Lsp);
    assert_eq!(hover.signature.as_deref(), Some("def scale(value) -> int"));
    assert_eq!(hover.documentation.as_deref(), Some("Double the value."));
    assert_eq!((hover.line, hover.column), (5, 12));
}

#[test]
pub(super) fn hover_with_detailed_verbosity_keeps_the_whole_answer() {
    let project = Project::new();
    let script = Script {
        hover: Ok(Some(HoverInfo {
            contents: HOVER_TEXT.to_owned(),
            range: None,
        })),
        ..Script::unavailable()
    }
    .shared();
    let ctx = context(RequestOptions {
        verbosity: Some(Verbosity::Detailed),
        ..RequestOptions::default()
    });
    let records = run(
        &CodeHover::new(Some(script)),
        &hover_args(&project, &[]),
        &ctx,
    )
    .unwrap();
    let hover = Hover::try_from(records.into_iter().next().unwrap()).unwrap();
    assert_eq!(hover.signature.as_deref(), Some("def scale(value) -> int"));
    assert_eq!(hover.documentation.as_deref(), Some(HOVER_TEXT));
}

#[test]
pub(super) fn hover_from_syntax_reads_the_docstring_of_the_definition() {
    let project = Project::new();
    let ctx = plain_context();
    let records = run(
        &CodeHover::new(Some(Script::unavailable().shared())),
        &hover_args(&project, &[]),
        &ctx,
    )
    .unwrap();
    let hover = Hover::try_from(records.into_iter().next().unwrap()).unwrap();
    assert_eq!(hover.source, SymbolSource::Syntax);
    assert_eq!(hover.signature.as_deref(), Some("def scale(value)"));
    assert_eq!(hover.documentation.as_deref(), Some("Double the value."));
    assert_eq!(fallback_details(&ctx).len(), 1);
}

#[test]
pub(super) fn hover_without_server_information_falls_back_or_stays_empty_under_lsp() {
    let project = Project::new();
    let script = Script {
        hover: Ok(None),
        ..Script::unavailable()
    }
    .shared();
    let ctx = plain_context();
    let records = run(
        &CodeHover::new(Some(script.clone())),
        &hover_args(&project, &[]),
        &ctx,
    )
    .unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(
        fallback_details(&ctx),
        vec!["the language server has no information".to_owned()]
    );
    let records = run(
        &CodeHover::new(Some(script)),
        &hover_args(&project, &[("source", word("lsp"))]),
        &plain_context(),
    )
    .unwrap();
    assert!(records.is_empty());
}

#[test]
pub(super) fn hover_without_a_code_block_takes_the_first_line_as_the_signature() {
    let project = Project::new();
    let script = Script {
        hover: Ok(Some(HoverInfo {
            contents: "\n  def scale(value)  \n\nDouble the value.\nUsed by total.".to_owned(),
            range: None,
        })),
        ..Script::unavailable()
    }
    .shared();
    let records = run(
        &CodeHover::new(Some(script)),
        &hover_args(&project, &[]),
        &plain_context(),
    )
    .unwrap();
    let hover = Hover::try_from(records.into_iter().next().unwrap()).unwrap();
    assert_eq!(hover.signature.as_deref(), Some("def scale(value)"));
    assert_eq!(hover.documentation.as_deref(), Some("Double the value."));
}

/// Module whose function is documented by the comment lines above it.
pub(super) const GEOMETRY: &str = "LIMIT = 3
# Triple the value. Kept for older callers.
# Prefer scale.
def triple(value):
    return value * 3


def use():
    return triple(2)
";

#[test]
pub(super) fn hover_from_syntax_reads_the_comment_above_the_definition() {
    let project = Project::new();
    let geometry = project.path("geometry.py");
    std::fs::write(&geometry, GEOMETRY).unwrap();
    let ctx = plain_context();
    let records = run(
        &CodeHover::new(None),
        &args(
            "code.hover",
            &[
                ("path", path_value(&geometry)),
                ("line", Value::Int(9)),
                ("column", Value::Int(13)),
            ],
        ),
        &ctx,
    )
    .unwrap();
    let hover = Hover::try_from(records.into_iter().next().unwrap()).unwrap();
    assert_eq!(hover.source, SymbolSource::Syntax);
    assert_eq!(hover.signature.as_deref(), Some("def triple(value)"));
    assert_eq!(hover.documentation.as_deref(), Some("Triple the value."));
}

#[test]
pub(super) fn hover_from_syntax_does_not_take_attributes_or_directives_as_documentation() {
    let project = Project::new();
    let geometry = project.path("geometry.py");
    for above in ["#[derive(Debug)]", "#include <stdio.h>"] {
        std::fs::write(
            &geometry,
            format!("# Real note.\n{above}\ndef triple(value):\n    return value * 3\n"),
        )
        .unwrap();
        let records = run(
            &CodeHover::new(None),
            &args(
                "code.hover",
                &[("path", path_value(&geometry)), ("symbol", word("triple"))],
            ),
            &plain_context(),
        )
        .unwrap();
        let hover = Hover::try_from(records.into_iter().next().unwrap()).unwrap();
        assert_eq!(hover.documentation, None, "{above}");
    }
}

#[test]
pub(super) fn hover_from_syntax_without_documentation_has_only_the_signature() {
    let project = Project::new();
    let records = run(
        &CodeHover::new(None),
        &args(
            "code.hover",
            &[
                ("path", path_value(&project.path("shapes.py"))),
                ("symbol", word("Circle")),
            ],
        ),
        &plain_context(),
    )
    .unwrap();
    let hover = Hover::try_from(records.into_iter().next().unwrap()).unwrap();
    assert_eq!(hover.signature.as_deref(), Some("class Circle(Shape)"));
    assert_eq!(hover.documentation, None);
}

#[test]
pub(super) fn hover_text_helpers_keep_decimal_points_and_drop_trailing_commas() {
    use nurt_code::commands::hover::{first_sentence, flat_signature, shorten_hover};

    assert_eq!(
        first_sentence("Version 1.5 is used.\nNext sentence."),
        "Version 1.5 is used."
    );
    assert_eq!(first_sentence("Is it done? Yes."), "Is it done?");
    assert_eq!(
        flat_signature("fn area(\n    shape: &Shape,\n    scale: f64,\n) -> f64"),
        "fn area(shape: &Shape, scale: f64) -> f64"
    );
    assert_eq!(flat_signature("\n\n"), "");
    assert_eq!(shorten_hover(""), (String::new(), String::new()));
    let (signature, documentation) = shorten_hover("```rust\nfn area()\n```\n***\nArea.");
    assert_eq!(signature, "fn area()");
    assert_eq!(documentation, "Area.");
}

pub(super) fn shape_args(command: &str, project: &Project, extra: &[(&str, Value)]) -> BoundArgs {
    let mut pairs = vec![
        ("path", path_value(&project.path("shapes.py"))),
        ("symbol", word("Shape")),
    ];
    pairs.extend(extra.iter().cloned());
    args(command, &pairs)
}

#[test]
pub(super) fn implementations_from_syntax_list_derived_classes() {
    let project = Project::new();
    let ctx = plain_context();
    let found = symbols(
        run(
            &CodeImplementations::new(Some(Script::unavailable().shared())),
            &shape_args("code.implementations", &project, &[]),
            &ctx,
        )
        .unwrap(),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Circle");
    assert_eq!(found[0].kind, RecordKind::Class);
    assert_eq!(found[0].source, SymbolSource::Syntax);
    assert_eq!((found[0].line, found[0].column), (6, 7));
    assert_eq!(fallback_details(&ctx).len(), 1);
}

#[test]
pub(super) fn implementations_answer_from_the_server() {
    let project = Project::new();
    let shapes = project.path("shapes.py");
    let script = Script {
        implementations: Ok(vec![location(&shapes, 6, 7, 6)]),
        ..Script::unavailable()
    }
    .shared();
    let found = symbols(
        run(
            &CodeImplementations::new(Some(script)),
            &shape_args("code.implementations", &project, &[]),
            &plain_context(),
        )
        .unwrap(),
    );
    assert_eq!(found[0].name, "Circle");
    assert_eq!(found[0].source, SymbolSource::Lsp);
}

#[test]
pub(super) fn type_definition_needs_a_language_server() {
    let project = Project::new();
    let error = failure(run(
        &CodeTypeDefinition::new(None),
        &shape_args("code.type_definition", &project, &[]),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    let script = Script {
        type_definition: Ok(Vec::new()),
        ..Script::unavailable()
    }
    .shared();
    let error = failure(run(
        &CodeTypeDefinition::new(Some(script)),
        &shape_args(
            "code.type_definition",
            &project,
            &[("source", word("syntax"))],
        ),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    let error = failure(run(
        &CodeTypeDefinition::new(Some(Script::unavailable().shared())),
        &shape_args("code.type_definition", &project, &[]),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
}

#[test]
pub(super) fn type_definition_answers_from_the_server() {
    let project = Project::new();
    let shapes = project.path("shapes.py");
    let script = Script {
        type_definition: Ok(vec![location(&shapes, 1, 7, 5)]),
        ..Script::unavailable()
    }
    .shared();
    let found = symbols(
        run(
            &CodeTypeDefinition::new(Some(script)),
            &args(
                "code.type_definition",
                &[
                    ("path", path_value(&project.path("main.py"))),
                    ("line", Value::Int(5)),
                    ("column", Value::Int(12)),
                ],
            ),
            &plain_context(),
        )
        .unwrap(),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Shape");
    assert_eq!(found[0].kind, RecordKind::Class);
    assert_eq!(found[0].source, SymbolSource::Lsp);
}

pub(super) fn call_texts(project: &Project, found: &[Reference]) -> Vec<(String, u64, String)> {
    found
        .iter()
        .map(|item| {
            (
                project.relative(item.path.as_str()),
                item.line,
                item.text.clone().unwrap_or_default(),
            )
        })
        .collect()
}

#[test]
pub(super) fn call_hierarchy_from_syntax_lists_callers_with_multiplicity() {
    let project = Project::new();
    let found = references(
        run(
            &CodeCallHierarchy::new(None),
            &args(
                "code.call_hierarchy",
                &[
                    ("path", path_value(&project.path("shapes.py"))),
                    ("symbol", word("scale")),
                    ("direction", word("incoming")),
                ],
            ),
            &plain_context(),
        )
        .unwrap(),
    );
    assert_eq!(
        call_texts(&project, &found),
        vec![
            ("main.py".to_owned(), 4, "<- function run".to_owned()),
            (
                "shapes.py".to_owned(),
                7,
                "<- method Circle.area".to_owned()
            ),
            (
                "shapes.py".to_owned(),
                16,
                "<- function total x2".to_owned()
            ),
            (
                "tests/test_shapes.py".to_owned(),
                4,
                "<- function test_scale".to_owned()
            ),
        ]
    );
    assert!(found.iter().all(|item| item.source == SymbolSource::Syntax));
}

#[test]
pub(super) fn call_hierarchy_from_syntax_lists_callees_of_the_body() {
    let project = Project::new();
    let found = references(
        run(
            &CodeCallHierarchy::new(None),
            &args(
                "code.call_hierarchy",
                &[
                    ("path", path_value(&project.path("shapes.py"))),
                    ("symbol", word("total")),
                    ("direction", word("outgoing")),
                ],
            ),
            &plain_context(),
        )
        .unwrap(),
    );
    assert_eq!(
        call_texts(&project, &found),
        vec![(
            "shapes.py".to_owned(),
            11,
            "-> function scale x2".to_owned()
        )]
    );
}

#[test]
pub(super) fn call_hierarchy_from_the_server_keeps_direction_and_call_count() {
    let project = Project::new();
    let main = project.path("main.py");
    let shapes = project.path("shapes.py");
    let edge = |direction, name: &str, path: &Path, line, calls| CallEdge {
        direction,
        symbol: SemanticSymbol {
            name: name.to_owned(),
            kind: RecordKind::Function,
            container: None,
            depth: 0,
            location: location(path, line, 1, 10),
            name_position: position(line, 5),
            detail: None,
        },
        calls,
    };
    let script = Script {
        calls: Ok(vec![
            edge(
                CallDirection::Incoming,
                "run",
                &main,
                4,
                vec![location(&main, 5, 12, 5), location(&main, 5, 20, 5)],
            ),
            edge(CallDirection::Outgoing, "helper", &shapes, 11, Vec::new()),
        ]),
        ..Script::unavailable()
    }
    .shared();
    let found = references(
        run(
            &CodeCallHierarchy::new(Some(script.clone())),
            &args(
                "code.call_hierarchy",
                &[
                    ("path", path_value(&project.path("shapes.py"))),
                    ("symbol", word("scale")),
                ],
            ),
            &plain_context(),
        )
        .unwrap(),
    );
    assert_eq!(
        call_texts(&project, &found),
        vec![
            ("main.py".to_owned(), 4, "<- function run x2".to_owned()),
            ("shapes.py".to_owned(), 11, "-> function helper".to_owned()),
        ]
    );
    assert!(found.iter().all(|item| item.source == SymbolSource::Lsp));
    assert_eq!(
        *script.asked_directions.lock().unwrap(),
        vec![CallDirection::Both]
    );
}

#[test]
pub(super) fn call_hierarchy_rejects_an_unknown_direction() {
    let project = Project::new();
    let error = failure(run(
        &CodeCallHierarchy::new(None),
        &args(
            "code.call_hierarchy",
            &[
                ("path", path_value(&project.path("shapes.py"))),
                ("symbol", word("scale")),
                ("direction", word("sideways")),
            ],
        ),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

pub(super) fn actions_args(project: &Project, extra: &[(&str, Value)]) -> BoundArgs {
    let mut pairs = vec![
        ("path", path_value(&project.path("shapes.py"))),
        ("line", Value::Int(16)),
    ];
    pairs.extend(extra.iter().cloned());
    args("code.actions", &pairs)
}

#[test]
pub(super) fn actions_list_the_server_actions_for_a_line_range() {
    let project = Project::new();
    let script = Script {
        actions: Ok(vec![
            CodeActionInfo {
                title: "Extract function".to_owned(),
                kind: Some("refactor.extract".to_owned()),
                preferred: false,
                edit: None,
                command: None,
            },
            CodeActionInfo {
                title: "Organize imports".to_owned(),
                kind: None,
                preferred: true,
                edit: None,
                command: Some("organize".to_owned()),
            },
        ]),
        ..Script::unavailable()
    }
    .shared();
    let records = run(
        &CodeActions::new(Some(script.clone())),
        &actions_args(&project, &[("end_line", Value::Int(17))]),
        &plain_context(),
    )
    .unwrap();
    let found: Vec<CodeAction> = records
        .into_iter()
        .map(|record| CodeAction::try_from(record).unwrap())
        .collect();
    let listed: Vec<(&str, Option<&str>, u64, Option<u64>)> = found
        .iter()
        .map(|action| {
            (
                action.title.as_str(),
                action.kind.as_deref(),
                action.line,
                action.end_line,
            )
        })
        .collect();
    assert_eq!(
        listed,
        vec![
            ("Extract function", Some("refactor.extract"), 16, Some(17)),
            ("Organize imports", Some("command"), 16, Some(17)),
        ]
    );
    let range = script.asked_ranges.lock().unwrap()[0].clone();
    assert_eq!(
        (range.start, range.end),
        (position(16, 1), position(17, 40))
    );
}

#[test]
pub(super) fn actions_need_a_language_server_and_an_ordered_range() {
    let project = Project::new();
    let error = failure(run(
        &CodeActions::new(None),
        &actions_args(&project, &[]),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    let script = Script {
        actions: Ok(Vec::new()),
        ..Script::unavailable()
    }
    .shared();
    let error = failure(run(
        &CodeActions::new(Some(script.clone())),
        &actions_args(&project, &[("end_line", Value::Int(3))]),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    let error = failure(run(
        &CodeActions::new(Some(script)),
        &actions_args(&project, &[("end_line", Value::Int(90))]),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

pub(super) fn diagnostic(
    line: u32,
    severity: DiagnosticSeverity,
    message: &str,
) -> SemanticDiagnostic {
    SemanticDiagnostic {
        range: Location {
            path: PathBuf::new(),
            start: position(line, 1),
            end: position(line, 4),
        },
        severity,
        message: message.to_owned(),
        code: None,
        source: Some("pyright".to_owned()),
        related: Vec::new(),
    }
}

pub(super) fn diagnostics(records: Vec<Record>) -> Vec<Diagnostic> {
    records
        .into_iter()
        .map(|record| Diagnostic::try_from(record).unwrap())
        .collect()
}

#[test]
pub(super) fn diagnostics_from_the_server_are_filtered_ordered_and_deduplicated() {
    let project = Project::new();
    let script = Script {
        diagnostics: Ok(vec![
            diagnostic(2, DiagnosticSeverity::Hint, "unused parameter"),
            diagnostic(3, DiagnosticSeverity::Warning, "constant return"),
            diagnostic(8, DiagnosticSeverity::Error, "scale is not defined"),
            diagnostic(8, DiagnosticSeverity::Error, "scale is not defined"),
        ]),
        ..Script::unavailable()
    }
    .shared();
    let found = diagnostics(
        run(
            &CodeDiagnostics::new(Some(script), None),
            &args(
                "code.diagnostics",
                &[
                    ("path", path_value(&project.path("shapes.py"))),
                    ("severity", word("warning")),
                ],
            ),
            &plain_context(),
        )
        .unwrap(),
    );
    let listed: Vec<(u64, DiagnosticSeverity, &str)> = found
        .iter()
        .map(|item| (item.line, item.severity, item.message.as_str()))
        .collect();
    assert_eq!(
        listed,
        vec![
            (8, DiagnosticSeverity::Error, "scale is not defined"),
            (3, DiagnosticSeverity::Warning, "constant return"),
        ]
    );
    assert!(found.iter().all(|item| item.source == "pyright"));
    assert_eq!(found[0].language.as_deref(), Some("python"));
}

#[test]
pub(super) fn diagnostics_of_a_directory_fall_back_to_syntax_with_one_note_per_cause() {
    let project = Project::new();
    std::fs::write(project.path("broken.py"), "def broken(:\n    return 1\n").unwrap();
    let script = Script::unavailable().shared();
    let ctx = plain_context();
    let found = diagnostics(
        run(
            &CodeDiagnostics::new(Some(script.clone()), None),
            &args("code.diagnostics", &[("path", path_value(&project.root))]),
            &ctx,
        )
        .unwrap(),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(project.relative(found[0].path.as_str()), "broken.py");
    assert_eq!(found[0].source, "syntax");
    assert_eq!(found[0].severity, DiagnosticSeverity::Error);
    assert_eq!(script.asked_paths.lock().unwrap().len(), 4);
    assert_eq!(fallback_details(&ctx).len(), 1);
}

/// A server that was asked and gave no answer leaves a warning that the
/// result holds syntax diagnostics only; an unavailable server stays a notice.
#[test]
pub(super) fn diagnostics_of_a_server_that_gave_no_answer_leave_a_warning() {
    let project = Project::new();
    let mut script = Script::unavailable();
    script.diagnostics = Err(SemanticError::new(
        SemanticErrorKind::TimedOut,
        "pyright-langserver did not answer",
    ));
    let ctx = plain_context();
    let found = diagnostics(
        run(
            &CodeDiagnostics::new(Some(script.shared()), None),
            &args("code.diagnostics", &[("path", path_value(&project.root))]),
            &ctx,
        )
        .unwrap(),
    );
    assert!(found.is_empty());
    let notes: Vec<_> = ctx
        .take_notes()
        .into_iter()
        .filter(|entry| entry.code == Notable::SemanticFallback)
        .collect();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].severity, nurt_contracts::report::Severity::Warning);
    let detail = notes[0].detail.clone().unwrap_or_default();
    assert!(detail.contains("gave no answer"), "{detail}");
}

#[test]
pub(super) fn diagnostics_with_changed_check_only_changed_files() {
    let project = Project::new();
    let git = Arc::new(FixedGit {
        root: project.root.clone(),
        changed: vec![
            "main.py".to_owned(),
            "removed.py".to_owned(),
            "notes.txt".to_owned(),
        ],
    });
    std::fs::write(project.path("notes.txt"), "plain text\n").unwrap();
    let script = Script {
        diagnostics: Ok(vec![diagnostic(
            5,
            DiagnosticSeverity::Info,
            "call result unused",
        )]),
        ..Script::unavailable()
    }
    .shared();
    let found = diagnostics(
        run(
            &CodeDiagnostics::new(Some(script.clone()), Some(git)),
            &args(
                "code.diagnostics",
                &[
                    ("path", Value::List(vec![path_value(&project.root)])),
                    ("changed", Value::Bool(true)),
                ],
            ),
            &plain_context(),
        )
        .unwrap(),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(project.relative(found[0].path.as_str()), "main.py");
    assert_eq!(
        *script.asked_paths.lock().unwrap(),
        vec![project.path("main.py")]
    );
}

#[test]
pub(super) fn listing_a_directory_stops_when_the_execution_is_cancelled() {
    let project = Project::new();
    let empty = project.path("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let ctx = plain_context();
    ctx.cancel().cancel(CancelReason::Timeout);
    let error = failure(run(
        &CodeDiagnostics::new(None, None),
        &args("code.diagnostics", &[("path", path_value(&empty))]),
        &ctx,
    ));
    assert!(
        matches!(error.code(), ErrorCode::Cancelled | ErrorCode::Timeout),
        "{error:?}"
    );
}

#[test]
pub(super) fn diagnostics_with_changed_need_the_repository_service() {
    let project = Project::new();
    let error = failure(run(
        &CodeDiagnostics::new(None, None),
        &args(
            "code.diagnostics",
            &[
                ("path", path_value(&project.root)),
                ("changed", Value::Bool(true)),
            ],
        ),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
}

#[test]
pub(super) fn diagnostics_need_a_path_or_changed_and_a_known_severity() {
    let project = Project::new();
    let error = failure(run(
        &CodeDiagnostics::new(None, None),
        &args("code.diagnostics", &[]),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::MissingParam);
    let error = failure(run(
        &CodeDiagnostics::new(None, None),
        &args(
            "code.diagnostics",
            &[
                ("path", path_value(&project.root)),
                ("severity", word("fatal")),
            ],
        ),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

#[test]
pub(super) fn diagnostics_under_source_lsp_report_the_server_failure() {
    let project = Project::new();
    let script = Script {
        diagnostics: Err(SemanticError::new(
            SemanticErrorKind::Failed,
            "the server ended",
        )),
        ..Script::unavailable()
    }
    .shared();
    let error = failure(run(
        &CodeDiagnostics::new(Some(script), None),
        &args(
            "code.diagnostics",
            &[
                ("path", path_value(&project.path("main.py"))),
                ("source", word("lsp")),
            ],
        ),
        &plain_context(),
    ));
    assert_eq!(error.code(), ErrorCode::ExternalFailed);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
