// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings.rs
// Responsibility:   The list of internal bindings: one module and one line per binding.
// Dependencies:     crate::registry
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The list of internal bindings.
//!
//! # Adding a binding
//!
//! 1. Create `src/bindings/<name>.rs`, where `<name>` is the name that
//!    `internalBinding('<name>')` takes (for example `fs`, `os`,
//!    `process_methods`, `tcp_wrap`). A binding that needs several files uses
//!    `src/bindings/<name>/mod.rs` instead.
//! 2. Give the module one public function with the signature of
//!    [`RegisterFn`](crate::registry::RegisterFn):
//!
//!    ```ignore
//!    pub fn register(
//!        scope: &mut dyn Scope,
//!        environment: &Environment,
//!        exports: Value,
//!    ) -> JsResult<()>
//!    ```
//!
//!    The function defines functions, constants and classes on `exports`. It
//!    runs once per runtime, the first time that `internalBinding('<name>')`
//!    is called.
//! 3. Add the line `<name>,` to the invocation of `declare_bindings!` below,
//!    in alphabetical order. The invocation declares the module and appends it
//!    to the table that [`internal_binding`](crate::registry::internal_binding)
//!    searches. No other file changes.
//!
//! A binding reaches the loop, the process data and the exit state through the
//! [`Environment`](crate::environment::Environment) argument, reports failures
//! with the constructors of [`errors`](crate::errors) and
//! [`uv`](crate::uv), and starts blocking work with
//! [`LoopCore::submit_work`](crate::loop_api::LoopCore::submit_work).

use crate::registry::BindingDef;

pub(crate) mod ipc_handle;
pub(crate) mod permission_guard;

/// Declares the binding modules and builds the table of definitions.
macro_rules! declare_bindings {
    ($($name:ident,)*) => {
        $(
            pub mod $name;
        )*

        /// Table of every binding, searched by `internal_binding`.
        pub(crate) static ALL: &[BindingDef] = &[
            $(
                BindingDef { name: stringify!($name), register: $name::register },
            )*
        ];
    };
}

declare_bindings! {
    async_context_frame,
    async_wrap,
    blob,
    block_list,
    buffer,
    builtins,
    cares_wrap,
    cjs_lexer,
    config,
    constants,
    contextify,
    credentials,
    crypto,
    diagnostics_channel,
    encoding_binding,
    errors,
    fs,
    fs_dir,
    fs_event_wrap,
    heap_utils,
    http2,
    http_parser,
    icu,
    inspector,
    internal_only_v8,
    ipc_serdes,
    js_stream,
    locks,
    messaging,
    mksnapshot,
    module_wrap,
    modules,
    options,
    os,
    performance,
    permission,
    pipe_wrap,
    process_methods,
    process_wrap,
    profiler,
    report,
    sea,
    serdes,
    signal_wrap,
    spawn_sync,
    stream_pipe,
    stream_wrap,
    string_decoder,
    symbols,
    task_queue,
    tcp_wrap,
    timers,
    tls_wrap,
    trace_events,
    tty_wrap,
    types,
    udp_wrap,
    url,
    url_pattern,
    util,
    uv,
    v8,
    wasi,
    wasm_web_api,
    watchdog,
    webassembly,
    webstorage,
    worker,
    zlib,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
