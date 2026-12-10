// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/options.rs
// Responsibility:   Options of runtimes, scripts and modules, and the description of an engine.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Options of runtimes, scripts and modules, and the description of an engine.

/// Default stack limit of a runtime in KiB, the default of `--stack-size`.
pub const DEFAULT_STACK_SIZE_KIB: usize = 984;

/// Default heap limit of a runtime in MiB, the default of `--max-old-space-size`.
pub const DEFAULT_MAX_OLD_SPACE_MIB: usize = 2048;

/// Options of a new runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeOptions {
    /// Limit of the memory that the engine allocates, in bytes; `None` for no
    /// limit. The option `--max-old-space-size=n` maps to `n * 1024 * 1024`.
    pub memory_limit: Option<usize>,
    /// Limit of the native stack that script execution may use, in bytes;
    /// `None` leaves the limit of the engine. The option `--stack-size=n` maps
    /// to `n * 1024`. The thread that runs the runtime has to own a stack at
    /// least as large as this limit plus a margin for the native frames.
    pub stack_limit: Option<usize>,
    /// Number of allocated bytes after which the engine starts a collection;
    /// `None` leaves the default of the engine.
    pub gc_threshold: Option<usize>,
}

impl RuntimeOptions {
    /// Options with the limits of Node: 2048 MiB of heap and 984 KiB of stack.
    pub const fn node_defaults() -> RuntimeOptions {
        RuntimeOptions {
            memory_limit: Some(DEFAULT_MAX_OLD_SPACE_MIB * 1024 * 1024),
            stack_limit: Some(DEFAULT_STACK_SIZE_KIB * 1024),
            gc_threshold: None,
        }
    }

    /// Options without any limit; the engine uses its own defaults.
    pub const fn unlimited() -> RuntimeOptions {
        RuntimeOptions {
            memory_limit: None,
            stack_limit: None,
            gc_threshold: None,
        }
    }

    /// Sets the heap limit from a value in MiB, the unit of
    /// `--max-old-space-size`.
    #[must_use]
    pub const fn with_max_old_space_mib(mut self, mib: usize) -> RuntimeOptions {
        self.memory_limit = Some(mib.saturating_mul(1024 * 1024));
        self
    }

    /// Sets the stack limit from a value in KiB, the unit of `--stack-size`.
    #[must_use]
    pub const fn with_stack_size_kib(mut self, kib: usize) -> RuntimeOptions {
        self.stack_limit = Some(kib.saturating_mul(1024));
        self
    }
}

impl Default for RuntimeOptions {
    /// Returns the default options of the runtime.
    fn default() -> RuntimeOptions {
        RuntimeOptions::node_defaults()
    }
}

/// Options of the compilation of a script or a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptOptions {
    /// File name that appears in stack traces and in `Error.prototype.stack`.
    pub filename: String,
    /// Number of the first line of the source, counted from 1. A value above 1
    /// shifts the reported line numbers by the difference; the backend
    /// implements the shift without changing the source text the user sees. A
    /// value of 0 is treated as 1.
    pub first_line: u32,
    /// Compile in strict mode regardless of a directive in the source.
    pub strict: bool,
}

impl ScriptOptions {
    /// Options with the file name and the first line 1.
    pub fn new(filename: impl Into<String>) -> ScriptOptions {
        ScriptOptions {
            filename: filename.into(),
            first_line: 1,
            strict: false,
        }
    }

    /// Sets the number of the first line.
    #[must_use]
    pub fn with_first_line(mut self, first_line: u32) -> ScriptOptions {
        self.first_line = first_line;
        self
    }

    /// Requests strict mode.
    #[must_use]
    pub fn strict(mut self) -> ScriptOptions {
        self.strict = true;
        self
    }
}

/// Kind of source that [`Scope::compile_bytecode`](crate::Scope::compile_bytecode)
/// translates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeKind {
    /// Source of a script. The bytecode runs with
    /// [`Scope::eval_bytecode`](crate::Scope::eval_bytecode), which returns the
    /// completion value of the script; a script that consists of a function
    /// expression yields the function.
    Script,
    /// Source of an ES module. The bytecode is given to the engine as
    /// [`ModuleSource::Bytecode`](crate::ModuleSource::Bytecode) or evaluated
    /// with [`Scope::eval_module_bytecode`](crate::Scope::eval_module_bytecode).
    Module,
}

/// Capabilities of a backend that the layers above can query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// The engine reports promise lifecycle events (`PromiseHook`).
    pub promise_hooks: bool,
    /// Weak persistent handles are held through the `WeakRef` mechanism of the
    /// engine and are released when the collector runs.
    pub weak_references: bool,
    /// `SharedArrayBuffer` and `Atomics` exist and memory can be shared with
    /// other runtimes of the process.
    pub shared_memory: bool,
    /// The engine reports the rejection of promises that have no handler.
    pub rejection_tracking: bool,
    /// The engine can compile source to bytecode and run it again.
    pub bytecode: bool,
    /// `Intl` is available in the engine.
    pub intl: bool,
    /// The engine compiles hot code to machine code.
    pub jit: bool,
}

/// Description of a backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineInfo {
    /// Identifier of the engine, for example `"quickjs-ng"`.
    pub name: &'static str,
    /// Version of the engine library, for example `"0.11.0"`.
    pub version: &'static str,
    /// Identifier of the bytecode format; bytecode produced under one value is
    /// not valid under another.
    pub bytecode_version: u32,
    /// Capabilities of the backend.
    pub capabilities: Capabilities,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
