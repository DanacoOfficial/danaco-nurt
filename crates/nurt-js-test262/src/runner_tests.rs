// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-js-test262/src/runner_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (runner_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn checkout() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let harness = root.path().join("harness");
    std::fs::create_dir_all(&harness).unwrap();
    std::fs::write(
            harness.join("assert.js"),
            "function Test262Error(m){this.message=m||'';}\nTest262Error.prototype.toString=function(){return 'Test262Error: '+this.message;};\nfunction assert(v,m){if(v!==true){throw new Test262Error(m);}}\nassert.sameValue=function(a,b,m){if(a!==b){throw new Test262Error(m);}};\n",
        )
        .unwrap();
    std::fs::write(
        harness.join("sta.js"),
        "function $DONOTEVALUATE(){throw 'Test262: This statement should not be evaluated.';}\n",
    )
    .unwrap();
    std::fs::write(
            harness.join("doneprintHandle.js"),
            "function $DONE(e){if(e){print('Test262:AsyncTestFailure:'+e);}else{print('Test262:AsyncTestComplete');}}\n",
        )
        .unwrap();
    root
}

fn write_test(root: &Path, name: &str, text: &str) -> PathBuf {
    let path = root.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn passing_failing_negative_and_async_tests() {
    let root = checkout();
    let limit = Duration::from_secs(10);
    let pass = write_test(
        root.path(),
        "pass.js",
        "/*---\ndescription: x\n---*/\nassert.sameValue(1 + 1, 2);\n",
    );
    assert_eq!(run_test(root.path(), &pass, limit), Outcome::Pass);
    let fail = write_test(
        root.path(),
        "fail.js",
        "/*---\n---*/\nassert.sameValue(1, 2, 'one is not two');\n",
    );
    assert!(matches!(
        run_test(root.path(), &fail, limit),
        Outcome::Fail(_)
    ));
    let negative = write_test(
        root.path(),
        "neg.js",
        "/*---\nnegative:\n  phase: parse\n  type: SyntaxError\n---*/\n$DONOTEVALUATE();\nvar = ;\n",
    );
    assert_eq!(run_test(root.path(), &negative, limit), Outcome::Pass);
    let strict = write_test(
        root.path(),
        "strict.js",
        "/*---\nflags: [onlyStrict]\nnegative:\n  phase: runtime\n  type: ReferenceError\n---*/\nundeclared = 1;\n",
    );
    assert_eq!(run_test(root.path(), &strict, limit), Outcome::Pass);
    let asynchronous = write_test(
        root.path(),
        "async.js",
        "/*---\nflags: [async]\n---*/\nPromise.resolve().then(function(){ $DONE(); });\n",
    );
    assert_eq!(run_test(root.path(), &asynchronous, limit), Outcome::Pass);
    let skipped = write_test(
        root.path(),
        "skip.js",
        "/*---\nfeatures: [Temporal]\n---*/\n",
    );
    assert!(matches!(
        run_test(root.path(), &skipped, limit),
        Outcome::Skip(_)
    ));
}

#[test]
fn endless_tests_time_out() {
    let root = checkout();
    let endless = write_test(
        root.path(),
        "loop.js",
        "/*---\nflags: [noStrict]\n---*/\nwhile (true) {}\n",
    );
    assert!(matches!(
        run_test(root.path(), &endless, Duration::from_millis(200)),
        Outcome::Fail(_)
    ));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
