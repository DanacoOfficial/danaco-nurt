// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js-test262::runner
// Responsibility:   Running one test262 test on the engine of nurt-js in its strict, sloppy or module form.
// Dependencies:     nurt-js, crate::metadata
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Running a test.
//!
//! Every form of a test runs in a new runtime and context: the harness files
//! `assert.js` and `sta.js` (not for `raw`), `doneprintHandle.js` (for
//! `async`) and the `includes` run first, then the test as a script (with
//! `"use strict";` first in the strict form) or as a module. The host gives
//! `print` and the object `$262` with `global`, `evalScript`, `gc` and
//! `detachArrayBuffer`; `createRealm` and `agent` are missing, so tests that
//! need them fail. A test longer than the time limit is interrupted and
//! fails. A negative test passes when the error of its phase has the
//! expected constructor name; an asynchronous test passes when it prints
//! `Test262:AsyncTestComplete`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nurt_js::{
    CodeKind, Context, EngineError, ErrorKind, ErrorSpec, ImportAttributes, JsResult, ModuleHost,
    ModuleSource, PromiseState, Runtime, RuntimeOptions, Scope, ScopeExt, ScriptOptions, Thrown,
    Value,
};

use crate::metadata::{self, Metadata, Phase};

/// The result of a test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every form passed.
    Pass,
    /// A form failed, with the reason.
    Fail(String),
    /// The test was not run, with the reason.
    Skip(String),
}

/// The features that the engine does not implement; tests that need them are
/// skipped.
pub const EXCLUDED_FEATURES: [&str; 9] = [
    "Temporal",
    "ShadowRealm",
    "decorators",
    "import-defer",
    "source-phase-imports",
    "explicit-resource-management",
    "Atomics.waitAsync",
    "IsHTMLDDA",
    "cross-realm",
];

/// The form in which a test runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Sloppy,
    Strict,
    Module,
}

/// Loads modules of a test from the file system.
struct FileHost;

impl ModuleHost for FileHost {
    fn resolve(
        &self,
        _scope: &mut dyn Scope,
        specifier: &str,
        referrer: &str,
        _attributes: &ImportAttributes,
    ) -> Result<String, ErrorSpec> {
        let base = Path::new(referrer).parent().unwrap_or(Path::new("."));
        let path = base.join(specifier);
        let normalized: PathBuf = path.components().collect();
        Ok(normalized.to_string_lossy().into_owned())
    }

    fn load(
        &self,
        _scope: &mut dyn Scope,
        url: &str,
        _attributes: &ImportAttributes,
    ) -> Result<ModuleSource, ErrorSpec> {
        std::fs::read_to_string(url)
            .map(ModuleSource::Text)
            .map_err(|error| {
                ErrorSpec::new(ErrorKind::Error, format!("cannot load {url}: {error}"))
            })
    }

    fn init_meta(&self, scope: &mut dyn Scope, url: &str, meta: Value) -> JsResult<()> {
        scope.set_string(meta, "url", url)
    }
}

/// Installs `print` and `$262` on the global object.
fn install_host(scope: &mut dyn Scope, printed: Rc<RefCell<Vec<String>>>) -> JsResult<()> {
    let global = scope.global();
    scope.set_method(global, "print", 1, move |scope, call| {
        let value = call.arg(scope, 0);
        let text = scope.to_rust_string(value)?;
        printed.borrow_mut().push(text);
        Ok(scope.undefined())
    })?;
    let host = scope.new_object()?;
    scope.set_named(host, "global", global)?;
    scope.set_method(host, "evalScript", 1, |scope, call| {
        let source = call.arg(scope, 0);
        let source = scope.to_rust_string(source)?;
        scope.eval_script(&source, &ScriptOptions::new("evalScript"))
    })?;
    scope.set_method(host, "gc", 0, |scope, _call| {
        scope.collect_garbage();
        Ok(scope.undefined())
    })?;
    scope.set_method(host, "detachArrayBuffer", 1, |scope, call| {
        let buffer = call.arg(scope, 0);
        scope.detach_array_buffer(buffer)?;
        Ok(scope.null())
    })?;
    scope.set_method(host, "createRealm", 0, |_scope, _call| {
        Err(Thrown::Error(ErrorSpec::new(
            ErrorKind::TypeError,
            "$262.createRealm is not supported",
        )))
    })?;
    scope.set_named(global, "$262", host)
}

fn exception_name(error: &EngineError) -> String {
    match error {
        EngineError::Exception(exception) => exception.name.clone(),
        EngineError::Terminated(_) => "timeout".to_owned(),
        other => other.to_string(),
    }
}

fn describe(error: &EngineError) -> String {
    match error {
        EngineError::Exception(exception) => format!("{}: {}", exception.name, exception.message),
        EngineError::Terminated(_) => "timeout".to_owned(),
        other => other.to_string(),
    }
}

/// Runs the harness files `names` from `harness`.
fn run_harness(context: &Context, harness: &Path, names: &[String]) -> Result<(), String> {
    for name in names {
        let text = std::fs::read_to_string(harness.join(name))
            .map_err(|error| format!("harness {name}: {error}"))?;
        context
            .run(|scope| {
                scope
                    .eval_script(&text, &ScriptOptions::new(name.clone()))
                    .map(|_| ())
            })
            .map_err(|error| format!("harness {name}: {}", describe(&error)))?;
    }
    Ok(())
}

/// Runs the queued jobs until none is left or the deadline passes.
fn drain(runtime: &Runtime, deadline: Instant) -> Result<(), EngineError> {
    while runtime.has_pending_jobs() {
        if Instant::now() > deadline {
            return Err(EngineError::Internal("timeout".to_owned()));
        }
        runtime.run_microtasks()?;
    }
    Ok(())
}

fn run_form(
    path: &Path,
    source: &str,
    metadata: &Metadata,
    harness: &Path,
    form: Form,
    limit: Duration,
) -> Result<(), String> {
    let runtime = Runtime::new(&RuntimeOptions::default()).map_err(|error| error.to_string())?;
    let deadline = Instant::now() + limit;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));
    if form == Form::Module {
        runtime.set_module_host(Some(Rc::new(FileHost)));
    }
    let context = runtime.new_context().map_err(|error| error.to_string())?;
    let printed = Rc::new(RefCell::new(Vec::new()));
    let host_printed = printed.clone();
    context
        .run(move |scope| install_host(scope, host_printed))
        .map_err(|error| describe(&error))?;
    let mut harness_files = Vec::new();
    if !metadata.has_flag("raw") {
        harness_files.push("assert.js".to_owned());
        harness_files.push("sta.js".to_owned());
    }
    if metadata.has_flag("async") {
        harness_files.push("doneprintHandle.js".to_owned());
    }
    harness_files.extend(metadata.includes.iter().cloned());
    run_harness(&context, harness, &harness_files)?;
    let body = if form == Form::Strict {
        format!("\"use strict\";\n{source}")
    } else {
        source.to_owned()
    };
    let name = path.to_string_lossy().into_owned();
    let options = ScriptOptions::new(name.clone());
    if let Some(negative) = &metadata.negative
        && negative.phase == Phase::Parse
    {
        let kind = if form == Form::Module {
            CodeKind::Module
        } else {
            CodeKind::Script
        };
        let checked = context.run(|scope| scope.check_syntax(&body, kind, &options));
        return match checked {
            Ok(()) => Err(format!("expected {} while parsing", negative.error_type)),
            Err(error) if exception_name(&error) == negative.error_type => Ok(()),
            Err(error) => Err(format!(
                "expected {}, got {}",
                negative.error_type,
                describe(&error)
            )),
        };
    }
    let result: Result<(), EngineError> = if form == Form::Module {
        let promise = context.run(|scope| {
            let promise = scope.eval_module(&body, &name)?;
            scope.persist(promise, 1)
        });
        match promise {
            Ok(kept) => drain(&runtime, deadline).and_then(|()| {
                context.run(|scope| {
                    let Some(promise) = scope.persistent_get(kept) else {
                        return Ok(());
                    };
                    scope.persistent_delete(kept);
                    if scope.promise_state(promise) == Some(PromiseState::Rejected) {
                        let reason = scope
                            .promise_result(promise)
                            .unwrap_or_else(|| scope.undefined());
                        return Err(Thrown::Value(reason));
                    }
                    Ok(())
                })
            }),
            Err(error) => Err(error),
        }
    } else {
        context
            .run(|scope| scope.eval_script(&body, &options).map(|_| ()))
            .and_then(|()| drain(&runtime, deadline))
    };
    if let Some(negative) = &metadata.negative {
        return match result {
            Ok(()) => Err(format!("expected {} at run time", negative.error_type)),
            Err(error) if exception_name(&error) == negative.error_type => Ok(()),
            Err(error) => Err(format!(
                "expected {}, got {}",
                negative.error_type,
                describe(&error)
            )),
        };
    }
    result.map_err(|error| describe(&error))?;
    if metadata.has_flag("async") {
        let lines = printed.borrow();
        if lines
            .iter()
            .any(|line| line.starts_with("Test262:AsyncTestComplete"))
        {
            return Ok(());
        }
        if let Some(failure) = lines
            .iter()
            .find(|line| line.starts_with("Test262:AsyncTestFailure"))
        {
            return Err(failure.clone());
        }
        return Err("the asynchronous test did not finish".to_owned());
    }
    Ok(())
}

/// The forms in which a test with `metadata` runs.
fn forms(metadata: &Metadata) -> Vec<Form> {
    if metadata.has_flag("module") {
        vec![Form::Module]
    } else if metadata.has_flag("raw") || metadata.has_flag("noStrict") {
        vec![Form::Sloppy]
    } else if metadata.has_flag("onlyStrict") {
        vec![Form::Strict]
    } else {
        vec![Form::Sloppy, Form::Strict]
    }
}

/// Runs the test at `path` of the test262 checkout `root` with the time limit
/// `limit` per form.
#[must_use]
pub fn run_test(root: &Path, path: &Path, limit: Duration) -> Outcome {
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => return Outcome::Fail(format!("cannot read the test: {error}")),
    };
    let metadata = metadata::parse(&source);
    if let Some(feature) = metadata
        .features
        .iter()
        .find(|feature| EXCLUDED_FEATURES.contains(&feature.as_str()))
    {
        return Outcome::Skip(format!("feature {feature}"));
    }
    if metadata.has_flag("CanBlockIsTrue") {
        return Outcome::Skip("needs an agent that can block".to_owned());
    }
    let harness = root.join("harness");
    for form in forms(&metadata) {
        if let Err(reason) = run_form(path, &source, &metadata, &harness, form, limit) {
            let label = match form {
                Form::Sloppy => "sloppy",
                Form::Strict => "strict",
                Form::Module => "module",
            };
            return Outcome::Fail(format!("{label}: {reason}"));
        }
    }
    Outcome::Pass
}

#[cfg(test)]
mod tests {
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
        std::fs::write(harness.join("sta.js"), "function $DONOTEVALUATE(){throw 'Test262: This statement should not be evaluated.';}\n").unwrap();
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
