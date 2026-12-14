// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::pipe::tests
// Responsibility:   Tests of byte pipes between programs, exit codes of their programs and redirections.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of byte pipes between programs, exit codes of their programs and
//! redirections.
//!
//! The programs are modes of the `proc_fixture` example. Change detection is
//! switched off, so the tests do not need a file system layer; the files that
//! a redirection writes are read directly.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::config::Config;
use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::record::Exec;
use nurt_contracts::stage::{
    ArgValue, BoundArgs, EffectStage, ExecCtx, RecordStream, StageData, StageInput,
};
use nurt_contracts::value::{self, Fields, Record, RecordKind, Value};

use crate::iface::RunHost;
use crate::spawn::testing::{DirectRunHost, HostMode, NullTx, TestClock, TestHost, fixture_path};
use crate::stage::run::RunStage;

/// Bytes of the stream of the test of bounded memory: one gibibyte.
const STREAM_BYTES: u64 = 1 << 30;

/// Largest growth of the resident memory of the test process while the
/// stream flows: the programs pass one gibibyte through channels of a few
/// chunks, so anything near the size of the stream is a defect.
#[cfg(target_os = "linux")]
const MEMORY_THRESHOLD_BYTES: u64 = 128 << 20;

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn context(state: &Path) -> ExecCtx {
    ExecCtx::builder(Arc::new(TestClock::new()), Arc::new(TestHost::current(&[])))
        .state_dir(state.to_path_buf())
        .config(Arc::new(Config::default()))
        .options(Arc::new(RequestOptions::default()))
        .build()
}

/// The command of one program: the fixture, its mode and the arguments.
fn program(mode: &str, args: &[&str]) -> Value {
    let mut items = vec![text(&fixture_path().to_string_lossy()), text(mode)];
    items.extend(args.iter().map(|argument| text(argument)));
    Value::List(items)
}

/// Arguments of a call that runs in `cwd` without change detection and
/// within a time limit.
fn call(cwd: &Path, command: Value) -> BoundArgs {
    BoundArgs::new("run")
        .with("command", ArgValue::Value(command), false)
        .with(
            "cwd",
            ArgValue::Value(Value::Path(cwd.to_string_lossy().into_owned())),
            false,
        )
        .with("track_changes", ArgValue::Value(text("none")), false)
        .with(
            "timeout",
            ArgValue::Value(Value::Duration(value::Duration::from_millis(120_000))),
            false,
        )
}

/// A chain of programs: the first one is the command, the others are the
/// maps of the parameter `pipe`.
fn chain(cwd: &Path, first: Value, later: Vec<Value>) -> BoundArgs {
    let maps = later
        .into_iter()
        .map(|command| {
            let fields: Fields = [("command".to_owned(), command)].into_iter().collect();
            Value::Map(fields)
        })
        .collect();
    call(cwd, first).with("pipe", ArgValue::Value(Value::List(maps)), false)
}

/// A list of commands: every program has the parameters of the call.
fn lists(cwd: &Path, commands: Vec<Value>) -> BoundArgs {
    call(cwd, Value::List(commands))
}

fn execute(args: &BoundArgs, input: StageInput<'_>, ctx: &ExecCtx) -> Result<Exec> {
    let host = DirectRunHost::new(HostMode::Run);
    let stage = RunStage::with_host(host as Arc<dyn RunHost>);
    let plan = stage.plan(args, input, ctx)?;
    let mut tx = NullTx::default();
    let outcome = stage.apply(args, plan, &mut tx, ctx)?;
    let StageData::Records(stream) = outcome.output.data else {
        panic!("a pipe returns records");
    };
    let record = stream.map(|record| record.unwrap()).next().unwrap();
    Ok(Exec::try_from(record).unwrap())
}

fn run_pipe(args: &BoundArgs, ctx: &ExecCtx) -> Exec {
    execute(args, StageInput::none(), ctx).unwrap()
}

fn error_code(args: &BoundArgs, ctx: &ExecCtx) -> ErrorCode {
    execute(args, StageInput::none(), ctx).unwrap_err().code()
}

mod connecting {
    use super::*;

    #[test]
    fn a_list_of_commands_passes_the_bytes_of_one_program_to_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = lists(
            dir.path(),
            vec![
                program("emit-bytes", &["200000"]),
                program("count-input", &[]),
            ],
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(exec.stdout.trim(), "200000");
        assert_eq!(exec.exit_code, 0);
        assert_eq!(exec.pipe_status, Some(vec![0, 0]));
        let stages = exec.stages.unwrap();
        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0].stdout_bytes, 200_000);
        assert_eq!(stages[1].no, 2);
    }

    #[test]
    fn a_chain_of_programs_does_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = chain(
            dir.path(),
            program("emit-bytes", &["1000"]),
            vec![program("count-input", &[])],
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(exec.stdout.trim(), "1000");
        assert_eq!(exec.pipe_status, Some(vec![0, 0]));
    }

    #[test]
    fn three_programs_run_at_the_same_time() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = lists(
            dir.path(),
            vec![
                program("emit-bytes", &["300000"]),
                program("copy-input", &[]),
                program("count-input", &[]),
            ],
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(exec.stdout.trim(), "300000");
        assert_eq!(exec.pipe_status, Some(vec![0, 0, 0]));
    }

    #[test]
    fn records_are_written_to_the_input_of_the_first_program() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = chain(
            dir.path(),
            program("copy-input", &[]),
            vec![program("count-input", &[])],
        )
        .with(
            "input",
            ArgValue::Value(Value::Enum("stdin".to_owned())),
            false,
        );
        let records: Vec<Record> = ["a", "bb"]
            .iter()
            .map(|line| Record::new(RecordKind::Line).with("text", text(line)))
            .collect();
        let input = StageInput::records(RecordStream::from_records(records));
        let exec = execute(&args, input, &context(state.path())).unwrap();
        assert_eq!(exec.stdout.trim(), "5");
    }
}

mod verdict {
    use super::*;

    fn failing_then_counting(dir: &Path) -> BoundArgs {
        lists(
            dir,
            vec![program("exit-with", &["3"]), program("count-input", &[])],
        )
    }

    #[test]
    fn the_status_of_every_program_is_in_the_result() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let exec = run_pipe(&failing_then_counting(dir.path()), &context(state.path()));
        assert_eq!(exec.pipe_status, Some(vec![3, 0]));
        assert_eq!(exec.exit_code, 0);
        let stages = exec.stages.unwrap();
        assert_eq!(stages[0].exit_code, 3);
        assert_eq!(stages[1].exit_code, 0);
    }

    #[test]
    fn pipefail_takes_the_last_program_that_failed() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = failing_then_counting(dir.path()).with(
            "pipefail",
            ArgValue::Value(Value::Bool(true)),
            false,
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(exec.exit_code, 3);
        assert_eq!(exec.pipe_status, Some(vec![3, 0]));
    }

    #[test]
    fn a_program_that_stops_reading_ends_the_programs_before_it() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = lists(
            dir.path(),
            vec![
                program("emit-bytes", &["209715200"]),
                program("take-bytes", &["10"]),
            ],
        );
        let exec = run_pipe(&args, &context(state.path()));
        let stages = exec.stages.unwrap();
        assert_ne!(stages[0].exit_code, 0);
        assert_eq!(stages[1].exit_code, 0);
        assert!(stages[0].stdout_bytes < 209_715_200);
    }

    #[test]
    fn a_parameter_of_the_whole_pipe_is_refused_on_a_later_program() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let mut args = chain(
            dir.path(),
            program("emit-bytes", &["1"]),
            vec![program("count-input", &[])],
        );
        let fields: Fields = [
            ("command".to_owned(), program("count-input", &[])),
            ("show".to_owned(), text("none")),
        ]
        .into_iter()
        .collect();
        args.insert(
            "pipe",
            ArgValue::Value(Value::List(vec![Value::Map(fields)])),
            false,
        );
        assert_eq!(error_code(&args, &context(state.path())), ErrorCode::Arg);
    }

    #[test]
    fn a_command_that_mixes_texts_and_lists_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = call(
            dir.path(),
            Value::List(vec![text("echo"), program("count-input", &[])]),
        );
        assert_eq!(error_code(&args, &context(state.path())), ErrorCode::Type);
    }
}

mod redirecting {
    use super::*;

    fn to_file(dir: &Path, name: &str) -> Value {
        Value::Path(dir.join(name).to_string_lossy().into_owned())
    }

    #[test]
    fn the_standard_output_goes_to_a_file_and_not_to_the_result() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = call(dir.path(), program("echo-both", &["hello"])).with(
            "stdout",
            ArgValue::Value(to_file(dir.path(), "out.txt")),
            false,
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("out.txt")).unwrap(),
            "hello\n"
        );
        assert_eq!(exec.stdout, "");
        assert_eq!(exec.stdout_bytes, 6);
        assert!(exec.stdout_file.is_some());
        assert_eq!(exec.stderr.trim(), "hello");
    }

    #[test]
    fn append_adds_to_the_end_and_overwrite_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let ctx = context(state.path());
        let base = call(dir.path(), program("echo-both", &["x"])).with(
            "stdout",
            ArgValue::Value(to_file(dir.path(), "log.txt")),
            false,
        );
        let append = base.clone().with(
            "mode",
            ArgValue::Value(Value::Enum("append".to_owned())),
            false,
        );
        run_pipe(&append, &ctx);
        run_pipe(&append, &ctx);
        let log = dir.path().join("log.txt");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "x\nx\n");
        run_pipe(&base, &ctx);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "x\n");
    }

    #[test]
    fn create_refuses_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("kept.txt"), "kept").unwrap();
        let args = call(dir.path(), program("echo-both", &["x"]))
            .with(
                "stdout",
                ArgValue::Value(to_file(dir.path(), "kept.txt")),
                false,
            )
            .with(
                "mode",
                ArgValue::Value(Value::Enum("create".to_owned())),
                false,
            );
        assert_eq!(error_code(&args, &context(state.path())), ErrorCode::Exists);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("kept.txt")).unwrap(),
            "kept"
        );
    }

    #[test]
    fn the_standard_error_goes_to_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = call(dir.path(), program("echo-both", &["e"])).with(
            "stderr",
            ArgValue::Value(to_file(dir.path(), "err.txt")),
            false,
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("err.txt")).unwrap(),
            "e\n"
        );
        assert_eq!(exec.stdout.trim(), "e");
        assert_eq!(exec.stderr, "");
    }

    #[test]
    fn both_streams_to_one_file_keep_the_order_of_the_writes() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = call(dir.path(), program("echo-both", &["same"]))
            .with(
                "stdout",
                ArgValue::Value(to_file(dir.path(), "all.txt")),
                false,
            )
            .with(
                "stderr",
                ArgValue::Value(Value::Enum("stdout".to_owned())),
                false,
            );
        run_pipe(&args, &context(state.path()));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("all.txt")).unwrap(),
            "same\nsame\n"
        );
    }

    #[test]
    fn tee_copies_the_output_and_the_output_still_flows() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = lists(
            dir.path(),
            vec![
                program("emit-bytes", &["4000"]),
                program("count-input", &[]),
            ],
        )
        .with(
            "tee",
            ArgValue::Value(Value::List(vec![
                to_file(dir.path(), "a.txt"),
                to_file(dir.path(), "b.txt"),
            ])),
            false,
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(exec.stdout.trim(), "4000");
        for name in ["a.txt", "b.txt"] {
            assert_eq!(
                std::fs::read_to_string(dir.path().join(name)).unwrap(),
                "4000\n"
            );
        }
    }
}

mod substituting {
    use super::*;

    fn with_files(cwd: &Path, command: Value, files: Vec<(&str, Value)>) -> BoundArgs {
        let fields: Fields = files
            .into_iter()
            .map(|(name, command)| (name.to_owned(), command))
            .collect();
        call(cwd, command).with("as_file", ArgValue::Value(Value::Map(fields)), false)
    }

    #[test]
    fn the_output_of_a_program_is_a_file_argument_of_the_main_program() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = with_files(
            dir.path(),
            program("print-file", &["<a>"]),
            vec![("a", program("echo-both", &["from a"]))],
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(exec.stdout, "from a\n");
        assert_eq!(exec.exit_code, 0);
    }

    #[test]
    fn two_files_are_made_and_removed_after_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = with_files(
            dir.path(),
            program("print-argv", &["<a>", "<b>"]),
            vec![
                ("a", program("echo-both", &["x"])),
                ("b", program("echo-both", &["y"])),
            ],
        );
        let exec = run_pipe(&args, &context(state.path()));
        let paths: Vec<String> = serde_json::from_str(exec.stdout.trim()).unwrap();
        assert_eq!(paths.len(), 2);
        for path in &paths {
            assert!(path.contains("nurt-subst-"), "{path}");
            assert!(!Path::new(path).exists(), "{path} was not removed");
        }
    }

    #[test]
    fn a_name_that_no_argument_uses_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = with_files(
            dir.path(),
            program("print-argv", &["plain"]),
            vec![("a", program("echo-both", &["x"]))],
        );
        assert_eq!(error_code(&args, &context(state.path())), ErrorCode::Arg);
    }
}

mod stream {
    use super::*;

    #[cfg(target_os = "linux")]
    fn resident_bytes() -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let kilobytes: u64 = status
            .lines()
            .find_map(|line| line.strip_prefix("VmRSS:"))
            .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
            .unwrap();
        kilobytes * 1024
    }

    #[test]
    fn a_gibibyte_flows_between_programs_in_bounded_memory() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = lists(
            dir.path(),
            vec![
                program("emit-bytes", &[&STREAM_BYTES.to_string()]),
                program("count-input", &[]),
            ],
        );
        #[cfg(target_os = "linux")]
        let (stop, sampler) = {
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let seen = Arc::clone(&stop);
            let baseline = resident_bytes();
            let sampler = std::thread::spawn(move || {
                let mut peak = baseline;
                while !seen.load(std::sync::atomic::Ordering::Relaxed) {
                    peak = peak.max(resident_bytes());
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                (baseline, peak)
            });
            (stop, sampler)
        };
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(exec.stdout.trim(), STREAM_BYTES.to_string());
        assert_eq!(exec.pipe_status, Some(vec![0, 0]));
        #[cfg(target_os = "linux")]
        {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            let (baseline, peak) = sampler.join().unwrap();
            assert!(
                peak - baseline < MEMORY_THRESHOLD_BYTES,
                "resident memory grew by {} bytes",
                peak - baseline
            );
        }
    }

    #[test]
    fn a_slow_reader_stops_the_writer_instead_of_filling_memory() {
        let dir = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let args = lists(
            dir.path(),
            vec![
                program("emit-bytes", &["8388608"]),
                program("slow-count", &["2"]),
            ],
        );
        let exec = run_pipe(&args, &context(state.path()));
        assert_eq!(exec.stdout.trim(), "8388608");
        assert!(exec.elapsed.as_millis() >= 100);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
