// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::tests::behaviour
// Responsibility:   Tests of the behaviour of the interpreter: scripts and their expected output.
// Dependencies:     examples/shell
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the behaviour of the interpreter: each case runs a script with the
//! example program `shell` and compares the standard output and the status.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
#![cfg(unix)]

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Run {
    stdout: String,
    stderr: String,
    status: i32,
}

fn shell_path() -> PathBuf {
    let mut path = std::env::current_exe().unwrap();
    path.pop();
    if path.ends_with("deps") {
        path.pop();
    }
    path.join("examples").join("shell")
}

fn run_with_input(dialect: &str, script: &str, input: Option<&str>) -> Run {
    let mut command = Command::new(shell_path());
    command
        .arg(dialect)
        .arg("-c")
        .arg(script)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    let mut child = command.spawn().unwrap();
    if let Some(text) = input {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    Run {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        status: output.status.code().unwrap_or(-1),
    }
}

fn run(dialect: &str, script: &str) -> Run {
    run_with_input(dialect, script, None)
}

fn check(dialect: &str, cases: &[(&str, &str)]) -> bool {
    for (script, expected) in cases {
        let result = run(dialect, script);
        assert_eq!(
            result.stdout, *expected,
            "script: {script}\nstderr: {}",
            result.stderr
        );
    }
    true
}

#[test]
fn bash_source_names_the_script_from_its_first_line() {
    let path = std::env::temp_dir().join(format!("nurt-bash-source-{}.sh", std::process::id()));
    std::fs::write(
        &path,
        "set -euo pipefail\nd=$(cd \"$(dirname \"${BASH_SOURCE[0]}\")\" && pwd)\necho \"$d\"\necho \"${BASH_SOURCE[0]}\"\n",
    )
    .unwrap();
    let output = Command::new(shell_path())
        .arg("bash")
        .arg(&path)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "stdout: {stdout}");
    assert_eq!(
        lines[0],
        std::env::temp_dir().to_str().unwrap().trim_end_matches('/')
    );
    assert_eq!(lines[1], path.to_str().unwrap());
}

#[test]
fn runs_simple_commands_and_expansions() {
    assert!(check(
        "bash",
        &[
            ("echo hello", "hello\n"),
            ("echo a b   c", "a b c\n"),
            ("x=5; echo $x ${x}y \"$x\"", "5 5y 5\n"),
            ("echo $((2+3*4))", "14\n"),
            ("echo \"$(echo hi)\"", "hi\n"),
            ("echo 'a b' \"c d\"", "a b c d\n"),
            ("echo \"a'b\"", "a'b\n"),
            ("echo $'a\\tb'", "a\tb\n"),
            ("echo $(( 10 / 3 )) $(( 10 % 3 )) $(( 1 << 3 ))", "3 1 8\n"),
            ("echo \"[$(printf 'a\\n\\n')]\"", "[a]\n"),
            ("x=1; echo \"a${x:+b}c\" \"a${y:+b}c\"", "abc ac\n"),
        ],
    ));
}

#[test]
fn runs_control_flow() {
    assert!(check(
        "bash",
        &[
            ("for i in 1 2 3; do echo $i; done", "1\n2\n3\n"),
            (
                "i=0; while [ $i -lt 3 ]; do echo $i; i=$((i+1)); done",
                "0\n1\n2\n",
            ),
            ("for ((i=0;i<3;i++)); do echo $i; done", "0\n1\n2\n"),
            ("case abc in a*) echo yes;; *) echo no;; esac", "yes\n"),
            (
                "case x in x) echo one;& y) echo two;; z) echo three;; esac",
                "one\ntwo\n",
            ),
            ("if true; then echo t; else echo f; fi", "t\n"),
            ("false || echo alt; true && echo and", "alt\nand\n"),
            (
                "for i in 1 2 3; do if [ $i = 2 ]; then continue; fi; echo $i; done",
                "1\n3\n",
            ),
            (
                "for i in 1 2 3; do for j in a b; do [ $j = b ] && break; echo $i$j; done; done",
                "1a\n2a\n3a\n",
            ),
            ("until [ \"$n\" = aaa ]; do n=${n}a; done; echo $n", "aaa\n"),
        ],
    ));
}

#[test]
fn runs_functions_and_scopes() {
    assert!(check(
        "bash",
        &[
            ("f() { echo \"$1-$2\"; }; f a b", "a-b\n"),
            ("f() { local x=1; echo $x; }; x=0; f; echo $x", "1\n0\n"),
            (
                "fact() { if [ $1 -le 1 ]; then echo 1; else echo $(( $1 * $(fact $(( $1 - 1 ))) )); fi; }; fact 5",
                "120\n",
            ),
            ("f() { return 3; }; f; echo $?", "3\n"),
            ("x=1; (x=2; echo $x); echo $x", "2\n1\n"),
            ("f() { echo $FUNCNAME; }; f", "f\n"),
            ("f() { echo $#; }; f a b c; f", "3\n0\n"),
        ],
    ));
}

#[test]
fn runs_arrays_and_parameter_operations() {
    assert!(check(
        "bash",
        &[
            (
                "a=(x y z); echo ${a[1]} ${#a[@]} \"${a[@]}\"",
                "y 3 x y z\n",
            ),
            ("declare -A m; m[k]=v; echo ${m[k]} ${!m[@]}", "v k\n"),
            (
                "s=abcdef; echo ${s:1:3} ${s#ab} ${s%ef} ${s/c/X} ${#s}",
                "bcd cdef abcd abXdef 6\n",
            ),
            ("echo ${u:-def} ${u-def} ${u:=set} $u", "def def set set\n"),
            (
                "a=(1 2 3); for i in \"${a[@]}\"; do echo -n $i; done; echo",
                "123\n",
            ),
            ("a=(a b c d); echo ${a[@]:1:2} ${a[-1]}", "b c d\n"),
            ("s=hello; echo ${s^^} ${s^} ${s@Q}", "HELLO Hello 'hello'\n"),
            (
                "p=/a/b/c.txt; echo ${p##*/} ${p%.*} ${p%/*}",
                "c.txt /a/b/c /a/b\n",
            ),
            ("x=a:b:c; IFS=:; set -- $x; echo $#", "3\n"),
            ("set -- a b c; echo $# $2 \"$@\"", "3 b a b c\n"),
            ("set -- a b c; shift; echo $1 $#", "b 2\n"),
            ("echo {a,b}{1,2} {1..5}", "a1 a2 b1 b2 1 2 3 4 5\n"),
        ],
    ));
}

#[test]
fn runs_redirections_and_here_documents() {
    assert!(check(
        "bash",
        &[
            ("cat <<EOF\nline $((1+1))\nEOF", "line 2\n"),
            ("cat <<'EOF'\n$x\nEOF", "$x\n"),
            ("cat <<-EOF\n\tindented\n\tEOF", "indented\n"),
            ("cat <<< word", "word\n"),
            (
                "echo hi > /tmp/nurt-shcompat-$$; cat /tmp/nurt-shcompat-$$; rm /tmp/nurt-shcompat-$$",
                "hi\n",
            ),
            ("exec 3>&1; echo x >&3", "x\n"),
            ("echo out; echo err >&2", "out\n"),
            ("{ echo a; echo b; } | tr a-b A-B", "A\nB\n"),
            ("cat <(echo hi)", "hi\n"),
            (
                "while read l; do echo \"<$l>\"; done <<< $'a\\nb'",
                "<a>\n<b>\n",
            ),
        ],
    ));
}

#[test]
fn runs_builtins() {
    assert!(check(
        "bash",
        &[
            ("printf '%s-%d\\n' a 5", "a-5\n"),
            (
                "printf '%5.2f|%-4s|%x\\n' 3.14159 ab 255",
                " 3.14|ab  |ff\n",
            ),
            ("read a b <<< \"x y z\"; echo \"$a|$b\"", "x|y z\n"),
            ("[[ abc == a* ]] && echo m", "m\n"),
            ("[[ abc =~ ^a(b)c$ ]]; echo ${BASH_REMATCH[1]}", "b\n"),
            ("[ -z \"\" ] && echo empty", "empty\n"),
            ("eval 'echo $((1+1))'", "2\n"),
            ("cd /tmp; pwd", "/tmp\n"),
            ("type echo", "echo is a shell builtin\n"),
            ("command -v echo", "echo\n"),
            (
                "set -- -a -b val x; while getopts \"ab:\" o; do echo \"$o:$OPTARG\"; done; echo $OPTIND",
                "a:\nb:val\n4\n",
            ),
            ("printf '%q\\n' \"a b\"", "a\\ b\n"),
            ("echo $((16#ff)) $((2#101))", "255 5\n"),
            ("declare -i n=2+3; echo $n", "5\n"),
            ("x=10; let x+=5; echo $x", "15\n"),
        ],
    ));
}

#[test]
fn runs_pipelines_jobs_and_traps() {
    assert!(check(
        "bash",
        &[
            ("echo a | tr a b", "b\n"),
            ("false | true; echo $?", "0\n"),
            ("set -o pipefail; false | true; echo $?", "1\n"),
            ("true | false | true; echo ${PIPESTATUS[@]}", "0 1 0\n"),
            ("(exit 5); echo $?", "5\n"),
            ("sleep 0.1 & wait; echo done", "done\n"),
            ("sleep 0.1 & echo $! | grep -c '^[0-9]*$'; wait", "1\n"),
            ("trap 'echo bye' EXIT; echo hi", "hi\nbye\n"),
            (
                "trap 'echo caught' USR1; kill -USR1 $$; echo after",
                "caught\nafter\n",
            ),
        ],
    ));
}

#[test]
fn expands_patterns_in_the_file_system() {
    assert!(check(
        "bash",
        &[(
            "mkdir -p /tmp/nurt-d$$; cd /tmp/nurt-d$$; touch a.txt b.txt c.log; echo *.txt; echo ?.log; echo [ab].txt; cd /; rm -r /tmp/nurt-d$$",
            "a.txt b.txt\nc.log\na.txt b.txt\n",
        )],
    ));
}

#[test]
fn reports_exit_statuses() {
    assert_eq!(run("bash", "exit 3").status, 3);
    assert_eq!(run("bash", "false").status, 1);
    assert_eq!(run("bash", "nonexistent-command-xyz").status, 127);
    let result = run("bash", "set -e; false; echo no");
    assert_eq!((result.stdout.as_str(), result.status), ("", 1));
    let result = run("bash", "set -u; echo $nope");
    // Bash ends a `-c` string with status 127 after an unbound variable.
    assert_eq!(result.status, 127);
    assert!(
        result.stderr.contains("nope: unbound variable"),
        "{}",
        result.stderr
    );
    let result = run("bash", "echo $((1/0)); echo after");
    assert_eq!(result.stdout, "");
    assert!(result.stderr.contains("division by 0"), "{}", result.stderr);
    let result = run("bash", "if then");
    assert_eq!(result.status, 2);
    assert!(result.stderr.contains("syntax error"), "{}", result.stderr);
}

#[test]
fn reads_standard_input_and_scripts() {
    let result = run_with_input("bash", "read x; echo got $x", Some("value\n"));
    assert_eq!(result.stdout, "got value\n");
    let mut command = Command::new(shell_path());
    command
        .arg("sh")
        .arg("-s")
        .arg("one")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"echo script $1\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "script one\n");
}

#[test]
fn sh_follows_posix_where_bash_differs() {
    check(
        "sh",
        &[
            ("echo -e 'a\\tb'", "-e a\tb\n"),
            ("echo 'a\\nb'", "a\nb\n"),
            ("x=1; echo ${x:-d} $((x+1))", "1 2\n"),
            ("f() { echo $1; }; f ok", "ok\n"),
        ],
    );
    // `declare` is not a builtin of sh: the command is not found.
    let result = run("sh", "declare x=1");
    assert_eq!(result.status, 127);
    let listed = run("sh", "declare x=1; echo \"[$x]\"");
    assert_eq!(listed.stdout, "[]\n");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
