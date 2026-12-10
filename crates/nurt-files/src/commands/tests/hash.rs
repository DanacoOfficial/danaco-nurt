// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/commands/tests/hash.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (hash).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::stage::{ArgValue, CancelReason, Limits, StageData};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::vfs::test_path;
use nurt_text::hash::hash_reader;

use super::*;

const SAMPLE_SHA256: &str =
    "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn abs(text: &str) -> AbsPath {
    test_path(text).unwrap()
}

fn with_files(files: &[(&str, &[u8])]) -> TestContext {
    let test = TestContext::new();
    for (path, content) in files {
        test.fs().write_file(&abs(path), content).unwrap();
    }
    test
}

fn paths(items: &[&str]) -> Value {
    Value::List(
        items
            .iter()
            .map(|path| Value::Path(abs(path).to_language_string()))
            .collect(),
    )
}

fn args(path: Option<Value>, algorithm: Option<&str>) -> BoundArgs {
    let mut args = BoundArgs::new(COMMAND);
    if let Some(path) = path {
        args.insert(PATH, ArgValue::Value(path), false);
    }
    if let Some(algorithm) = algorithm {
        args.insert(
            ALGORITHM,
            ArgValue::Value(Value::Enum(algorithm.to_owned())),
            false,
        );
    }
    args
}

fn records(output: StageOutput<'_>) -> Result<Vec<Record>> {
    match output.data {
        StageData::Records(stream) => stream.collect(),
        other => panic!("expected records, got {other:?}"),
    }
}

fn run(ctx: &ExecCtx, args: &BoundArgs, input: StageInput<'_>) -> Result<Vec<Record>> {
    records(Hash.execute(args, input, ctx)?)
}

fn hash_of(record: &Record) -> Option<String> {
    match record.get(HASH_FIELD) {
        Some(Value::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

/// Returns the text of the field `path` of a record.
fn path_of(record: &Record) -> Option<String> {
    match record.get(PATH) {
        Some(Value::Path(text) | Value::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

fn entry_input(paths: &[&str]) -> StageInput<'static> {
    let records = paths
        .iter()
        .map(|path| {
            Record::new(RecordKind::Entry)
                .with("path", Value::Path(abs(path).to_language_string()))
                .with("size", Value::Int(0))
        })
        .collect();
    StageInput::records(RecordStream::from_records(records))
}

#[test]
fn descriptor_registers_source_and_entry_input() {
    let descriptor = Hash.descriptor();
    assert_eq!(descriptor.command, "hash");
    assert!(descriptor.source);
    assert!(descriptor.input.accepts(RecordKind::Entry));
    assert!(!descriptor.input.accepts(RecordKind::Match));
    assert!(Hash.as_read().is_some());
    assert!(Hash.as_effect().is_none());
    assert_eq!(stages().len(), 1);
}

#[test]
fn source_form_returns_the_path_and_the_sha256_by_default() {
    let test = with_files(&[("/data/a.txt", b"abc")]);
    let output = run(
        &test.ctx(),
        &args(Some(paths(&["/data/a.txt"])), None),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(output.len(), 1);
    assert_eq!(hash_of(&output[0]).as_deref(), Some(SAMPLE_SHA256));
    assert_eq!(
        path_of(&output[0]),
        Some(abs("/data/a.txt").to_language_string())
    );
    let mut fields: Vec<&str> = output[0].field_names().collect();
    fields.sort_unstable();
    assert_eq!(fields, [HASH_FIELD, PATH]);
}

#[test]
fn every_algorithm_gives_its_prefix_and_reference_digest() {
    let test = with_files(&[("/data/a.txt", b"abc")]);
    let expected = [
        ("sha256", SAMPLE_SHA256),
        (
            "sha512",
            "sha512:ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
                 2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        ),
        ("sha1", "sha1:a9993e364706816aba3e25717850c26c9cd0d89d"),
        ("md5", "md5:900150983cd24fb0d6963f7d28e17f72"),
        ("crc32", "crc32:352441c2"),
    ];
    for (algorithm, digest) in expected {
        let output = run(
            &test.ctx(),
            &args(Some(paths(&["/data/a.txt"])), Some(algorithm)),
            StageInput::none(),
        )
        .unwrap();
        assert_eq!(hash_of(&output[0]).as_deref(), Some(digest), "{algorithm}");
    }
}

#[test]
fn blake3_matches_the_official_vector_of_empty_input() {
    let test = with_files(&[("/data/empty", b"")]);
    let output = run(
        &test.ctx(),
        &args(Some(paths(&["/data/empty"])), Some("blake3")),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(
        hash_of(&output[0]).as_deref(),
        Some("blake3:af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262")
    );
}

#[test]
fn several_paths_keep_their_order() {
    let test = with_files(&[("/data/b.txt", b"b"), ("/data/a.txt", b"a")]);
    let output = run(
        &test.ctx(),
        &args(Some(paths(&["/data/b.txt", "/data/a.txt"])), None),
        StageInput::none(),
    )
    .unwrap();
    let paths: Vec<Option<String>> = output.iter().map(path_of).collect();
    assert_eq!(
        paths,
        [
            Some(abs("/data/b.txt").to_language_string()),
            Some(abs("/data/a.txt").to_language_string())
        ]
    );
}

#[test]
fn a_single_path_value_is_accepted() {
    let test = with_files(&[("/data/a.txt", b"abc")]);
    let single = Value::Text(abs("/data/a.txt").to_language_string());
    let output = run(&test.ctx(), &args(Some(single), None), StageInput::none()).unwrap();
    assert_eq!(hash_of(&output[0]).as_deref(), Some(SAMPLE_SHA256));
}

#[test]
fn stage_form_sets_the_hash_and_keeps_other_fields() {
    let test = with_files(&[("/data/a.txt", b"abc")]);
    let output = run(
        &test.ctx(),
        &args(None, None),
        entry_input(&["/data/a.txt"]),
    )
    .unwrap();
    assert_eq!(output.len(), 1);
    assert_eq!(hash_of(&output[0]).as_deref(), Some(SAMPLE_SHA256));
    assert_eq!(output[0].get("size"), Some(&Value::Int(0)));
}

#[test]
fn stage_form_passes_directories_through_unchanged() {
    let test = with_files(&[("/data/dir/a.txt", b"abc")]);
    let output = run(
        &test.ctx(),
        &args(None, None),
        entry_input(&["/data/dir", "/data/dir/a.txt"]),
    )
    .unwrap();
    assert_eq!(output.len(), 2);
    assert_eq!(hash_of(&output[0]), None);
    assert_eq!(hash_of(&output[1]).as_deref(), Some(SAMPLE_SHA256));
}

#[test]
fn identical_contents_get_identical_hashes() {
    let test = with_files(&[
        ("/data/a.txt", b"same"),
        ("/data/sub/b.txt", b"same"),
        ("/data/c.txt", b"other"),
    ]);
    let output = run(
        &test.ctx(),
        &args(None, Some("blake3")),
        entry_input(&["/data/a.txt", "/data/sub/b.txt", "/data/c.txt"]),
    )
    .unwrap();
    let hashes: Vec<Option<String>> = output.iter().map(hash_of).collect();
    assert_eq!(hashes[0], hashes[1]);
    assert_ne!(hashes[0], hashes[2]);
}

#[test]
fn source_form_rejects_directories() {
    let test = TestContext::new();
    test.fs().create_dir_all(&abs("/data/dir")).unwrap();
    let error = run(
        &test.ctx(),
        &args(Some(paths(&["/data/dir"])), None),
        StageInput::none(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("not_a_file"));
    assert!(error.message.contains("is a directory"));
}

#[test]
fn links_are_hashed_by_the_content_of_their_target() {
    let test = with_files(&[("/data/a.txt", b"abc")]);
    let link = abs("/data/link");
    test.fs()
        .symlink(abs("/data/a.txt").as_path(), &link)
        .unwrap();
    let output = run(
        &test.ctx(),
        &args(Some(paths(&["/data/link"])), None),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(path_of(&output[0]), Some(link.to_language_string()));
    assert_eq!(hash_of(&output[0]).as_deref(), Some(SAMPLE_SHA256));
}

#[test]
fn missing_files_fail_with_not_found() {
    let test = TestContext::new();
    let error = run(
        &test.ctx(),
        &args(Some(paths(&["/data/none.txt"])), None),
        StageInput::none(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
}

#[test]
fn invalid_algorithms_are_rejected() {
    let test = with_files(&[("/data/a.txt", b"abc")]);
    let unknown = Hash
        .execute(
            &args(Some(paths(&["/data/a.txt"])), Some("sha3")),
            StageInput::none(),
            &test.ctx(),
        )
        .unwrap_err();
    assert_eq!(unknown.code(), ErrorCode::UnknownValue);
    let mut wrong = args(Some(paths(&["/data/a.txt"])), None);
    wrong.insert(ALGORITHM, ArgValue::Value(Value::Int(1)), false);
    let error = Hash
        .execute(&wrong, StageInput::none(), &test.ctx())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
}

#[test]
fn source_form_needs_a_path() {
    let test = TestContext::new();
    let error = Hash
        .execute(&args(None, None), StageInput::none(), &test.ctx())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::MissingParam);
}

#[test]
fn stage_form_rejects_a_path() {
    let test = with_files(&[("/data/a.txt", b"abc")]);
    let error = Hash
        .execute(
            &args(Some(paths(&["/data/a.txt"])), None),
            entry_input(&["/data/a.txt"]),
            &test.ctx(),
        )
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ParamConflict);
}

#[test]
fn parallel_hashing_keeps_the_input_order() {
    let names: Vec<String> = (0..23).map(|index| format!("/data/f{index:02}")).collect();
    let test = TestContext::new();
    for (index, name) in names.iter().enumerate() {
        test.fs()
            .write_file(&abs(name), index.to_string().as_bytes())
            .unwrap();
    }
    let listed: Vec<&str> = names.iter().map(String::as_str).collect();
    let sequential = run(
        &test.ctx(),
        &args(Some(paths(&listed)), None),
        StageInput::none(),
    )
    .unwrap();
    let limits = Limits {
        threads: 3,
        ..Limits::default()
    };
    let ctx = test.builder().limits(limits).build();
    let parallel = run(&ctx, &args(None, None), entry_input(&listed)).unwrap();
    assert_eq!(parallel.len(), names.len());
    let expected: Vec<Option<String>> = sequential.iter().map(hash_of).collect();
    let actual: Vec<Option<String>> = parallel.iter().map(hash_of).collect();
    assert_eq!(actual, expected);
}

#[test]
fn parallel_hashing_reports_the_first_error_and_stops() {
    let test = with_files(&[("/data/a.txt", b"a")]);
    let limits = Limits {
        threads: 2,
        ..Limits::default()
    };
    let ctx = test.builder().limits(limits).build();
    let given = args(None, None);
    let output = Hash
        .execute(
            &given,
            entry_input(&["/data/a.txt", "/data/none.txt", "/data/a.txt"]),
            &ctx,
        )
        .unwrap();
    let StageData::Records(stream) = output.data else {
        panic!("expected records");
    };
    let items: Vec<Result<Record>> = stream.collect();
    assert_eq!(items.len(), 2);
    assert!(items[0].is_ok());
    assert_eq!(items[1].as_ref().unwrap_err().code(), ErrorCode::NotFound);
}

#[test]
fn content_larger_than_a_chunk_is_hashed_completely() {
    let content: Vec<u8> = (0..(3 * CHUNK_SIZE + 17))
        .map(|index| num_traits::AsPrimitive::<u8>::as_(index % 251))
        .collect();
    let test = with_files(&[("/data/large.bin", &content)]);
    let output = run(
        &test.ctx(),
        &args(Some(paths(&["/data/large.bin"])), Some("sha1")),
        StageInput::none(),
    )
    .unwrap();
    let expected = hash_reader(HashAlgorithm::Sha1, &content[..]).unwrap();
    assert_eq!(hash_of(&output[0]), Some(expected.to_string()));
}

#[test]
fn an_empty_file_with_a_multibyte_name_is_hashed() {
    let name = "/data/pusty \u{142}\u{f3}d\u{17a}.txt";
    let test = with_files(&[(name, b"")]);
    let output = run(
        &test.ctx(),
        &args(Some(paths(&[name])), None),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(
        hash_of(&output[0]).as_deref(),
        Some("sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
    );
    assert_eq!(path_of(&output[0]), Some(abs(name).to_language_string()));
}

#[test]
fn stage_form_fails_for_a_record_of_a_missing_file() {
    let test = TestContext::new();
    let error = run(
        &test.ctx(),
        &args(None, None),
        entry_input(&["/data/none.txt"]),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
}

#[test]
fn cancellation_ends_the_stream_with_an_error() {
    let test = with_files(&[("/data/a.txt", b"abc")]);
    let ctx = test.ctx();
    ctx.cancel().cancel(CancelReason::Requested);
    let error = run(
        &ctx,
        &args(Some(paths(&["/data/a.txt"])), None),
        StageInput::none(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Cancelled);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
