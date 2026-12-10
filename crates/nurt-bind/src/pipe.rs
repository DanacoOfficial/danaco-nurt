// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bind::pipe
// Responsibility:   Merging of a chain of `run` stages into one `run` with the parameter `pipe`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Merging of a chain of `run` stages into one `run` with the parameter
//! `pipe`.
//!
//! `run ["a"] |> run ["b"] input: stdin` connects the standard output of the
//! first program to the standard input of the second. Programs of one pipe
//! start at the same time, so the chain is one effect: before the rules of
//! the stages apply, every `run` that gives `input: stdin` and follows a
//! `run` is moved into the `pipe` list of that `run`, with its parameters as
//! a map. The parameters that describe the result of the whole pipe (`stdout`,
//! `stderr`, `tee`, `mode`, `show`, `pipefail` and the like) are not part of
//! the map: they move to the first `run`, so that `run ["a"] |> run ["b"]
//! input: stdin stdout: "/x"` writes the output of the last program. A `run`
//! with `input: stdin` after another command stays a stage: its input records
//! are written to the standard input of its program.

use nurt_contracts::ast::{Arg, Expr, Head, MapEntry, Pipeline, Stage};

/// Name of the command that starts programs.
const RUN: &str = "run";
/// Parameter that selects the use of input records.
const INPUT: &str = "input";
/// Value of `input` that connects the standard input.
const STDIN: &str = "stdin";
/// Parameter that holds the later programs of a pipe.
const PIPE: &str = "pipe";
/// Parameter that holds the program and its arguments.
const COMMAND: &str = "command";
/// Parameters that describe the result of the whole pipe; they belong to the
/// first `run`.
const WHOLE_PIPE: [&str; 20] = [
    "stdout",
    "stderr",
    "tee",
    "mode",
    "show",
    "head",
    "tail",
    "max_bytes",
    "filter",
    "context",
    "dedupe",
    "quiet_on_success",
    "output_encoding",
    "watch",
    "track_changes",
    "label",
    "description",
    "progress",
    "summary",
    "pipefail",
];

/// Whether `arg` describes the result of the whole pipe.
fn is_whole_pipe(arg: &Arg) -> bool {
    arg.name
        .as_deref()
        .is_some_and(|name| WHOLE_PIPE.contains(&name))
}

/// Whether `expr` is the word `word`, written bare or as text.
fn is_word(expr: &Expr, word: &str) -> bool {
    match expr {
        Expr::Ident { v, .. } | Expr::Text { v, .. } => v == word,
        _ => false,
    }
}

/// Whether `stage` is a `run` that reads the output of the previous program.
fn is_link(stage: &Stage) -> bool {
    stage.name == RUN
        && stage
            .args
            .iter()
            .any(|arg| arg.name.as_deref() == Some(INPUT) && is_word(&arg.value, STDIN))
}

/// The parameters of a program of a pipe as a map.
fn as_map(link: &Stage) -> Expr {
    let mut positional = 0_usize;
    let entries = link
        .args
        .iter()
        .filter(|arg| arg.name.as_deref() != Some(INPUT) && !is_whole_pipe(arg))
        .map(|arg| {
            let key = match &arg.name {
                Some(name) => name.clone(),
                None => {
                    positional += 1;
                    if positional == 1 {
                        COMMAND.to_owned()
                    } else {
                        format!("argument_{positional}")
                    }
                }
            };
            MapEntry {
                k: key,
                v: arg.value.clone(),
                span: arg.span,
            }
        })
        .collect();
    Expr::Map {
        entries,
        span: link.span,
    }
}

/// Adds `link` to the programs that follow `target`.
fn absorb(target: &mut Stage, link: &Stage) {
    for arg in link.args.iter().filter(|arg| is_whole_pipe(arg)) {
        if !target.args.iter().any(|existing| existing.name == arg.name) {
            target.args.push(arg.clone());
        }
    }
    let map = as_map(link);
    if let Some(Arg {
        value: Expr::List { items, .. },
        ..
    }) = target
        .args
        .iter_mut()
        .find(|arg| arg.name.as_deref() == Some(PIPE))
    {
        items.push(map);
        return;
    }
    target.args.push(Arg {
        name: Some(PIPE.to_owned()),
        value: Expr::List {
            items: vec![map],
            span: link.span,
        },
        span: link.span,
    });
}

/// The pipeline with every chain of `run` stages merged, or `None` when it
/// has no chain.
pub(crate) fn merge_chain(pipeline: &Pipeline) -> Option<Pipeline> {
    if !pipeline.stages.iter().any(is_link) {
        return None;
    }
    let mut head = pipeline.head.clone();
    let mut stages: Vec<Stage> = Vec::with_capacity(pipeline.stages.len());
    let mut open_head = matches!(&head, Head::Stage(stage) if stage.name == RUN);
    let mut merged = false;
    for stage in &pipeline.stages {
        if is_link(stage) {
            let target = match (stages.last_mut(), &mut head) {
                (Some(last), _) if last.name == RUN => Some(last),
                (None, Head::Stage(first)) if open_head => Some(first),
                _ => None,
            };
            if let Some(target) = target {
                absorb(target, stage);
                merged = true;
                continue;
            }
        }
        open_head = false;
        stages.push(stage.clone());
    }
    merged.then_some(Pipeline {
        head,
        stages,
        span: pipeline.span,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates a text expression.
    fn text(value: &str) -> Expr {
        Expr::Text {
            v: value.to_owned(),
            span: None,
        }
    }

    /// Creates the argument of a command.
    fn command(words: &[&str]) -> Arg {
        Arg {
            name: None,
            value: Expr::List {
                items: words.iter().map(|word| text(word)).collect(),
                span: None,
            },
            span: None,
        }
    }

    /// Creates a named argument.
    fn named(name: &str, value: Expr) -> Arg {
        Arg {
            name: Some(name.to_owned()),
            value,
            span: None,
        }
    }

    /// Creates a stage with the arguments.
    fn stage(name: &str, args: Vec<Arg>) -> Stage {
        Stage {
            name: name.to_owned(),
            args,
            span: None,
        }
    }

    /// Creates the argument that reads standard input.
    fn reads_stdin() -> Arg {
        named(
            INPUT,
            Expr::Ident {
                v: STDIN.to_owned(),
                span: None,
            },
        )
    }

    /// Creates a pipeline from the head and the stages.
    fn pipeline(head: Stage, stages: Vec<Stage>) -> Pipeline {
        Pipeline {
            head: Head::Stage(head),
            stages,
            span: None,
        }
    }

    /// Returns the items of the pipe of the stage.
    fn pipe_items(stage: &Stage) -> Vec<Expr> {
        let arg = stage
            .args
            .iter()
            .find(|arg| arg.name.as_deref() == Some(PIPE))
            .expect("the stage has the parameter pipe");
        match &arg.value {
            Expr::List { items, .. } => items.clone(),
            other => panic!("pipe is a list, found {other:?}"),
        }
    }

    /// Covers the case: a chain of runs becomes one run with pipe.
    #[test]
    fn a_chain_of_runs_becomes_one_run_with_pipe() {
        let chain = pipeline(
            stage("run", vec![command(&["a"])]),
            vec![
                stage("run", vec![command(&["b"]), reads_stdin()]),
                stage(
                    "run",
                    vec![command(&["c"]), reads_stdin(), named("cwd", text("/srv"))],
                ),
            ],
        );
        let merged = merge_chain(&chain).expect("the chain is merged");
        assert!(merged.stages.is_empty());
        let Head::Stage(head) = &merged.head else {
            panic!("the head is a stage");
        };
        let items = pipe_items(head);
        assert_eq!(items.len(), 2);
        let Expr::Map { entries, .. } = &items[1] else {
            panic!("a program is a map");
        };
        let keys: Vec<&str> = entries.iter().map(|entry| entry.k.as_str()).collect();
        assert_eq!(keys, ["command", "cwd"]);
    }

    /// Covers the case: parameters of the whole pipe move to the first run.
    #[test]
    fn parameters_of_the_whole_pipe_move_to_the_first_run() {
        let chain = pipeline(
            stage("run", vec![command(&["a"])]),
            vec![stage(
                "run",
                vec![
                    command(&["b"]),
                    reads_stdin(),
                    named("stdout", text("/x/out.txt")),
                    named("cwd", text("/srv")),
                ],
            )],
        );
        let merged = merge_chain(&chain).expect("the chain is merged");
        let Head::Stage(head) = &merged.head else {
            panic!("the head is a stage");
        };
        assert!(
            head.args
                .iter()
                .any(|arg| arg.name.as_deref() == Some("stdout"))
        );
        let items = pipe_items(head);
        let Expr::Map { entries, .. } = &items[0] else {
            panic!("a program is a map");
        };
        let keys: Vec<&str> = entries.iter().map(|entry| entry.k.as_str()).collect();
        assert_eq!(keys, ["command", "cwd"]);
    }

    /// Covers the case: a run without input stdin stays a stage.
    #[test]
    fn a_run_without_input_stdin_stays_a_stage() {
        let separate = pipeline(
            stage("run", vec![command(&["a"])]),
            vec![stage("run", vec![command(&["b"])])],
        );
        assert!(merge_chain(&separate).is_none());
    }

    /// Covers the case: a run after another command reads the records.
    #[test]
    fn a_run_after_another_command_reads_the_records() {
        let records = pipeline(
            stage("find", vec![]),
            vec![stage("run", vec![command(&["b"]), reads_stdin()])],
        );
        assert!(merge_chain(&records).is_none());
    }

    /// Covers the case: programs after a run of records join that run.
    #[test]
    fn programs_after_a_run_of_records_join_that_run() {
        let records = pipeline(
            stage("find", vec![]),
            vec![
                stage("run", vec![command(&["a"]), reads_stdin()]),
                stage("run", vec![command(&["b"]), reads_stdin()]),
            ],
        );
        let merged = merge_chain(&records).expect("the second run joins the first");
        assert_eq!(merged.stages.len(), 1);
        assert_eq!(pipe_items(&merged.stages[0]).len(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
