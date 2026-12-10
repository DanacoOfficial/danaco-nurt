// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/options.rs
// Responsibility:   Parsing of the command line of the node personality.
// Dependencies:     nurt_node_bindings, crate::exit_code
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing of the command line of the node personality.
//!
//! [`parse_args`] turns the arguments after the program name into
//! [`NodeOptions`]. It follows the grammar of Node.js:
//!
//! * options come first and end at the first argument that does not start
//!   with `-`, at `--`, or at the single `-`;
//! * options that take a value accept `--name value` and `--name=value`;
//!   underscores in a long name stand for dashes;
//! * the first argument after the options is the script, unless `-e`, `-p` or
//!   `-` was given; everything after it is the arguments of the script.
//!
//! The module holds the options that the host acts on today. An option that
//! Node accepts and that has no effect in the host (`--no-addons`,
//! `--preserve-symlinks`, the V8 options that scripts pass) is recorded in
//! [`NodeOptions::passthrough`] and accepted. An unknown option is
//! [`OptionsError::BadOption`], which ends the process with code 9.

use nurt_node_bindings::{NodeFlags, UnhandledRejections};

use crate::exit_code;

/// Type of the source of `-e`, `-p` and the standard input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputType {
    /// CommonJS script (the default).
    CommonJs,
    /// ES module.
    Module,
}

/// Options and arguments of one start of the node personality.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeOptions {
    /// File to run; `None` for `-e`, `-p`, `-` and the interactive mode.
    pub script: Option<String>,
    /// Arguments after the script, or after the options when there is no
    /// script.
    pub script_args: Vec<String>,
    /// Code of `-e` and `-p`.
    pub eval: Option<String>,
    /// `-p`: print the result of the code.
    pub print: bool,
    /// `-c`: check the syntax and exit.
    pub check: bool,
    /// `-` was given: read the code from the standard input.
    pub read_stdin: bool,
    /// `-i`: enter the interactive mode even when a script is given.
    pub interactive: bool,
    /// `-v`: print the version and exit.
    pub show_version: bool,
    /// `-h`: print the help and exit.
    pub show_help: bool,
    /// Modules of `-r`, in order.
    pub require: Vec<String>,
    /// Modules of `--import`, in order.
    pub import: Vec<String>,
    /// `--input-type`.
    pub input_type: InputType,
    /// Files of `--env-file`, in order.
    pub env_files: Vec<String>,
    /// `--title`.
    pub title: Option<String>,
    /// Values of `--disable-warning`.
    pub disabled_warnings: Vec<String>,
    /// Options that are accepted and have no effect in the host, as given.
    pub passthrough: Vec<String>,
    /// Options and their values as given before the script, the content of
    /// `process.execArgv`.
    pub exec_argv: Vec<String>,
    /// Options that the runtime and the bindings read.
    pub flags: NodeFlags,
}

impl Default for NodeOptions {
    /// Creates the default options.
    fn default() -> NodeOptions {
        NodeOptions {
            script: None,
            script_args: Vec::new(),
            eval: None,
            print: false,
            check: false,
            read_stdin: false,
            interactive: false,
            show_version: false,
            show_help: false,
            require: Vec::new(),
            import: Vec::new(),
            input_type: InputType::CommonJs,
            env_files: Vec::new(),
            title: None,
            disabled_warnings: Vec::new(),
            passthrough: Vec::new(),
            exec_argv: Vec::new(),
            flags: NodeFlags::default(),
        }
    }
}

impl NodeOptions {
    /// `true` when no script, code or standard input was given and the host
    /// enters the interactive mode.
    pub fn is_interactive_session(&self) -> bool {
        self.script.is_none() && self.eval.is_none() && !self.read_stdin
    }
}

/// Failure to parse the command line.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OptionsError {
    /// The option is unknown.
    #[error("node: bad option: {option}")]
    BadOption {
        /// The option as given.
        option: String,
    },
    /// The option needs a value and the command line ends.
    #[error("node: {option} requires an argument")]
    MissingValue {
        /// The option as given.
        option: String,
    },
    /// The value of the option is not valid.
    #[error("node: invalid value for {option}: {value}")]
    InvalidValue {
        /// The option as given.
        option: String,
        /// The value as given.
        value: String,
    },
}

impl OptionsError {
    /// Exit code of the process for this failure.
    pub const fn exit_code(&self) -> i32 {
        exit_code::INVALID_ARGUMENT
    }
}

/// Options that Node accepts and the host accepts without acting on them.
const PASSTHROUGH_FLAGS: &[&str] = &[
    "--abort-on-uncaught-exception",
    "--allow-natives-syntax",
    "--expose-gc",
    "--force-context-aware",
    "--harmony",
    "--no-addons",
    "--no-extra-info-on-fatal-exception",
    "--no-force-async-hooks-checks",
    "--no-global-search-paths",
    "--no-webstorage",
    "--pending-deprecation",
    "--preserve-symlinks",
    "--preserve-symlinks-main",
    "--trace-exit",
    "--trace-sigint",
    "--trace-uncaught",
    "--use-strict",
    "--watch",
    "--watch-preserve-output",
    "--webstorage",
    "--zero-fill-buffers",
];

/// Options that take a value and that the host accepts without acting on
/// them.
const PASSTHROUGH_VALUE_FLAGS: &[&str] = &[
    "--redirect-warnings",
    "--stack-trace-limit",
    "--secure-heap",
    "--secure-heap-min",
    "--icu-data-dir",
    "--openssl-config",
    "--tls-cipher-list",
    "--dns-result-order",
    "--heapsnapshot-signal",
    "--report-signal",
    "--watch-path",
    "--trace-event-categories",
    "--localstorage-file",
];

/// Parses the arguments after the program name.
pub fn parse_args(args: &[String]) -> Result<NodeOptions, OptionsError> {
    let mut options = NodeOptions::default();
    let mut index = 0;
    while let Some(argument) = args.get(index).map(String::as_str) {
        if argument == "--" {
            index += 1;
            break;
        }
        if argument == "-" {
            options.read_stdin = true;
            index += 1;
            break;
        }
        if !argument.starts_with('-') {
            break;
        }
        let next = parse_option(args, index, &mut options)?;
        options
            .exec_argv
            .extend(args.get(index..next).unwrap_or_default().iter().cloned());
        index = next;
    }
    let rest = args.get(index..).unwrap_or_default();
    if options.eval.is_some() || options.read_stdin {
        options.script_args = rest.to_vec();
    } else if let Some((script, script_args)) = rest.split_first() {
        options.script = Some(script.clone());
        options.script_args = script_args.to_vec();
    }
    Ok(options)
}

/// Splits `--name=value` into the name with underscores replaced by dashes and
/// the inline value; a short option or an option without `=` has no inline
/// value.
fn split_option(argument: &str) -> (String, Option<String>) {
    if argument.starts_with("--") {
        let (name, value) = match argument.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (argument, None),
        };
        (name.replace('_', "-"), value)
    } else {
        (argument.to_owned(), None)
    }
}

/// Takes the value of an option: the inline value or the next argument.
/// Returns the value and the index after it.
fn take_value(
    args: &[String],
    index: usize,
    name: &str,
    inline: Option<String>,
) -> Result<(String, usize), OptionsError> {
    if let Some(value) = inline {
        return Ok((value, index + 1));
    }
    match args.get(index + 1) {
        Some(value) => Ok((value.clone(), index + 2)),
        None => Err(OptionsError::MissingValue {
            option: name.to_owned(),
        }),
    }
}

/// Parses the value of the option as a size.
fn parse_size(name: &str, value: &str) -> Result<usize, OptionsError> {
    value
        .trim()
        .parse::<usize>()
        .map_err(|_| OptionsError::InvalidValue {
            option: name.to_owned(),
            value: value.to_owned(),
        })
}

/// Parses the option at `index` and returns the index of the next argument.
fn parse_option(
    args: &[String],
    index: usize,
    options: &mut NodeOptions,
) -> Result<usize, OptionsError> {
    let current = args.get(index).cloned().unwrap_or_default();
    let (name, inline) = split_option(&current);
    let name = name.as_str();
    match name {
        "-e" | "--eval" => {
            let (code, next) = take_value(args, index, name, inline)?;
            options.eval = Some(code);
            Ok(next)
        }
        "-p" | "--print" | "-pe" => {
            let (code, next) = take_value(args, index, name, inline)?;
            options.print = true;
            options.eval = Some(code);
            Ok(next)
        }
        "-c" | "--check" => {
            options.check = true;
            Ok(index + 1)
        }
        "-v" | "--version" => {
            options.show_version = true;
            Ok(index + 1)
        }
        "-h" | "--help" => {
            options.show_help = true;
            Ok(index + 1)
        }
        "-i" | "--interactive" => {
            options.interactive = true;
            Ok(index + 1)
        }
        "-r" | "--require" => {
            let (module, next) = take_value(args, index, name, inline)?;
            options.require.push(module);
            Ok(next)
        }
        "--import" => {
            let (module, next) = take_value(args, index, name, inline)?;
            options.import.push(module);
            Ok(next)
        }
        "-C" | "--conditions" => {
            let (condition, next) = take_value(args, index, name, inline)?;
            options.flags.conditions.push(condition);
            Ok(next)
        }
        "--input-type" => {
            let (value, next) = take_value(args, index, name, inline)?;
            options.input_type = match value.as_str() {
                "commonjs" => InputType::CommonJs,
                "module" => InputType::Module,
                _ => {
                    return Err(OptionsError::InvalidValue {
                        option: name.to_owned(),
                        value,
                    });
                }
            };
            Ok(next)
        }
        "--env-file" | "--env-file-if-exists" => {
            let (file, next) = take_value(args, index, name, inline)?;
            options.env_files.push(file);
            Ok(next)
        }
        "--title" => {
            let (title, next) = take_value(args, index, name, inline)?;
            options.title = Some(title);
            Ok(next)
        }
        "--disable-warning" => {
            let (code, next) = take_value(args, index, name, inline)?;
            options.disabled_warnings.push(code);
            Ok(next)
        }
        "--unhandled-rejections" => {
            let (value, next) = take_value(args, index, name, inline)?;
            options.flags.unhandled_rejections =
                UnhandledRejections::parse(&value).ok_or(OptionsError::InvalidValue {
                    option: name.to_owned(),
                    value,
                })?;
            Ok(next)
        }
        "--stack-size" => {
            let (value, next) = take_value(args, index, name, inline)?;
            options.flags.stack_size_kib = parse_size(name, &value)?;
            Ok(next)
        }
        "--max-old-space-size" => {
            let (value, next) = take_value(args, index, name, inline)?;
            options.flags.max_old_space_mib = parse_size(name, &value)?;
            Ok(next)
        }
        "--no-warnings" => {
            options.flags.no_warnings = true;
            Ok(index + 1)
        }
        "--trace-warnings" => {
            options.flags.trace_warnings = true;
            Ok(index + 1)
        }
        "--no-deprecation" => {
            options.flags.no_deprecation = true;
            Ok(index + 1)
        }
        "--trace-deprecation" => {
            options.flags.trace_deprecation = true;
            Ok(index + 1)
        }
        "--throw-deprecation" => {
            options.flags.throw_deprecation = true;
            Ok(index + 1)
        }
        "--enable-source-maps" => {
            options.flags.enable_source_maps = true;
            Ok(index + 1)
        }
        _ if name.starts_with("--experimental-") => {
            options.flags.experimental.push(current.clone());
            Ok(index + 1)
        }
        _ if name.starts_with("--no-experimental-") => {
            options.passthrough.push(current.clone());
            Ok(index + 1)
        }
        _ if PASSTHROUGH_FLAGS.contains(&name) => {
            options.passthrough.push(current.clone());
            Ok(index + 1)
        }
        _ if PASSTHROUGH_VALUE_FLAGS.contains(&name) => {
            let (value, next) = take_value(args, index, name, inline)?;
            options.passthrough.push(format!("{name}={value}"));
            Ok(next)
        }
        _ => Err(OptionsError::BadOption { option: current }),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
