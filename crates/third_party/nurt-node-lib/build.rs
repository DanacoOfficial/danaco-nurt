// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/third_party/nurt-node-lib/build.rs
// Responsibility:   Build script: compiles the files of lib/ to engine bytecode and generates the table of built-in modules.
// Dependencies:     nurt_js
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Build script of `nurt-node-lib`.
//!
//! The script reads every file of `lib/`, wraps it in the function that Node
//! wraps the file in (`BuiltinKind::wrap`), compiles the wrapper to bytecode
//! with `nurt-js` and writes the bytecode to `OUT_DIR`. It then writes
//! `OUT_DIR/builtins.rs`, which `src/table.rs` includes: the version from
//! `NODE_VERSION`, the bytecode version of the engine and the table of
//! `(id, bytes)` sorted by id. With the feature `source` the script embeds the
//! text of the files with `include_str!` and starts no engine.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a build script talks to Cargo through its standard output and reports a failure on its standard error"
)]

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nurt_js::{CodeKind, Runtime, RuntimeOptions, ScriptOptions};

#[allow(
    dead_code,
    unreachable_pub,
    reason = "the module is shared with the library, which uses items that the script does not"
)]
#[path = "src/kind.rs"]
mod kind;

use kind::BuiltinKind;

/// One file of `lib/`.
struct SourceFile {
    /// Id of the module: the path below `lib/` without the extension.
    id: String,
    /// Absolute path of the file.
    path: PathBuf,
}

fn main() {
    if let Err(message) = run() {
        eprintln!("error: nurt-node-lib build script: {message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let manifest_dir = PathBuf::from(var("CARGO_MANIFEST_DIR")?);
    let out_dir = PathBuf::from(var("OUT_DIR")?);
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/kind.rs");
    println!("cargo::rerun-if-changed=NODE_VERSION");
    println!("cargo::rerun-if-changed=lib");

    let version = read_version(&manifest_dir.join("NODE_VERSION"))?;
    let mut files = Vec::new();
    collect(&manifest_dir.join("lib"), "", &mut files)?;
    if files.is_empty() {
        return Err("the directory lib/ holds no file".to_owned());
    }
    files.sort_by(|left, right| left.id.as_bytes().cmp(right.id.as_bytes()));

    let source_mode = env::var_os("CARGO_FEATURE_SOURCE").is_some();
    let mut table = String::new();
    let _ = writeln!(table, "pub(crate) const NODE_VERSION: &str = {version:?};");
    if source_mode {
        let _ = writeln!(
            table,
            "pub(crate) const BYTECODE_VERSION: Option<u32> = None;"
        );
        let _ = writeln!(table, "pub(crate) static ENTRIES: &[Builtin] = &[");
        for file in &files {
            let path = path_text(&file.path)?;
            let _ = writeln!(
                table,
                "    Builtin {{ id: {:?}, payload: Payload::Source(include_str!({path:?})) }},",
                file.id
            );
        }
    } else {
        let compiled = compile(&files)?;
        let bytecode_dir = out_dir.join("bytecode");
        fs::create_dir_all(&bytecode_dir).map_err(|error| error.to_string())?;
        let _ = writeln!(
            table,
            "pub(crate) const BYTECODE_VERSION: Option<u32> = Some({});",
            compiled.bytecode_version
        );
        let _ = writeln!(table, "pub(crate) static ENTRIES: &[Builtin] = &[");
        for (index, (file, bytes)) in files.iter().zip(&compiled.bytes).enumerate() {
            let target = bytecode_dir.join(format!("{index:04}.bin"));
            fs::write(&target, bytes).map_err(|error| error.to_string())?;
            let path = path_text(&target)?;
            let _ = writeln!(
                table,
                "    Builtin {{ id: {:?}, payload: Payload::Bytecode(include_bytes!({path:?})) }},",
                file.id
            );
        }
    }
    table.push_str("];\n");
    fs::write(out_dir.join("builtins.rs"), table).map_err(|error| error.to_string())
}

fn var(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("the variable {name} is not set"))
}

/// Reads and validates `NODE_VERSION`: `MAJOR.MINOR.PATCH`.
fn read_version(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let version = text.trim();
    let parts: Vec<&str> = version.split('.').collect();
    let valid = parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    if !valid {
        return Err(format!(
            "NODE_VERSION holds {version:?}, expected MAJOR.MINOR.PATCH"
        ));
    }
    Ok(version.to_owned())
}

/// Collects the files of `directory` recursively. Every file has to be a
/// `.js` file: the library holds no ES module and no other kind of file.
fn collect(directory: &Path, prefix: &str, files: &mut Vec<SourceFile>) -> Result<(), String> {
    let entries =
        fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let name = entry
            .file_name()
            .to_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("{}: the name is not valid UTF-8", path.display()))?;
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if file_type.is_dir() {
            collect(&path, &format!("{prefix}{name}/"), files)?;
        } else if let Some(stem) = name.strip_suffix(".js") {
            files.push(SourceFile {
                id: format!("{prefix}{stem}"),
                path,
            });
        } else {
            return Err(format!("{}: only .js files belong in lib/", path.display()));
        }
    }
    Ok(())
}

fn path_text(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{}: the path is not valid UTF-8", path.display()))
}

/// Bytecode of every file, in the order of the files, and the bytecode
/// version of the engine that produced it.
struct Compiled {
    bytes: Vec<Vec<u8>>,
    bytecode_version: u32,
}

fn compile(files: &[SourceFile]) -> Result<Compiled, String> {
    let runtime = Runtime::with_engine(nurt_js::default_engine(), &RuntimeOptions::unlimited())
        .map_err(|error| format!("cannot start the engine: {error}"))?;
    let info = runtime.info();
    if !info.capabilities.bytecode {
        return Err(format!(
            "the engine {} cannot compile bytecode; build with the feature `source`",
            info.name
        ));
    }
    let context = runtime
        .new_context()
        .map_err(|error| format!("cannot create a context: {error}"))?;
    let mut bytes = Vec::with_capacity(files.len());
    for file in files {
        let body = fs::read_to_string(&file.path)
            .map_err(|error| format!("{}: {error}", file.path.display()))?;
        let wrapped = BuiltinKind::from_id(&file.id).wrap(&body);
        let options = ScriptOptions::new(format!("node:{}", file.id));
        let code = context
            .run(|scope| scope.compile_bytecode(&wrapped, CodeKind::Script, &options))
            .map_err(|error| format!("node:{}: {error}", file.id))?;
        bytes.push(code);
    }
    Ok(Compiled {
        bytes,
        bytecode_version: info.bytecode_version,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
