// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::integrations::ext
// Responsibility:   The `ext` subcommand: installation, update, removal, listing and trusted keys of extensions.
// Dependencies:     nurt_core, nurt_ext
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `ext` subcommand: installation, update, removal, listing and trusted
//! keys of extensions.
//!
//! The forms are `ext list [--format text|json]`, `ext install [SOURCE]
//! [--replace] [--sha256 HEX] [--signature FILE] [--registry URL]
//! [--no-lock]`, `ext update [NAME] [--registry URL]`, `ext remove NAME
//! [--no-lock]` and `ext trust KEY | FILE | --list`. The source is a
//! directory, an archive, an address, a Git repository or a registry entry;
//! see [`super::ext_packages`] and `docs/reference/extensions.md`. The
//! extension directory is the key `ext.dir` of the configuration, by default
//! `ext` in the configuration directory of the user.

use std::io::Write;
use std::path::{Path, PathBuf};

use nurt_core::config::{ConfigLoader, ConfigSources};
use nurt_core::paths::PlatformPaths;
use nurt_core::registry::standard_registry;
use nurt_core::system::SystemHost;
use nurt_ext::locations::ExtLocations;
use nurt_ext::package::{add_trusted_key, list_trusted_keys};
use nurt_ext::register::core_names;
use nurt_ext::store::{ExtListing, ExtStore};

use super::ext_packages::{
    EngineFetch, Fetch, InstallArgs, Offline, forget, install_locked, install_source, update,
};
use crate::app::{CliError, EngineSource, Io};

/// Output format of `ext list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListFormat {
    /// One line per extension.
    Text,
    /// A JSON array of the listings.
    Json,
}

/// Operation of `ext trust`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustAction {
    /// Lists the trusted keys.
    List,
    /// Adds a key given as text or as a file of keys.
    Add(String),
}

/// A parsed form of `ext`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Lists the installed extensions.
    List(ListFormat),
    /// Installs an extension, or the packages of the lock file.
    Install(InstallArgs),
    /// Installs newer versions of the registry packages of the lock file.
    Update {
        /// The package to update; every registry package without a name.
        name: Option<String>,
        /// Address of the registry.
        registry: Option<String>,
    },
    /// Removes an installed extension.
    Remove {
        /// Name of the extension.
        name: String,
        /// Delete its entry from the lock file.
        lock: bool,
    },
    /// Shows or extends the trusted keys.
    Trust(TrustAction),
}

const USAGE: &str = "use `ext list`, `ext install [SOURCE]`, `ext update [NAME]`, `ext remove NAME` or `ext trust KEY`";

/// Parses the arguments of `ext`.
///
/// # Errors
///
/// Returns a usage error for a missing or unknown operation, a missing or
/// repeated operand and an unknown option.
pub fn parse(args: &[String]) -> Result<Action, CliError> {
    let Some((operation, rest)) = args.split_first() else {
        return Err(CliError::Usage(format!(
            "`ext` needs an operation; {USAGE}"
        )));
    };
    match operation.as_str() {
        "list" => parse_list(rest),
        "install" => parse_install(rest),
        "update" => parse_update(rest),
        "remove" => parse_remove(rest),
        "trust" => parse_trust(rest),
        other => Err(CliError::Usage(format!(
            "unknown operation `{other}` of `ext`; {USAGE}"
        ))),
    }
}

/// Parses the arguments of the list action.
fn parse_list(args: &[String]) -> Result<Action, CliError> {
    let mut format = None;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if word != "--format" {
            return Err(CliError::Usage(format!(
                "unknown argument `{word}` of `ext list`"
            )));
        }
        let name = words
            .next()
            .ok_or_else(|| CliError::Usage("`--format` needs a value".to_owned()))?;
        let chosen = match name.as_str() {
            "text" => ListFormat::Text,
            "json" => ListFormat::Json,
            other => {
                return Err(CliError::Usage(format!(
                    "unknown format `{other}`; use `text` or `json`"
                )));
            }
        };
        if format.replace(chosen).is_some() {
            return Err(CliError::Usage(
                "`ext list` takes `--format` only once".to_owned(),
            ));
        }
    }
    Ok(Action::List(format.unwrap_or(ListFormat::Text)))
}

/// Operands, valued options and flags of a command line.
type SplitWords = (Vec<String>, Vec<(String, String)>, Vec<String>);

/// Splits `--name value` and `--name=value` options from operands; `flags`
/// are the options without a value and `valued` those with one.
fn split_words(
    command: &str,
    args: &[String],
    flags: &[&str],
    valued: &[&str],
) -> Result<SplitWords, CliError> {
    let mut operands = Vec::new();
    let mut values: Vec<(String, String)> = Vec::new();
    let mut set_flags: Vec<String> = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let (name, inline) = match word.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (word.as_str(), None),
        };
        if flags.contains(&name) {
            if inline.is_some() || set_flags.iter().any(|known| known == name) {
                return Err(CliError::Usage(format!(
                    "`ext {command}` takes `{name}` once and without a value"
                )));
            }
            set_flags.push(name.to_owned());
        } else if valued.contains(&name) {
            let value = match inline {
                Some(value) => value,
                None => words
                    .next()
                    .cloned()
                    .ok_or_else(|| CliError::Usage(format!("`{name}` needs a value")))?,
            };
            if values.iter().any(|(known, _)| known == name) {
                return Err(CliError::Usage(format!(
                    "`ext {command}` takes `{name}` only once"
                )));
            }
            values.push((name.to_owned(), value));
        } else if word.starts_with('-') {
            return Err(CliError::Usage(format!(
                "unknown argument `{word}` of `ext {command}`"
            )));
        } else {
            operands.push(word.clone());
        }
    }
    Ok((operands, values, set_flags))
}

/// Returns the value of the option.
fn value_of(values: &[(String, String)], name: &str) -> Option<String> {
    values
        .iter()
        .find(|(known, _)| known == name)
        .map(|(_, value)| value.clone())
}

/// Parses the arguments of the install action.
fn parse_install(args: &[String]) -> Result<Action, CliError> {
    let (operands, values, flags) = split_words(
        "install",
        args,
        &["--replace", "--no-lock"],
        &["--sha256", "--signature", "--registry"],
    )?;
    if operands.len() > 1 {
        return Err(CliError::Usage("`ext install` takes one source".to_owned()));
    }
    let replace = flags.iter().any(|flag| flag == "--replace");
    let source = operands.into_iter().next();
    if source.is_none() && !values.is_empty() {
        return Err(CliError::Usage(
            "`ext install` without a source takes no `--sha256`, `--signature` or `--registry`"
                .to_owned(),
        ));
    }
    Ok(Action::Install(InstallArgs {
        source,
        replace,
        sha256: value_of(&values, "--sha256"),
        signature: value_of(&values, "--signature").map(PathBuf::from),
        registry: value_of(&values, "--registry"),
        lock: !flags.iter().any(|flag| flag == "--no-lock"),
    }))
}

/// Parses the arguments of the update action.
fn parse_update(args: &[String]) -> Result<Action, CliError> {
    let (operands, values, _) = split_words("update", args, &[], &["--registry"])?;
    if operands.len() > 1 {
        return Err(CliError::Usage(
            "`ext update` takes one extension name".to_owned(),
        ));
    }
    Ok(Action::Update {
        name: operands.into_iter().next(),
        registry: value_of(&values, "--registry"),
    })
}

/// Parses the arguments of the remove action.
fn parse_remove(args: &[String]) -> Result<Action, CliError> {
    let (operands, _, flags) = split_words("remove", args, &["--no-lock"], &[])?;
    match operands.as_slice() {
        [name] => Ok(Action::Remove {
            name: name.clone(),
            lock: !flags.iter().any(|flag| flag == "--no-lock"),
        }),
        _ => Err(CliError::Usage(
            "`ext remove` takes one extension name".to_owned(),
        )),
    }
}

/// Parses the arguments of the trust action.
fn parse_trust(args: &[String]) -> Result<Action, CliError> {
    let (operands, _, flags) = split_words("trust", args, &["--list"], &[])?;
    let list = flags.iter().any(|flag| flag == "--list");
    match (list, operands.as_slice()) {
        (true, []) => Ok(Action::Trust(TrustAction::List)),
        (false, [key]) => Ok(Action::Trust(TrustAction::Add(key.clone()))),
        _ => Err(CliError::Usage(
            "`ext trust` takes `--list` or one public key or file of keys".to_owned(),
        )),
    }
}

/// Returns the locations of the extensions.
fn locations() -> Result<ExtLocations, CliError> {
    let host = SystemHost::detect();
    let config_dir = PlatformPaths::for_host(&host)
        .user_file
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            CliError::Failure(
                "the account has no home directory; set `NURT_EXT_DIR` to an absolute path"
                    .to_owned(),
            )
        })?;
    let loaded = ConfigLoader::new(&ConfigSources::new(), &host)?.load(None)?;
    Ok(ExtLocations::from_config(
        &loaded.config().ext,
        &config_dir,
    )?)
}

/// Opens the store of the extensions.
fn store() -> Result<ExtStore, CliError> {
    let registry = standard_registry()?;
    Ok(ExtStore::new(locations()?, core_names(&registry)))
}

/// Writes the listing of the extensions.
fn write_listing(out: &mut dyn Write, listing: &ExtListing) -> std::io::Result<()> {
    match &listing.problem {
        Some(problem) => writeln!(out, "{}\tunusable\t{problem}", listing.name),
        None => writeln!(
            out,
            "{}\t{}\t{}\t{}",
            listing.name,
            listing.version.as_deref().unwrap_or_default(),
            listing.api.as_deref().unwrap_or_default(),
            listing.commands.join(" ")
        ),
    }
}

/// The key lines of a file of keys, or the key itself when `operand` is not a
/// file.
fn key_lines(operand: &str) -> Result<Vec<String>, CliError> {
    let path = Path::new(operand);
    let text = if path.is_file() {
        std::fs::read_to_string(path).map_err(|error| {
            CliError::Failure(format!("cannot read {}: {error}", path.display()))
        })?
    } else {
        operand.to_owned()
    };
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect())
}

/// Applies the trust action to the store.
fn trust(store: &ExtStore, action: &TrustAction, out: &mut dyn Write) -> Result<(), CliError> {
    match action {
        TrustAction::List => {
            for key in list_trusted_keys(store.locations())? {
                writeln!(out, "{}\t{}", key.fingerprint, key.algorithm)?;
            }
        }
        TrustAction::Add(operand) => {
            let lines = key_lines(operand)?;
            if lines.is_empty() {
                return Err(CliError::Usage("`ext trust` found no key".to_owned()));
            }
            for line in &lines {
                let fingerprint = add_trusted_key(store.locations(), line)?;
                writeln!(out, "trusted {fingerprint}")?;
            }
        }
    }
    Ok(())
}

/// Executes a parsed form of `ext` and writes its result to `out`.
///
/// # Errors
///
/// Returns the error of the extension store, the error of the configuration,
/// the reason a package could not be fetched or verified, or a failure when
/// the output cannot be written.
pub fn execute(action: &Action, out: &mut dyn Write, fetch: &dyn Fetch) -> Result<u8, CliError> {
    let store = store()?;
    match action {
        Action::List(format) => {
            let listings = store.list()?;
            match format {
                ListFormat::Json => {
                    let text = serde_json::to_string_pretty(&listings).map_err(|error| {
                        CliError::Failure(format!("cannot render the listing: {error}"))
                    })?;
                    writeln!(out, "{text}")?;
                }
                ListFormat::Text => {
                    for listing in &listings {
                        write_listing(out, listing)?;
                    }
                }
            }
        }
        Action::Install(args) => match &args.source {
            Some(source) => install_source(&store, fetch, out, source, args)?,
            None => install_locked(&store, fetch, out)?,
        },
        Action::Update { name, registry } => {
            update(&store, fetch, out, name.as_deref(), registry.as_deref())?;
        }
        Action::Remove { name, lock } => {
            let dir = store.remove(name)?;
            writeln!(out, "removed {name} from {}", dir.display())?;
            if *lock {
                forget(name)?;
            }
        }
        Action::Trust(action) => trust(&store, action, out)?,
    }
    Ok(0)
}

/// Runs `nurt ext` and writes its result to the standard output. This entry
/// point reads no address: a registry, an address and the packages of a lock
/// file need [`run_with_engine`].
///
/// # Errors
///
/// Returns a usage error for invalid arguments, and the error of the
/// extension store, of the configuration or of the output otherwise.
pub fn run(args: &[String]) -> Result<u8, CliError> {
    let action = parse(args)?;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    execute(&action, &mut out, &Offline)
}

/// Runs `nurt ext` with the streams of the invocation; an address is
/// downloaded by the engine that `source` opens, when one is needed.
///
/// # Errors
///
/// Returns a usage error for invalid arguments, and the error of the
/// extension store, of the configuration, of the download or of the output
/// otherwise.
pub fn run_with_engine(
    args: &[String],
    io: &mut Io<'_>,
    source: &dyn EngineSource,
) -> Result<u8, CliError> {
    let action = parse(args)?;
    let fetch = EngineFetch::new(io.terminal, source);
    execute(&action, &mut *io.out, &fetch)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits the text into words.
    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// Returns whether the result is a usage error.
    fn is_usage(result: Result<Action, CliError>) -> bool {
        matches!(result, Err(CliError::Usage(_)))
    }

    /// Builds the install action of the source.
    fn install(source: Option<&str>, replace: bool) -> Action {
        Action::Install(InstallArgs {
            source: source.map(str::to_owned),
            replace,
            sha256: None,
            signature: None,
            registry: None,
            lock: true,
        })
    }

    /// Covers the case: list defaults to text and takes one format.
    #[test]
    fn list_defaults_to_text_and_takes_one_format() {
        assert_eq!(parse(&words("list")), Ok(Action::List(ListFormat::Text)));
        assert_eq!(
            parse(&words("list --format json")),
            Ok(Action::List(ListFormat::Json))
        );
        assert_eq!(
            parse(&words("list --format text")),
            Ok(Action::List(ListFormat::Text))
        );
    }

    /// Covers the case: list rejects other arguments and repeated formats.
    #[test]
    fn list_rejects_other_arguments_and_repeated_formats() {
        for bad in [
            "list --format",
            "list --format yaml",
            "list --format json --format text",
            "list --json",
            "list extra",
        ] {
            assert!(is_usage(parse(&words(bad))), "{bad}");
        }
    }

    /// Covers the case: install takes one source and an optional replace.
    #[test]
    fn install_takes_one_source_and_an_optional_replace() {
        assert_eq!(
            parse(&words("install ./pack")),
            Ok(install(Some("./pack"), false))
        );
        assert_eq!(
            parse(&words("install --replace ./pack")),
            Ok(install(Some("./pack"), true))
        );
        assert_eq!(
            parse(&words("install ./pack --replace")),
            parse(&words("install --replace ./pack"))
        );
        assert_eq!(parse(&words("install")), Ok(install(None, false)));
    }

    /// Covers the case: install takes the options of a package.
    #[test]
    fn install_takes_the_options_of_a_package() {
        let parsed = parse(&words(
            "install acme@^1.2 --registry https://example.org/ext --sha256=abc --signature a.sig --no-lock",
        ))
        .unwrap();
        assert_eq!(
            parsed,
            Action::Install(InstallArgs {
                source: Some("acme@^1.2".to_owned()),
                replace: false,
                sha256: Some("abc".to_owned()),
                signature: Some(PathBuf::from("a.sig")),
                registry: Some("https://example.org/ext".to_owned()),
                lock: false,
            })
        );
    }

    /// Covers the case: install rejects a missing second or unknown operand.
    #[test]
    fn install_rejects_a_missing_second_or_unknown_operand() {
        for bad in [
            "install a b",
            "install --replace --replace a",
            "install --force a",
            "install --sha256",
            "install --sha256 a --sha256 b c",
            "install --no-lock=1 a",
            "install --registry https://example.org",
            "install --sha256 abc",
        ] {
            assert!(is_usage(parse(&words(bad))), "{bad}");
        }
    }

    /// Covers the case: install keeps a directory with multi byte characters.
    #[test]
    fn install_keeps_a_directory_with_multi_byte_characters() {
        let args = vec![
            "install".to_owned(),
            "r\u{f3}\u{17c}ne/\u{1f600}".to_owned(),
        ];
        assert_eq!(
            parse(&args),
            Ok(install(Some("r\u{f3}\u{17c}ne/\u{1f600}"), false))
        );
    }

    /// Covers the case: update takes an optional name and a registry.
    #[test]
    fn update_takes_an_optional_name_and_a_registry() {
        assert_eq!(
            parse(&words("update")),
            Ok(Action::Update {
                name: None,
                registry: None
            })
        );
        assert_eq!(
            parse(&words("update acme --registry https://example.org/ext")),
            Ok(Action::Update {
                name: Some("acme".to_owned()),
                registry: Some("https://example.org/ext".to_owned())
            })
        );
        assert!(is_usage(parse(&words("update a b"))));
    }

    /// Covers the case: remove takes exactly one name that is not an option.
    #[test]
    fn remove_takes_exactly_one_name_that_is_not_an_option() {
        assert_eq!(
            parse(&words("remove tools")),
            Ok(Action::Remove {
                name: "tools".to_owned(),
                lock: true
            })
        );
        assert_eq!(
            parse(&words("remove tools --no-lock")),
            Ok(Action::Remove {
                name: "tools".to_owned(),
                lock: false
            })
        );
        for bad in ["remove", "remove a b", "remove --all"] {
            assert!(is_usage(parse(&words(bad))), "{bad}");
        }
    }

    /// Covers the case: trust takes a list option or one key.
    #[test]
    fn trust_takes_a_list_option_or_one_key() {
        assert_eq!(
            parse(&words("trust --list")),
            Ok(Action::Trust(TrustAction::List))
        );
        assert_eq!(
            parse(&words("trust keys.pub")),
            Ok(Action::Trust(TrustAction::Add("keys.pub".to_owned())))
        );
        for bad in ["trust", "trust --list keys.pub", "trust a b"] {
            assert!(is_usage(parse(&words(bad))), "{bad}");
        }
    }

    /// Covers the case: an operation is required and must be known.
    #[test]
    fn an_operation_is_required_and_must_be_known() {
        assert!(is_usage(parse(&[])));
        assert!(is_usage(parse(&words("upgrade"))));
        assert!(is_usage(parse(&words("List"))));
    }

    /// Covers the case: run rejects invalid arguments before it touches the store.
    #[test]
    fn run_rejects_invalid_arguments_before_it_touches_the_store() {
        assert!(matches!(run(&[]), Err(CliError::Usage(_))));
        assert!(matches!(run(&words("remove")), Err(CliError::Usage(_))));
    }

    /// Covers the case: the lines of a file of keys skip comments and empty lines.
    #[test]
    fn the_lines_of_a_file_of_keys_skip_comments_and_empty_lines() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("keys.pub");
        std::fs::write(
            &file,
            "# keys\n\nssh-ed25519 AAAA one\n  ssh-ed25519 BBBB two  \n",
        )
        .unwrap();
        let lines = key_lines(&file.to_string_lossy()).unwrap();
        assert_eq!(lines, ["ssh-ed25519 AAAA one", "ssh-ed25519 BBBB two"]);
        assert_eq!(key_lines("ssh-ed25519 CCCC").unwrap(), ["ssh-ed25519 CCCC"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
