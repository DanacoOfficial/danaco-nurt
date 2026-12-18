// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::doctor
// Responsibility:   The `doctor` subcommand: a table of checks of the installation.
// Dependencies:     comfy_table, nurt_contracts, nurt_core
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `doctor` subcommand: a table of checks of the installation.

use comfy_table::{Table, presets};
use nurt_contracts::config::CONFIG_FILE_VAR;
use nurt_contracts::envelope::is_absolute_path;
use nurt_core::Engine;
use nurt_core::paths::PlatformPaths;

use crate::EngineSource;
use crate::app::{CliError, Context, Io};
use crate::args::SUBCOMMANDS;
use crate::exit;
use crate::integrations;
use crate::text;

/// Name of the file created and removed to test that the state directory is
/// writable.
const PROBE_FILE: &str = ".doctor-probe";

/// Outcome of one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Ok,
    Unavailable,
    Failed,
}

impl Verdict {
    /// Returns the label of the verdict.
    fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Unavailable => "unavailable",
            Self::Failed => "failed",
        }
    }
}

struct Check {
    name: String,
    verdict: Verdict,
    detail: String,
}

/// Builds the check with the name, the verdict and the detail.
fn check(name: &str, verdict: Verdict, detail: impl Into<String>) -> Check {
    Check {
        name: name.to_owned(),
        verdict,
        detail: detail.into(),
    }
}

/// Checks the state directory of the engine.
fn state_directory(engine: &Engine) -> Check {
    let Some(state) = engine.state_dir() else {
        return check("state directory", Verdict::Unavailable, "not configured");
    };
    let probe = state.root().join(PROBE_FILE);
    let outcome = std::fs::write(&probe, b"").and_then(|()| std::fs::remove_file(&probe));
    let path = state.root().display();
    match outcome {
        Ok(()) => check("state directory", Verdict::Ok, format!("{path}, writable")),
        Err(error) => check(
            "state directory",
            Verdict::Failed,
            format!("{path}, not writable: {error}"),
        ),
    }
}

/// Checks the configuration files of the engine source.
fn configuration_files(source: &dyn EngineSource) -> Vec<Check> {
    let paths = PlatformPaths::for_host(source.host().as_ref());
    [("system", paths.system_file), ("user", paths.user_file)]
        .into_iter()
        .map(|(level, file)| {
            let name = format!("{level} configuration");
            match file {
                Some(path) if path.is_file() => {
                    check(&name, Verdict::Ok, path.display().to_string())
                }
                Some(path) => check(&name, Verdict::Ok, format!("{}, absent", path.display())),
                None => check(&name, Verdict::Unavailable, "no location on this host"),
            }
        })
        .collect()
}

/// Checks the file named by `NURT_CONFIG`, which the engine reads after the
/// user file. As for the engine, an empty value names no file and a relative
/// path is refused.
fn named_configuration_file(source: &dyn EngineSource) -> Check {
    let name = format!("{CONFIG_FILE_VAR} file");
    let value = source
        .host()
        .env_var(CONFIG_FILE_VAR)
        .filter(|value| !value.is_empty());
    let Some(value) = value else {
        return check(&name, Verdict::Ok, "not set");
    };
    let path = std::path::PathBuf::from(value);
    if !is_absolute_path(&path.to_string_lossy()) {
        check(
            &name,
            Verdict::Failed,
            format!("{}, not an absolute path", path.display()),
        )
    } else if path.is_file() {
        check(&name, Verdict::Ok, path.display().to_string())
    } else {
        check(
            &name,
            Verdict::Failed,
            format!("{}, absent", path.display()),
        )
    }
}

/// Checks that every key of the configuration is defined by the format: a
/// key with a typing error is ignored by the engine, so it is named here.
fn configuration_keys(engine: &Engine) -> Check {
    let unknown: Vec<String> = engine
        .loaded_config()
        .notes()
        .iter()
        .filter(|note| note.kind == nurt_contracts::config::ConfigNoteKind::UnknownKey)
        .map(|note| format!("{} in {}", note.key, note.origin))
        .collect();
    if unknown.is_empty() {
        check("configuration keys", Verdict::Ok, "every key is known")
    } else {
        check(
            "configuration keys",
            Verdict::Failed,
            format!("unknown, ignored: {}", unknown.join("; ")),
        )
    }
}

/// Builds the check of the component from its outcome.
fn component(name: &str, outcome: Result<(), nurt_contracts::error::Error>) -> Check {
    match outcome {
        Ok(()) => check(name, Verdict::Ok, "available"),
        Err(error) => check(name, Verdict::Unavailable, error.code.as_str()),
    }
}

/// The features of the engine and the Cargo features that link components.
fn features(engine: &[String]) -> String {
    let linked = integrations::COMPONENTS
        .iter()
        .filter(|component| component.linked)
        .filter_map(|component| component.feature)
        .chain(cfg!(feature = "mcp-http").then_some("mcp-http"))
        .chain(cfg!(feature = "stub").then_some("stub"));
    let mut all: Vec<&str> = engine.iter().map(String::as_str).chain(linked).collect();
    // Several subcommands share one feature (`sh` and `bash`); name it once.
    let mut seen: Vec<&str> = Vec::new();
    all.retain(|feature| {
        let first = !seen.contains(feature);
        seen.push(feature);
        first
    });
    if all.is_empty() {
        "none".to_owned()
    } else {
        all.join(", ")
    }
}

/// Runs the engine checks and returns them as a list of named results.
fn gather(context: &Context, source: &dyn EngineSource) -> Vec<Check> {
    let engine = &context.engine;
    let info = engine.info();
    let os = serde_json::to_value(info.os)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
    let mut checks = vec![
        check("version", Verdict::Ok, text::VERSION),
        check(
            "platform",
            Verdict::Ok,
            format!("{os} {}", info.architecture),
        ),
        check(
            "formats",
            Verdict::Ok,
            format!(
                "ast {}, bound {}, report {}, envelope {}, config {}",
                info.formats.ast,
                info.formats.bound,
                info.formats.report,
                info.formats.envelope,
                info.formats.config
            ),
        ),
        check("features", Verdict::Ok, features(&info.features)),
        state_directory(engine),
    ];
    checks.extend(configuration_files(source));
    checks.push(named_configuration_file(source));
    checks.push(configuration_keys(engine));
    checks.push(services_check(&info.services));
    checks.push(trash_check(context));
    if let Some(note) = engine.volume_note() {
        checks.push(check("volumes", Verdict::Unavailable, note));
    }
    checks.push(component(
        "language front end",
        engine.describe("core", None).map(|_| ()),
    ));
    checks.push(file_system_features(engine));
    checks.extend(
        SUBCOMMANDS
            .iter()
            .filter(|name| !integrations::is_connected(name))
            .map(|name| unconnected(name)),
    );
    checks
}

/// The check of the file system of the state directory: its type and the
/// features that the trash and the atomic writes use, or unavailable when the
/// engine cannot describe the volume.
fn file_system_features(engine: &Engine) -> Check {
    const NAME: &str = "file system features";
    let Some(volume) = engine.state_volume() else {
        return check(
            NAME,
            Verdict::Unavailable,
            "the volume of the state directory is not described",
        );
    };
    let features = volume.features;
    let present: Vec<&str> = [
        (features.exchange, "exchange"),
        (features.rename_noreplace, "rename_noreplace"),
        (features.hardlink, "hardlink"),
        (features.reflink, "reflink"),
        (features.xattr, "xattr"),
        (features.acl, "acl"),
        (features.durable_metadata, "durable_metadata"),
        (features.case_sensitive, "case_sensitive"),
    ]
    .into_iter()
    .filter_map(|(has, name)| has.then_some(name))
    .collect();
    let listed = if present.is_empty() {
        "none".to_owned()
    } else {
        present.join(", ")
    };
    check(NAME, Verdict::Ok, format!("{}: {listed}", volume.fs_type))
}

/// The check of the service groups of the engine: unavailable when it reports none.
fn services_check(services: &[String]) -> Check {
    check(
        "services",
        if services.is_empty() {
            Verdict::Unavailable
        } else {
            Verdict::Ok
        },
        if services.is_empty() {
            "none".to_owned()
        } else {
            services.join(", ")
        },
    )
}

/// The check of the trash: unavailable with the causes of the failure when the trash did not start, otherwise the check of the space query.
fn trash_check(context: &Context) -> Check {
    let engine = &context.engine;
    match engine.log_problem() {
        Some(problem) => {
            let mut detail = format!("the trash did not start: {problem}");
            let causes = crate::repl::recovery_causes(problem);
            if !causes.is_empty() {
                detail.push_str("; causes: ");
                detail.push_str(&causes.join("; "));
            }
            check("trash", Verdict::Unavailable, detail)
        }
        None => component("trash", engine.space(None).map(|_| ())),
    }
}

/// The check of a subcommand whose component is not connected: whether the
/// crate of the component is linked, or the feature that links it.
fn unconnected(name: &str) -> Check {
    let detail = match integrations::component(name) {
        Some(component) if component.linked && component.feature.is_some() => {
            "linked, not available in this build".to_owned()
        }
        Some(component) => match component.feature {
            Some(feature) => format!("not available in this build; needs the feature `{feature}`"),
            None => "not available in this build".to_owned(),
        },
        None => "not available in this build".to_owned(),
    };
    check(&format!("subcommand {name}"), Verdict::Unavailable, detail)
}

/// Prints the checks of the installation.
///
/// # Errors
///
/// Returns the reason the engine cannot be opened or the output cannot be
/// written.
pub fn run(args: &[String], io: &mut Io<'_>, source: &dyn EngineSource) -> Result<u8, CliError> {
    if !args.is_empty() {
        return Err(CliError::Usage("`doctor` takes no arguments".to_owned()));
    }
    let context = match Context::open(io.terminal, source) {
        Ok(context) => context,
        Err(error) => {
            // The configuration files are the usual reason the engine does
            // not open, so their checks are printed before the error, which
            // keeps its message and its exit code.
            write_table(io, &without_engine(&error, source))?;
            return Err(error);
        }
    };
    let checks = gather(&context, source);
    write_table(io, &checks)?;
    let failed = checks.iter().any(|entry| entry.verdict == Verdict::Failed);
    Ok(if failed { exit::FAILURE } else { exit::SUCCESS })
}

/// The checks that need no engine, and the failed check of the engine with
/// the reason it did not open.
fn without_engine(error: &CliError, source: &dyn EngineSource) -> Vec<Check> {
    let reason = match error {
        CliError::Language(error) => error.to_string(),
        CliError::Usage(message) | CliError::Unavailable(message) | CliError::Failure(message) => {
            message.clone()
        }
    };
    let mut checks = vec![check("version", Verdict::Ok, text::VERSION)];
    checks.extend(configuration_files(source));
    checks.push(named_configuration_file(source));
    checks.push(check("engine", Verdict::Failed, reason));
    checks
}

/// Writes the checks as a table.
fn write_table(io: &mut Io<'_>, checks: &[Check]) -> Result<(), CliError> {
    let mut table = Table::new();
    table.load_style(presets::NOTHING);
    table.set_header(["check", "result", "detail"]);
    for entry in checks {
        table.add_row([
            entry.name.as_str(),
            entry.verdict.label(),
            entry.detail.as_str(),
        ]);
    }
    writeln!(io.out, "{table}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: verdicts have their labels.
    #[test]
    fn verdicts_have_their_labels() {
        assert_eq!(Verdict::Ok.label(), "ok");
        assert_eq!(Verdict::Unavailable.label(), "unavailable");
        assert_eq!(Verdict::Failed.label(), "failed");
    }

    /// Covers the case: features of a build without any are none only when nothing is linked.
    #[test]
    fn features_of_a_build_without_any_are_none_only_when_nothing_is_linked() {
        let linked = integrations::COMPONENTS
            .iter()
            .any(|component| component.linked && component.feature.is_some());
        let expected = !linked && !cfg!(feature = "mcp-http") && !cfg!(feature = "stub");
        assert_eq!(features(&[]) == "none", expected);
    }

    /// Covers the case: features name every linked component.
    #[test]
    fn features_name_every_linked_component() {
        let text = features(&[]);
        let listed: Vec<&str> = text.split(", ").collect();
        for component in integrations::COMPONENTS {
            if let Some(feature) = component.feature {
                assert_eq!(listed.contains(&feature), component.linked, "{feature}");
            }
        }
        assert_eq!(listed.contains(&"mcp-http"), cfg!(feature = "mcp-http"));
    }

    /// Covers the case: a feature shared by subcommands is named once.
    #[test]
    fn a_feature_shared_by_subcommands_is_named_once() {
        let text = features(&[]);
        let listed: Vec<&str> = text.split(", ").collect();
        for feature in &listed {
            assert_eq!(listed.iter().filter(|name| *name == feature).count(), 1);
        }
    }

    /// Covers the case: features of the engine come first.
    #[test]
    fn features_of_the_engine_come_first() {
        let text = features(&["fixtures".to_owned()]);
        assert!(text.starts_with("fixtures"), "{text}");
        assert!(!text.contains("none"), "{text}");
    }

    /// Covers the case: unconnected subcommand names the feature that links it.
    #[test]
    fn unconnected_subcommand_names_the_feature_that_links_it() {
        let check = unconnected("mcp");
        assert_eq!(check.name, "subcommand mcp");
        assert_eq!(check.verdict, Verdict::Unavailable);
        if cfg!(feature = "mcp") {
            assert_eq!(check.detail, "linked, not available in this build");
        } else {
            assert!(check.detail.contains("needs the feature `mcp`"));
        }
    }

    /// Covers the case: unconnected subcommand without a feature has no hint.
    #[test]
    fn unconnected_subcommand_without_a_feature_has_no_hint() {
        for name in ["serve", "ext", "unknown"] {
            assert_eq!(unconnected(name).detail, "not available in this build");
        }
    }

    /// Covers the case: component check reports the error code of a missing part.
    #[test]
    fn component_check_reports_the_error_code_of_a_missing_part() {
        let missing = component(
            "trash",
            Err(nurt_contracts::error::Error::new(
                nurt_contracts::error::ErrorCode::Unsupported,
                "no trash",
            )),
        );
        assert_eq!(missing.verdict, Verdict::Unavailable);
        assert_eq!(missing.detail, "E_UNSUPPORTED");
        let present = component("trash", Ok(()));
        assert_eq!(
            (present.verdict, present.detail.as_str()),
            (Verdict::Ok, "available")
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
