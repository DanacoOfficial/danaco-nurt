// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-ext/src/stage_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (stage_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::{Arc, Mutex};

use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::journal::JournalStore;
use nurt_contracts::stage::{
    BoundArgs, ExecCtx, InputKinds, RecordStream, StageData, StageImpl, StageInput,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::fixtures::begin_request;
use nurt_testkit::vfs::test_path;

use super::{ExtRuntime, ExtensionStage, GuestCall, GuestOutput, PlannedWrite};
use crate::manifest::Manifest;
use crate::store::InstalledExt;

const MANIFEST: &str = r#"
[ext]
name = "acme"
version = "1.0.0"
api = "nurt:ext@1.0"
kind = "wasm"
wasm = "acme.wasm"

[[stage]]
name = "tag"
input = ["item"]

[[stage]]
name = "fix"
input = ["any"]
writes = true

[[stage]]
name = "make"
source = true

[permissions]
write = ["/project"]
"#;

struct Scripted {
    output: GuestOutput,
    seen: Mutex<Vec<String>>,
}

impl ExtRuntime for Scripted {
    fn run(&self, call: GuestCall<'_>, _ctx: &ExecCtx) -> Result<GuestOutput> {
        self.seen.lock().unwrap().push(format!(
            "{} {} {}",
            call.command,
            call.args,
            call.input.len()
        ));
        Ok(self.output.clone())
    }
}

fn extension() -> InstalledExt {
    InstalledExt {
        // The granted directory is `/project` with the root of
        // `nurt_testkit::paths`.
        manifest: Manifest::parse(&MANIFEST.replace(
            "\"/project\"",
            &format!("\"{}\"", nurt_testkit::paths::abs("/project")),
        ))
        .unwrap(),
        dir: "/ext/acme".into(),
    }
}

fn stage(index: usize, output: GuestOutput) -> (ExtensionStage, Arc<Scripted>) {
    let runtime = Arc::new(Scripted {
        output,
        seen: Mutex::new(Vec::new()),
    });
    let extension = extension();
    let stage = ExtensionStage::new(
        &extension,
        &extension.manifest.stage[index],
        runtime.clone(),
    )
    .unwrap();
    (stage, runtime)
}

fn items() -> StageInput<'static> {
    StageInput::records(RecordStream::from_records(vec![
        Record::new(RecordKind::Item).with("name", Value::from("a")),
    ]))
}

#[test]
fn descriptors_follow_the_manifest() {
    let (tag, _) = stage(0, GuestOutput::default());
    let descriptor = tag.descriptor();
    assert_eq!(descriptor.command, "acme.tag");
    assert_eq!(descriptor.input, InputKinds::Only(vec![RecordKind::Item]));
    assert!(tag.as_read().is_some() && tag.as_effect().is_none());
    let (fix, _) = stage(1, GuestOutput::default());
    assert_eq!(fix.descriptor().input, InputKinds::Any);
    assert!(fix.as_read().is_none() && fix.as_effect().is_some());
    let (make, _) = stage(2, GuestOutput::default());
    assert!(make.descriptor().source);
    assert_eq!(make.descriptor().input, InputKinds::None);
    assert_eq!(make.command(), "acme.make");
}

#[test]
fn read_stages_return_the_records_of_the_extension() {
    let output = GuestOutput {
        records: vec![r#"{"kind":"finding","fields":{"line":1}}"#.to_owned()],
        writes: Vec::new(),
    };
    let (tag, runtime) = stage(0, output);
    let context = TestContext::new();
    let ctx = context.ctx();
    let args = BoundArgs::new("acme.tag");
    let result = tag
        .as_read()
        .unwrap()
        .execute(&args, items(), &ctx)
        .unwrap();
    let StageData::Records(stream) = result.data else {
        panic!("records expected");
    };
    let records: Vec<Record> = stream.map(Result::unwrap).collect();
    assert_eq!(records[0].kind, RecordKind::Finding);
    assert_eq!(runtime.seen.lock().unwrap().as_slice(), ["acme.tag {} 1"]);
    let value = tag
        .as_read()
        .unwrap()
        .execute(&args, StageInput::value(Value::from(1_i64)), &ctx);
    assert_eq!(value.unwrap_err().code(), ErrorCode::Type);
}

#[test]
fn invalid_output_and_undeclared_writes_fail_the_stage() {
    let context = TestContext::new();
    let ctx = context.ctx();
    let args = BoundArgs::new("acme.tag");
    let invalid = GuestOutput {
        records: vec!["{}".to_owned()],
        writes: Vec::new(),
    };
    let (tag, _) = stage(0, invalid);
    let error = tag
        .as_read()
        .unwrap()
        .execute(&args, items(), &ctx)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::StageFailed);
    assert!(error.message.contains("invalid record"));
    let writes = GuestOutput {
        records: Vec::new(),
        writes: vec![PlannedWrite {
            path: test_path("/project/a").unwrap(),
            content: Vec::new(),
        }],
    };
    let (tag, _) = stage(0, writes);
    let error = tag
        .as_read()
        .unwrap()
        .execute(&args, items(), &ctx)
        .unwrap_err();
    assert!(error.message.contains("writes = true"));
}

#[test]
fn a_file_written_twice_is_planned_once_with_the_last_content() {
    let context = TestContext::new();
    context
        .fs()
        .create_dir_all(&test_path("/project").unwrap())
        .unwrap();
    let path = test_path("/project/twice.txt").unwrap();
    let output = GuestOutput {
        records: Vec::new(),
        writes: vec![
            PlannedWrite {
                path: path.clone(),
                content: b"first".to_vec(),
            },
            PlannedWrite {
                path: test_path("/project/other.txt").unwrap(),
                content: b"o".to_vec(),
            },
            PlannedWrite {
                path: path.clone(),
                content: b"second".to_vec(),
            },
        ],
    };
    let (fix, _) = stage(1, output);
    let ctx = context.ctx();
    let args = BoundArgs::new("acme.fix");
    let effect = fix.as_effect().unwrap();
    let plan = effect.plan(&args, items(), &ctx).unwrap();
    assert_eq!(plan.changes.len(), 2);
    let mut tx = context.journal().begin(begin_request("acme.fix"));
    effect.apply(&args, plan, tx.as_mut(), &ctx).unwrap();
    tx.commit().unwrap();
    assert_eq!(context.fs().read_file(&path).unwrap(), b"second");
}

#[test]
fn a_write_outside_the_grants_is_refused_when_it_is_applied() {
    let context = TestContext::new();
    let outside = test_path("/secret/key").unwrap();
    let output = GuestOutput {
        records: Vec::new(),
        writes: vec![PlannedWrite {
            path: outside.clone(),
            content: b"x".to_vec(),
        }],
    };
    let (fix, _) = stage(1, output);
    let ctx = context.ctx();
    let args = BoundArgs::new("acme.fix");
    let effect = fix.as_effect().unwrap();
    let plan = effect.plan(&args, items(), &ctx).unwrap();
    let mut tx = context.journal().begin(begin_request("acme.fix"));
    let error = effect.apply(&args, plan, tx.as_mut(), &ctx).err().unwrap();
    assert_eq!(error.code(), ErrorCode::Permission);
    assert!(!context.fs().exists(&outside));
}

#[test]
fn last_write_per_path_keeps_the_order_of_first_writes() {
    let write = |name: &str, content: &str| PlannedWrite {
        path: test_path(name).unwrap(),
        content: content.as_bytes().to_vec(),
    };
    let kept =
        super::last_write_per_path(vec![write("/a", "1"), write("/b", "2"), write("/a", "3")]);
    assert_eq!(kept, [write("/a", "3"), write("/b", "2")]);
    assert!(super::last_write_per_path(Vec::new()).is_empty());
}

#[test]
fn effect_stages_plan_and_apply_writes_through_the_journal() {
    let context = TestContext::new();
    let existing: AbsPath = test_path("/project/old.txt").unwrap();
    context.fs().write_file(&existing, b"old").unwrap();
    let output = GuestOutput {
        records: vec![r#"{"kind":"item","fields":{}}"#.to_owned()],
        writes: vec![
            PlannedWrite {
                path: existing.clone(),
                content: b"new content".to_vec(),
            },
            PlannedWrite {
                path: test_path("/project/new.txt").unwrap(),
                content: b"x".to_vec(),
            },
        ],
    };
    let (fix, _) = stage(1, output);
    let ctx = context.ctx();
    let args = BoundArgs::new("acme.fix");
    let effect = fix.as_effect().unwrap();
    let plan = effect.plan(&args, items(), &ctx).unwrap();
    assert_eq!(plan.changes.len(), 2);
    assert!(plan.bulk);
    assert_eq!(plan.preview.len(), 1);
    assert_eq!(context.fs().read_file(&existing).unwrap(), b"old");

    let mut tx = context.journal().begin(begin_request("acme.fix"));
    let outcome = effect.apply(&args, plan, tx.as_mut(), &ctx).unwrap();
    assert_eq!(outcome.changes.len(), 2);
    tx.commit().unwrap();
    assert_eq!(context.fs().read_file(&existing).unwrap(), b"new content");
    assert_eq!(
        context
            .fs()
            .read_file(&test_path("/project/new.txt").unwrap())
            .unwrap(),
        b"x"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
