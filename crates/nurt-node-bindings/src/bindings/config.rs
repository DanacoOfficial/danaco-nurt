// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/config.rs
// Responsibility:   The internalBinding('config') binding: the build configuration flags that lib/ tests.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `config` binding.
//!
//! The flags of `src/node_config.cc` that `lib/` reads, fixed for this build:
//!
//! * `hasInspector` is `false`: the runtime has no inspector, so `lib/` never
//!   loads `inspector`, `internal/inspector/*` or the `--inspect` options;
//! * `hasIntl` is `true` and `hasSmallICU` is `false`: the binding `icu` stands
//!   in for ICU, so `TextDecoder` and `util.getStringWidth` use its converters
//!   and its width table;
//! * `hasOpenSSL` is `true`: the binding `crypto` provides the cryptography;
//! * `hasNodeOptions` is `true`, `hasTracing` is `false`, `noBrowserGlobals` is
//!   `false`, `isDebugBuild` and `fipsMode` are `false`, `bits` is the pointer
//!   width.
//!
//! `getDefaultLocale()` returns the locale of the process (`LC_ALL`,
//! `LC_MESSAGES`, `LANG`), reduced to a BCP 47 tag, or `en-US`. `variables`
//! carries the entries of `process.config.variables` that `lib/` reads.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;

/// Defines the flags and the function of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let flags: [(&str, bool); 9] = [
        ("hasInspector", false),
        ("hasIntl", true),
        ("hasSmallICU", false),
        ("hasOpenSSL", true),
        ("hasNodeOptions", true),
        ("hasTracing", false),
        ("noBrowserGlobals", false),
        ("isDebugBuild", false),
        ("fipsMode", false),
    ];
    for (name, flag) in flags {
        scope.set_bool(exports, name, flag)?;
    }
    scope.set_number(exports, "bits", f64::from(usize::BITS))?;
    scope.set_method(exports, "getDefaultLocale", 0, default_locale)?;
    let variables = scope.new_object()?;
    scope.set_bool(variables, "node_use_openssl", true)?;
    scope.set_bool(variables, "node_use_v8_platform", false)?;
    scope.set_bool(variables, "node_shared", false)?;
    scope.set_number(variables, "v8_enable_i18n_support", 1.0)?;
    scope.set_number(variables, "node_module_version", 147.0)?;
    scope.set_named(exports, "variables", variables)?;
    Ok(())
}

/// Returns the default locale.
fn default_locale(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    let tag = raw
        .as_deref()
        .map(language_tag)
        .filter(|tag| !tag.is_empty())
        .unwrap_or_else(|| "en-US".to_string());
    scope.string(&tag)
}

/// Reduces `pl_PL.UTF-8@euro` to `pl-PL`; `C` and `POSIX` give an empty tag.
fn language_tag(locale: &str) -> String {
    let base = locale.split(['.', '@']).next().unwrap_or("");
    if base == "C" || base == "POSIX" {
        return String::new();
    }
    base.replace('_', "-")
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
