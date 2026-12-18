// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/cli.rs
// Responsibility:   Command line of the setup program: parsing of the arguments of the silent mode and of the internal switches.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Command line of the setup program.
//!
//! The options follow the table of section 11 of the design and the variables of `install.ps1`.
//! Both forms `--name value` and `--name=value` are accepted; `/S` and `/D=<dir>` are accepted
//! for compatibility with other setup programs.

use std::path::PathBuf;

use crate::model::{Options, Scope};

/// Parsed command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Cli {
    /// Silent mode: no window, no splash.
    pub(crate) silent: bool,
    /// Undoes the setup instead of installing.
    pub(crate) undo: bool,
    /// Installs the same version again over an installation (Repair).
    pub(crate) repair: bool,
    /// Puts back the previous version that the last update kept in `<root>\backup`.
    pub(crate) restore: bool,
    /// Scope of the installation.
    pub(crate) scope: Option<Scope>,
    /// Folder of `nurt.exe`.
    pub(crate) dir: Option<String>,
    /// Leaves `PATH` unchanged.
    pub(crate) no_path: bool,
    /// Leaves the documentation out.
    pub(crate) no_docs: bool,
    /// No Start menu shortcuts.
    pub(crate) no_start_menu: bool,
    /// Shortcut on the desktop.
    pub(crate) desktop: bool,
    /// Shortcut in the Quick Launch folder.
    pub(crate) quick_launch: bool,
    /// Profile of Windows Terminal.
    pub(crate) terminal_profile: bool,
    /// Makes the profile the default profile of Windows Terminal.
    pub(crate) terminal_default: bool,
    /// Tab completion in PowerShell.
    pub(crate) completions: bool,
    /// Interpreter names, `ComSpec` and file types (off by default).
    pub(crate) interpreters: bool,
    /// No interpreter names, no `ComSpec` and no file types.
    pub(crate) no_interpreters: bool,
    /// Replaces `cmd.exe` through Image File Execution Options (all users).
    pub(crate) replace_cmd: bool,
    /// No first configuration.
    pub(crate) no_config: bool,
    /// Removes the configuration of the user when undoing.
    pub(crate) remove_config: bool,
    /// Version that the user expects; it must be the version of the setup.
    pub(crate) version: Option<String>,
    /// Opens the wizard without the splash.
    pub(crate) no_animation: bool,
    /// Log file.
    pub(crate) log: Option<PathBuf>,
    /// The process was started elevated by the wizard.
    pub(crate) elevated: bool,
    /// File with the state of the wizard that elevated itself.
    pub(crate) resume: Option<PathBuf>,
    /// Job file of the elevated worker.
    pub(crate) worker: Option<PathBuf>,
    /// SHA-256 sum of the job file of the elevated worker; the worker refuses a file that differs.
    pub(crate) job_sha256: Option<String>,
    /// Directory of the copy of the uninstaller that runs from the temporary directory.
    pub(crate) from_temp: Option<PathBuf>,
    /// Prints the usage.
    pub(crate) help: bool,
}

/// Usage text.
pub(crate) const USAGE: &str = "Danaco Nurt setup\n\
\n\
Usage: setup [/S] [options]\n\
\n\
  /S, --silent              no window, no splash; the exit code reports the result\n\
  --scope user|machine      for the current user (default) or for all users\n\
  --dir <path>, /D=<path>   folder of nurt.exe\n\
  --no-path                 leave PATH unchanged\n\
  --no-docs                 do not install the documentation\n\
  --no-start-menu           no Start menu shortcuts\n\
  --desktop                 shortcut on the desktop\n\
  --quick-launch            shortcut in the Quick Launch folder\n\
  --terminal-profile        add the Windows Terminal profile\n\
  --terminal-default        make the profile the default of Windows Terminal\n\
  --completions             tab completion in PowerShell\n\
  --interpreters            nurt in place of cmd, PowerShell, bash and Node.js (off by default)\n\
  --no-interpreters         no cmd.exe, pwsh.exe, node.exe and the other names, no ComSpec\n\
  --replace-cmd             replace cmd.exe everywhere (IFEO; all users only; implies --interpreters)\n\
  --no-config               do not write nurt.toml\n\
  --version <X.Y.Z>         version to install; the setup carries exactly one\n\
  --no-animation            open the wizard without the splash\n\
  --repair                  install the same version again over an installation\n\
  --restore-previous        put back the version that the last update kept in backup\n\
  --undo                    reverse the setup log\n\
  --remove-config           remove nurt.toml too when undoing\n\
  --log <file>              log file\n\
  -h, --help                this text\n\
\n\
Exit codes: 0 done, 1 failed and rolled back, 2 invalid arguments,\n\
3 requirements not met, 4 administrator approval declined.\n";

/// A switch without a value: its names and the field of `Cli` that it sets.
type Flag = (&'static [&'static str], fn(&mut Cli) -> &mut bool);

/// A switch with a value: its name and the function that stores the value in
/// `Cli`, or refuses it with a message.
type Valued = (&'static str, fn(&mut Cli, String) -> Result<(), String>);

/// The switches without a value.
const FLAGS: [Flag; 20] = [
    (&["/s", "--silent", "--quiet"], |cli| &mut cli.silent),
    (&["--no-path"], |cli| &mut cli.no_path),
    (&["--no-docs"], |cli| &mut cli.no_docs),
    (&["--no-start-menu"], |cli| &mut cli.no_start_menu),
    (&["--desktop"], |cli| &mut cli.desktop),
    (&["--quick-launch"], |cli| &mut cli.quick_launch),
    (&["--terminal-profile"], |cli| &mut cli.terminal_profile),
    (&["--terminal-default"], |cli| &mut cli.terminal_default),
    (&["--completions"], |cli| &mut cli.completions),
    (&["--interpreters"], |cli| &mut cli.interpreters),
    (&["--no-interpreters"], |cli| &mut cli.no_interpreters),
    (&["--replace-cmd"], |cli| &mut cli.replace_cmd),
    (&["--no-config"], |cli| &mut cli.no_config),
    (&["--remove-config"], |cli| &mut cli.remove_config),
    (&["--no-animation", "--noanim"], |cli| &mut cli.no_animation),
    (&["--repair"], |cli| &mut cli.repair),
    (&["--restore-previous"], |cli| &mut cli.restore),
    (&["--undo", "--uninstall", "/uninstall"], |cli| {
        &mut cli.undo
    }),
    (&["--elevated"], |cli| &mut cli.elevated),
    (&["-h", "--help", "/?"], |cli| &mut cli.help),
];

/// The switches with a value, given as the next argument or after `=`.
const VALUED: [Valued; 8] = [
    ("--dir", |cli, value| {
        cli.dir = Some(value);
        Ok(())
    }),
    ("--scope", |cli, value| {
        cli.scope = Some(scope_of(&value)?);
        Ok(())
    }),
    ("--version", |cli, value| {
        if !is_version(&value) {
            return Err(format!("invalid version: {value}; use MAJOR.MINOR.PATCH"));
        }
        cli.version = Some(value);
        Ok(())
    }),
    ("--log", |cli, value| {
        cli.log = Some(PathBuf::from(value));
        Ok(())
    }),
    ("--resume", |cli, value| {
        cli.resume = Some(PathBuf::from(value));
        Ok(())
    }),
    ("--worker", |cli, value| {
        cli.worker = Some(PathBuf::from(value));
        Ok(())
    }),
    ("--job-sha256", |cli, value| {
        cli.job_sha256 = Some(value);
        Ok(())
    }),
    ("--from-temp", |cli, value| {
        cli.from_temp = Some(PathBuf::from(value));
        Ok(())
    }),
];

/// Parses the arguments after the program name; an unknown switch, a missing
/// or invalid value is refused with a message for the user.
pub(crate) fn parse(arguments: &[String]) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut index = 0;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        index += 1;
        let (name, inline) = split_value(argument);
        let lower = name.to_ascii_lowercase();
        if let Some((_, field)) = FLAGS
            .iter()
            .find(|(names, _)| names.contains(&lower.as_str()))
        {
            *field(&mut cli) = true;
            continue;
        }
        if lower == "/d" {
            cli.dir = Some(inline.ok_or("/D needs a value: /D=<path>")?);
            continue;
        }
        let Some((_, store)) = VALUED.iter().find(|(valued, _)| *valued == lower) else {
            return Err(format!("unknown argument: {argument}"));
        };
        let value = match inline {
            Some(value) => value,
            None => {
                let next = arguments
                    .get(index)
                    .ok_or_else(|| format!("{name} needs a value"))?;
                index += 1;
                next.clone()
            }
        };
        store(&mut cli, value)?;
    }
    Ok(cli)
}

/// The scope named by `text`, `user` or `machine` in any case; any other text
/// is refused with a message for the user.
fn scope_of(text: &str) -> Result<Scope, String> {
    match text.to_ascii_lowercase().as_str() {
        "user" => Ok(Scope::User),
        "machine" => Ok(Scope::Machine),
        other => Err(format!("invalid scope: {other}; use user or machine")),
    }
}

/// `MAJOR.MINOR.PATCH` with an optional pre-release or build suffix.
pub(crate) fn is_version(text: &str) -> bool {
    let core = text.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty() && part.chars().all(|character| character.is_ascii_digit())
        })
        && text[core.len()..].chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '+' | '.')
        })
}

/// The options that the command line chooses, starting from the defaults of the wizard.
pub(crate) fn options_of(cli: &Cli, base: Options) -> Options {
    Options {
        scope: cli.scope.unwrap_or(base.scope),
        dir: cli.dir.clone().unwrap_or(base.dir),
        path: !cli.no_path && base.path,
        docs: !cli.no_docs && base.docs,
        start_menu: !cli.no_start_menu && base.start_menu,
        desktop: cli.desktop || base.desktop,
        quick_launch: cli.quick_launch || base.quick_launch,
        terminal_profile: cli.terminal_profile || cli.terminal_default || base.terminal_profile,
        terminal_default: cli.terminal_default || base.terminal_default,
        completions: cli.completions || base.completions,
        write_config: !cli.no_config && base.write_config,
        config: base.config,
        interpreters: !cli.no_interpreters
            && (cli.interpreters || cli.replace_cmd || base.interpreters),
        replace_cmd: cli.replace_cmd || base.replace_cmd,
    }
}

/// Splits `--name=value` and `/D=value` at the first equals sign.
fn split_value(argument: &str) -> (String, Option<String>) {
    if (argument.starts_with("--") || argument.starts_with('/'))
        && let Some((name, value)) = argument.split_once('=')
    {
        return (name.to_string(), Some(value.trim_matches('"').to_string()));
    }
    (argument.to_string(), None)
}

/// Quotes an argument for a command line of Windows.
pub(crate) fn quote(argument: &str) -> String {
    if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
        return argument.to_string();
    }
    let mut quoted = String::from("\"");
    let mut backslashes = 0;
    for character in argument.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                quoted.push_str(&"\\".repeat(backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            other => {
                quoted.push_str(&"\\".repeat(backslashes));
                quoted.push(other);
                backslashes = 0;
            }
        }
    }
    quoted.push_str(&"\\".repeat(backslashes * 2));
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the arguments `list` as owned texts, as the process receives them.
    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|item| (*item).to_string()).collect()
    }

    /// The silent switch, a scope, a folder after `=` and two switches are all read.
    #[test]
    fn silent_with_options() {
        let cli = parse(&args(&[
            "/S",
            "--scope",
            "machine",
            "--dir=C:\\Program Files\\Nurt\\bin",
            "--no-path",
            "--desktop",
        ]))
        .unwrap_or_default();
        assert!(cli.silent && cli.no_path && cli.desktop);
        assert_eq!(cli.scope, Some(Scope::Machine));
        assert_eq!(cli.dir.as_deref(), Some("C:\\Program Files\\Nurt\\bin"));
    }

    /// The names are off by default; `--interpreters` turns them on, `--no-interpreters` off,
    /// and the replacement of `cmd.exe`, which applies only to the scope of all users, implies
    /// them.
    #[test]
    fn interpreter_switches_change_the_options() {
        let defaults = options_of(&Cli::default(), Options::default());
        assert!(!defaults.interpreters && !defaults.replace_cmd);
        let cli = parse(&args(&["/S", "--interpreters"])).unwrap_or_default();
        assert!(options_of(&cli, Options::default()).interpreters);
        let cli = parse(&args(&["/S", "--no-interpreters", "--replace-cmd"])).unwrap_or_default();
        assert!(cli.no_interpreters && cli.replace_cmd);
        let options = options_of(&cli, Options::default());
        assert!(!options.interpreters && options.replace_cmd);
        assert!(!options.replaces_cmd());
        let cli = parse(&args(&["--scope", "machine", "--replace-cmd"])).unwrap_or_default();
        assert!(options_of(&cli, Options::default()).replaces_cmd());
    }

    /// The NSIS forms `/s` and `/D=<path>` work together with `--undo`.
    #[test]
    fn nsis_style_directory_and_undo() {
        let cli = parse(&args(&["/s", "/D=C:/Tools/Nurt/bin", "--undo"])).unwrap_or_default();
        assert!(cli.silent && cli.undo);
        assert_eq!(cli.dir.as_deref(), Some("C:/Tools/Nurt/bin"));
    }

    /// An unknown switch, a switch without its value and invalid values are refused.
    #[test]
    fn rejects_unknown_and_incomplete() {
        assert!(parse(&args(&["--bogus"])).is_err());
        assert!(parse(&args(&["--scope"])).is_err());
        assert!(parse(&args(&["--scope", "everyone"])).is_err());
        assert!(parse(&args(&["--version", "1.2"])).is_err());
    }

    /// A version has three numbers and may carry a pre-release or build suffix.
    #[test]
    fn versions_have_three_numbers() {
        assert!(is_version("0.1.2") && is_version("1.2.3-rc.1") && is_version("1.2.3+build.5"));
        assert!(!is_version("1.2") && !is_version("a.b.c") && !is_version("1.2.3."));
    }

    /// Quoting doubles the backslashes before a quote and at the end, as Windows reads them.
    #[test]
    fn quoting_follows_the_rules_of_windows() {
        assert_eq!(quote("plain"), "plain");
        assert_eq!(quote("C:\\a b\\"), "\"C:\\a b\\\\\"");
        assert_eq!(quote("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(quote(""), "\"\"");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
