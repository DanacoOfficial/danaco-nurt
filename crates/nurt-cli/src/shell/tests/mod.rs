// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/shell/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn run(state: &mut ShellState, line: &str) -> Reply {
    state.execute(command::parse(line).expect("a word").expect("valid"))
}

#[test]
fn aliases_are_defined_listed_and_removed() {
    let mut state = ShellState::new();
    assert_eq!(run(&mut state, "alias"), Reply::Done);
    assert_eq!(run(&mut state, "alias ll = \"list -l\""), Reply::Done);
    assert_eq!(
        run(&mut state, "alias ll"),
        Reply::Text("alias ll = \"list -l\"".to_owned())
    );
    assert!(matches!(run(&mut state, "alias zz"), Reply::Failed(_)));
    assert!(matches!(run(&mut state, "unalias ll zz"), Reply::Failed(text) if text.contains("zz")));
    assert_eq!(run(&mut state, "alias"), Reply::Done);
}

#[test]
fn prompt_source_follows_the_last_choice() {
    let mut state = ShellState::new();
    assert_eq!(state.prompt_source(), PromptSource::Default);
    assert!(matches!(
        run(&mut state, "prompt function"),
        Reply::Failed(_)
    ));
    state
        .functions
        .define("define prompt() { list \"/a\" }")
        .unwrap();
    assert_eq!(state.prompt_source(), PromptSource::Function);
    assert_eq!(run(&mut state, "prompt \"{dir} > \""), Reply::Done);
    assert_eq!(
        state.prompt_source(),
        PromptSource::Format("{dir} > ".to_owned())
    );
    assert_eq!(run(&mut state, "prompt default"), Reply::Done);
    assert_eq!(state.prompt_source(), PromptSource::Default);
    assert_eq!(run(&mut state, "prompt function"), Reply::Done);
    assert_eq!(state.prompt_source(), PromptSource::Function);
    assert!(matches!(
        run(&mut state, "prompt \"{nope}\""),
        Reply::Failed(_)
    ));
}

#[test]
fn right_prompt_is_set_and_removed() {
    let mut state = ShellState::new();
    run(&mut state, "prompt right \"{time}\"");
    assert_eq!(state.right_format(), Some("{time}"));
    assert_eq!(
        run(&mut state, "prompt"),
        Reply::Text("prompt default\nprompt right \"{time}\"".to_owned())
    );
    run(&mut state, "prompt right off");
    assert_eq!(state.right_format(), None);
}

#[test]
fn mode_and_bindings_mark_the_editor_as_changed() {
    let mut state = ShellState::new();
    assert!(!state.take_editor_change());
    assert_eq!(run(&mut state, "edit_mode vi"), Reply::Done);
    assert!(state.take_editor_change());
    assert!(!state.take_editor_change());
    assert_eq!(state.editor_settings().mode, EditMode::Vi);
    assert_eq!(run(&mut state, "bind normal \"x\" undo"), Reply::Done);
    assert!(state.take_editor_change());
    assert_eq!(run(&mut state, "edit_mode"), Reply::Text("vi".to_owned()));
    assert!(matches!(
        run(&mut state, "edit_mode nano"),
        Reply::Failed(_)
    ));
}

#[test]
fn normal_bindings_need_the_vi_mode() {
    let mut state = ShellState::new();
    assert!(matches!(
        run(&mut state, "bind normal \"x\" undo"),
        Reply::Failed(_)
    ));
    assert!(matches!(
        run(&mut state, "bind \"nope-x\" undo"),
        Reply::Failed(_)
    ));
    assert!(
        matches!(run(&mut state, "bind"), Reply::Text(text) if text.starts_with("no bindings"))
    );
}

#[test]
fn variables_are_set_listed_and_removed() {
    let mut state = ShellState::new();
    assert_eq!(run(&mut state, "export CI=1 NAME=\"a b\""), Reply::Done);
    assert_eq!(
        run(&mut state, "export"),
        Reply::Text("export CI=\"1\"\nexport NAME=\"a b\"".to_owned())
    );
    assert_eq!(run(&mut state, "unset CI"), Reply::Done);
    assert_eq!(state.env.len(), 1);
}

#[test]
fn the_state_that_outlives_a_call_is_taken_and_given_back() {
    let mut state = ShellState::new();
    run(&mut state, "alias ll = \"list -l\"");
    run(&mut state, "export CI=1");
    state
        .functions
        .define("define hi() { list \"/a\" }")
        .unwrap();
    let saved = state.snapshot(Some("/srv".to_owned()));
    assert_eq!(saved.base.as_deref(), Some("/srv"));
    let mut other = ShellState::new();
    other.restore(&saved);
    assert_eq!(other.aliases.get("ll"), Some("list -l"));
    assert_eq!(other.env.get("CI").map(String::as_str), Some("1"));
    assert!(other.functions.contains("hi"));
}

#[test]
fn history_listing_and_source_are_passed_on() {
    let mut state = ShellState::new();
    state.history.push("list \"/a\"");
    assert_eq!(
        run(&mut state, "shell_history"),
        Reply::Text("    1  list \"/a\"".to_owned())
    );
    assert_eq!(
        run(&mut state, "source \"/x\""),
        Reply::Source("/x".to_owned())
    );
    assert!(matches!(run(&mut state, "fc -l"), Reply::Fc(args) if args.list));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
