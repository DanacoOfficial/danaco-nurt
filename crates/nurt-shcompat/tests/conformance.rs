// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::tests::conformance
// Responsibility:   Runs the conformance corpus: scripts with the output that real bash and dash produced.
// Dependencies:     examples/shell, tests/corpus, tests/support/host.rs, tools/shcompat/conformance.py
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Runs the conformance corpus of the interpreter.
//!
//! The directory `tests/corpus/<module>/` holds, for every case, the script
//! (`<name>.sh`), the options of the run (`<name>.opts`, optional), the standard
//! input (`<name>.stdin`, optional) and the result of the reference shell: the
//! standard output (`.stdout`), the normalised standard error (`.stderr`) and the
//! exit status (`.status`). The tool `tools/shcompat/conformance.py` writes the
//! files from real bash 5 and dash, so this test needs neither of them.
//!
//! Cases listed in `tests/corpus/KNOWN.txt` (one `module/name: reason` per
//! line) are differences that cannot be reproduced; they are skipped. On
//! macOS the cases listed in `tests/corpus/KNOWN-macos.txt` are skipped as
//! well: their result depends on the programs and the system of the host (the
//! BSD tools, the numbers of the signals, the names of the system files),
//! which differ from the Linux host of the reference shell.
//!
//! The result must not depend on the host that runs the test:
//!
//! - A case listed in `tests/corpus/HOST.txt` (`module/name: requirement`)
//!   runs only on a host that meets its requirement: `program <name>` needs
//!   the program on the search path of the cases, `distinct-timestamps` a
//!   file system and a kernel that give a file written after a directory was
//!   made a later modification time.
//! - The text of an error that a program of the host writes (`mkdir`, `touch`,
//!   `ln`) differs between the implementations of the program (GNU, uutils, BSD), so
//!   only the fact that the program wrote an error is compared.
//! - The cases start with the default action of the signals that the process
//!   that started the test may have ignored (`nohup`, a background job).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
#![cfg(unix)]

#[path = "support/host.rs"]
mod host;

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Longest time a single case may run.
const CASE_TIMEOUT: Duration = Duration::from_secs(120);

/// Search path of the cases.
const CASE_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Result of one run of a script.
struct Outcome {
    stdout: String,
    stderr: String,
    status: i32,
}

/// Path of the compiled example program `shell`.
fn shell_path() -> PathBuf {
    let mut path = std::env::current_exe().unwrap();
    path.pop();
    if path.ends_with("deps") {
        path.pop();
    }
    path.join("examples").join("shell")
}

/// Directory of the corpus.
fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("corpus")
}

/// Reads the options file of a case into a list of key and value pairs.
fn read_options(path: &Path) -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            line.split_once('=')
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
        })
        .collect()
}

/// Finds the value of an option.
fn option<'a>(options: &'a [(String, String)], key: &str) -> Option<&'a str> {
    options
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// Replaces the temporary directory in the output with a fixed placeholder;
/// the longer of its two names (the physical one where the directory lies
/// behind a link) is replaced first, so that the shorter one never leaves a
/// part of it behind.
fn normalize(bytes: &[u8], directory: &Path) -> String {
    let mut text = String::from_utf8_lossy(bytes).into_owned();
    let mut names = vec![directory.to_string_lossy().into_owned()];
    if let Ok(real) = std::fs::canonicalize(directory) {
        names.push(real.to_string_lossy().into_owned());
    }
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in names {
        text = text.replace(&name, "/TMP");
    }
    without_profile_variables(&text)
}

/// Variables that a build measured for coverage adds to the environment of
/// the shell under test; the reference shell has none of them.
const PROFILE_VARIABLES: [&str; 2] = ["LLVM_PROFILE_FILE", "__LLVM_PROFILE_RT_INIT_ONCE"];

/// Removes the variables of the coverage runtime from a listing of variables:
/// one name per line, names separated by spaces, `declare -p` and `export -p`.
fn without_profile_variables(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let exported = PROFILE_VARIABLES
            .iter()
            .any(|name| line.starts_with(&format!("declare -x {name}=")));
        if !exported {
            kept.push_str(line);
        }
    }
    for name in PROFILE_VARIABLES {
        for form in [
            format!("declare -x {name};"),
            format!("declare -- {name};"),
            format!("{name}\n"),
            format!("{name} "),
        ] {
            kept = kept.replace(&form, "");
        }
    }
    kept
}

/// Runs one case with the example shell in a fresh directory.
fn run_case(script_path: &Path) -> Outcome {
    let stem = script_path.with_extension("");
    let options = read_options(&stem.with_extension("opts"));
    let dialect = option(&options, "dialect").unwrap_or("bash");
    let script = std::fs::read_to_string(script_path).unwrap();
    let mut input = std::fs::read(stem.with_extension("stdin")).unwrap_or_default();
    let arguments: Vec<&str> = option(&options, "args")
        .map(|text| text.split(',').filter(|part| !part.is_empty()).collect())
        .unwrap_or_default();
    let flags: Vec<&str> = option(&options, "flags")
        .map(|text| text.split(',').filter(|part| !part.is_empty()).collect())
        .unwrap_or_default();
    let directory = tempfile::tempdir().unwrap();
    // The case runs in the physical path of the directory, as on a system
    // whose temporary directory lies behind no link: macOS keeps it below
    // `/var`, a link to `/private/var`, and the shell reports the physical
    // directory where it starts.
    let root = std::fs::canonicalize(directory.path()).unwrap();
    std::fs::write(root.join("case.sh"), &script).unwrap();
    let mut path_value = CASE_PATH.to_owned();
    if option(&options, "sut").is_some() {
        // The case starts shells by name; here `bash`, `sh` and `rbash` are the
        // interpreter under test.
        let bin = root.join("bin");
        std::fs::create_dir(&bin).unwrap();
        for name in ["bash", "rbash", "sh"] {
            // The example program picks its shell from the name of the link.
            std::os::unix::fs::symlink(shell_path(), bin.join(name)).unwrap();
        }
        path_value = format!("{}:{path_value}", bin.display());
    }
    let mut command = Command::new(shell_path());
    command.arg(dialect).args(&flags);
    match option(&options, "mode") {
        Some("c") => {
            command.arg("-c").arg(&script).arg("shell");
        }
        Some("stdin") => {
            // The script comes on the standard input, before the text of the case.
            command.arg("-s");
            let mut bytes = script.clone().into_bytes();
            bytes.extend(&input);
            input = bytes;
        }
        _ => {
            command.arg("case.sh");
        }
    }
    command
        .args(&arguments)
        .current_dir(&root)
        .env_clear()
        .env("PATH", &path_value)
        .env("HOME", &root)
        .env("LC_ALL", "C")
        .env("TMPDIR", &root)
        .env("INPUTRC", "/dev/null")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    // A build measured for coverage writes its profile where this variable
    // says; without it the profile goes to the directory of the case, which
    // some cases make unwritable, and the error lands in the compared stderr.
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    host::with_default_signals(&mut command);
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        stdin.write_all(&input).ok();
    });
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let out_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        out_pipe.read_to_end(&mut buffer).ok();
        buffer
    });
    let err_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        err_pipe.read_to_end(&mut buffer).ok();
        buffer
    });
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if started.elapsed() > CASE_TIMEOUT => {
                timed_out = true;
                child.kill().ok();
                break child.wait().unwrap();
            }
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    };
    writer.join().ok();
    let stdout = out_reader.join().unwrap();
    let stderr = err_reader.join().unwrap();
    let code = if timed_out {
        124
    } else {
        use std::os::unix::process::ExitStatusExt;
        status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
    };
    Outcome {
        stdout: normalize(&stdout, directory.path()),
        stderr: normalize(&stderr, directory.path()),
        status: code,
    }
}

/// Names of the cases that are known to differ, as `module/name`: the cases
/// of `KNOWN.txt` and, on macOS, the cases of `KNOWN-macos.txt`, whose
/// result depends on the programs and the system of the host.
fn known_differences() -> BTreeSet<String> {
    let mut files = vec!["KNOWN.txt"];
    if cfg!(target_os = "macos") {
        files.push("KNOWN-macos.txt");
    }
    let mut known = BTreeSet::new();
    for file in files {
        let text = std::fs::read_to_string(corpus_dir().join(file)).unwrap_or_default();
        known.extend(
            text.lines()
                .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
                .filter_map(|line| line.split(':').next())
                .map(|name| name.trim().to_owned()),
        );
    }
    known
}

/// Runs every case of a module and returns the list of differing cases as the error.
fn run_module(module: &str) -> Result<(), String> {
    let directory = corpus_dir().join(module);
    let mut known = known_differences();
    known.extend(host::unmet_requirements(
        &corpus_dir().join("HOST.txt"),
        CASE_PATH,
    ));
    let mut scripts: Vec<PathBuf> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("module {module}: {error}"))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sh"))
        .collect();
    scripts.sort();
    assert!(!scripts.is_empty(), "module {module} has no cases");
    let mut failures = Vec::new();
    for script_path in &scripts {
        let name = script_path
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        if known.contains(&format!("{module}/{name}")) {
            continue;
        }
        let stem = script_path.with_extension("");
        let options = read_options(&stem.with_extension("opts"));
        let dialect = option(&options, "dialect").unwrap_or("bash");
        let compare_stderr = match option(&options, "stderr") {
            Some(choice) => choice == "check",
            None => dialect == "bash",
        };
        let want_stdout = std::fs::read_to_string(stem.with_extension("stdout")).unwrap();
        let want_stderr = std::fs::read_to_string(stem.with_extension("stderr")).unwrap();
        let want_status: i32 = std::fs::read_to_string(stem.with_extension("status"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let got = run_case(script_path);
        let mut problems = Vec::new();
        if got.stdout != want_stdout {
            problems.push(format!(
                "stdout\n  want: {want_stdout:?}\n  got:  {:?}",
                got.stdout
            ));
        }
        if got.status != want_status {
            problems.push(format!("status want {want_status} got {}", got.status));
        }
        if compare_stderr
            && host::without_program_messages(&got.stderr)
                != host::without_program_messages(&want_stderr)
        {
            problems.push(format!(
                "stderr\n  want: {want_stderr:?}\n  got:  {:?}",
                got.stderr
            ));
        }
        if !problems.is_empty() {
            failures.push(format!("{module}/{name}: {}", problems.join("\n  ")));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} of {} cases differ from the reference shell:\n{}",
            failures.len(),
            scripts.len(),
            failures.join("\n")
        ))
    }
}

/// The variables of the coverage runtime are removed from every form of a
/// listing of variables and nothing else is.
#[test]
fn profile_variables_are_removed_from_listings() {
    let names = "LINENO\nLLVM_PROFILE_FILE\nMACHTYPE\n__LLVM_PROFILE_RT_INIT_ONCE\n";
    assert_eq!(without_profile_variables(names), "LINENO\nMACHTYPE\n");
    let spaced = "SHLVL TERM _ __LLVM_PROFILE_RT_INIT_ONCE declare -- BASH;";
    assert_eq!(
        without_profile_variables(spaced),
        "SHLVL TERM _ declare -- BASH;"
    );
    let declared = "declare -- _;declare -x __LLVM_PROFILE_RT_INIT_ONCE;declare -x OLDPWD";
    assert_eq!(
        without_profile_variables(declared),
        "declare -- _;declare -x OLDPWD"
    );
    let exported = "declare -x LLVM_PROFILE_FILE=\"/p\"\ndeclare -x SHLVL=\"1\"\n";
    assert_eq!(
        without_profile_variables(exported),
        "declare -x SHLVL=\"1\"\n"
    );
}

/// Every directory of the corpus must be run by a test of this file.
#[test]
fn every_module_directory_has_a_test() {
    let mut found = BTreeSet::new();
    for entry in std::fs::read_dir(corpus_dir())
        .unwrap()
        .filter_map(Result::ok)
    {
        if entry.path().is_dir() {
            found.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    let covered: BTreeSet<String> = MODULES.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(found, covered);
}

/// Names of the modules of the corpus.
const MODULES: &[&str] = &[
    "errors",
    "expansion",
    "arrays",
    "arithmetic",
    "redirects",
    "functions",
    "control",
    "posix",
    "edge",
    "programs",
    "strict",
    "realworld",
    "shscripts",
    "features",
    "cli",
    "deep",
    "signals",
    "listing",
    "programs2",
    "restricted",
    "complete",
    "history",
    "bind",
    "invocation",
    "help",
    "prompt",
];

#[test]
fn module_errors() {
    assert_eq!(run_module("errors"), Ok(()));
}

#[test]
fn module_expansion() {
    assert_eq!(run_module("expansion"), Ok(()));
}

#[test]
fn module_arrays() {
    assert_eq!(run_module("arrays"), Ok(()));
}

#[test]
fn module_arithmetic() {
    assert_eq!(run_module("arithmetic"), Ok(()));
}

#[test]
fn module_redirects() {
    assert_eq!(run_module("redirects"), Ok(()));
}

#[test]
fn module_functions() {
    assert_eq!(run_module("functions"), Ok(()));
}

#[test]
fn module_control() {
    assert_eq!(run_module("control"), Ok(()));
}

#[test]
fn module_posix() {
    assert_eq!(run_module("posix"), Ok(()));
}

#[test]
fn module_edge() {
    assert_eq!(run_module("edge"), Ok(()));
}

#[test]
fn module_programs() {
    assert_eq!(run_module("programs"), Ok(()));
}

#[test]
fn module_strict() {
    assert_eq!(run_module("strict"), Ok(()));
}

#[test]
fn module_realworld() {
    assert_eq!(run_module("realworld"), Ok(()));
}

#[test]
fn module_shscripts() {
    assert_eq!(run_module("shscripts"), Ok(()));
}

#[test]
fn module_features() {
    assert_eq!(run_module("features"), Ok(()));
}

#[test]
fn module_cli() {
    assert_eq!(run_module("cli"), Ok(()));
}

#[test]
fn module_deep() {
    assert_eq!(run_module("deep"), Ok(()));
}

#[test]
fn module_signals() {
    assert_eq!(run_module("signals"), Ok(()));
}

#[test]
fn module_listing() {
    assert_eq!(run_module("listing"), Ok(()));
}

#[test]
fn module_programs2() {
    assert_eq!(run_module("programs2"), Ok(()));
}

#[test]
fn module_restricted() {
    assert_eq!(run_module("restricted"), Ok(()));
}

#[test]
fn module_complete() {
    assert_eq!(run_module("complete"), Ok(()));
}

#[test]
fn module_history() {
    assert_eq!(run_module("history"), Ok(()));
}

#[test]
fn module_bind() {
    assert_eq!(run_module("bind"), Ok(()));
}

#[test]
fn module_invocation() {
    assert_eq!(run_module("invocation"), Ok(()));
}

#[test]
fn module_help() {
    assert_eq!(run_module("help"), Ok(()));
}

#[test]
fn module_prompt() {
    assert_eq!(run_module("prompt"), Ok(()));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
