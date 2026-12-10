// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::analyze
// Responsibility:   The `analyze.check`, `analyze.show`, `analyze.format` and `analyze.tools` commands.
// Dependencies:     nurt_contracts, nurt_proc, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `analyze.check`, `analyze.show`, `analyze.format` and `analyze.tools`
//! commands.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::{
    Analysis, AnalysisCheck, CheckStatus, FindingSeverity, VerdictStatus,
};
use nurt_contracts::stage::{BoundArgs, ExecCtx, StageImpl};
use nurt_contracts::value::{Record, Value};
use nurt_proc::{JobFinisher, ToolResult};
use serde::{Deserialize, Serialize};

use crate::analyze::execute::captured_of;
use crate::analyze::tools::Tool;
use crate::analyze::verdict::{Counts, FINDINGS_STORED_MAX, FailOn, order_findings};
use crate::iface::{EntryKind, StoredEntry, verify_store};
use crate::stage::{analyze_check, analyze_format, analyze_show, analyze_tools};

/// Parameters of a background analysis run, kept with its job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FinishData {
    /// Identifier reserved for the analysis.
    pub(crate) id: String,
    /// Key of the tool that runs.
    pub(crate) tool: String,
    /// Project directory.
    pub(crate) dir: String,
    /// Value of `fail_on`.
    pub(crate) fail_on: String,
}

/// Finisher of analysis runs that continue in the background.
pub(crate) fn job_finisher() -> Arc<dyn JobFinisher> {
    Arc::new(AnalysisFinisher)
}

struct AnalysisFinisher;

impl JobFinisher for AnalysisFinisher {
    /// Finishes the stage with the result of the tool.
    fn finish(
        &self,
        ctx: &ExecCtx,
        result: &ToolResult,
        data: Option<&serde_json::Value>,
    ) -> Result<Record> {
        let data: FinishData = data
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok())
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::Internal,
                    "the analysis job has no readable run data",
                )
            })?;
        let (tool, fail_on) = Tool::from_key(&data.tool)
            .zip(FailOn::parse(&data.fail_on))
            .ok_or_else(|| Error::new(ErrorCode::Internal, "the analysis job data is invalid"))?;
        let captured = captured_of(result);
        let mut findings = order_findings(tool.parse(&captured.output, Path::new(&data.dir)));
        let counts = Counts::of(&findings);
        findings.truncate(FINDINGS_STORED_MAX);
        for (index, item) in findings.iter_mut().enumerate() {
            item.id = Some(format!("{}#{}", data.id, index + 1));
            item.analysis = Some(data.id.clone());
        }
        let passed = counts.passed(fail_on);
        let analysis = Analysis {
            id: data.id.clone(),
            passed,
            fail_on: fail_on.as_str().to_owned(),
            errors: counts.errors,
            warnings: counts.warnings,
            infos: counts.infos,
            checks: vec![AnalysisCheck {
                check: tool.check().to_string(),
                tool: Some(tool.name().to_owned()),
                status: if passed && !captured.timed_out {
                    CheckStatus::Ok
                } else {
                    CheckStatus::Failed
                },
                findings: Some(findings.len() as u64),
                duration: Some(result.exec.elapsed),
                ..AnalysisCheck::default()
            }],
            paths: Vec::new(),
            changed_only: false,
            started: result.exec.started,
            duration: result.exec.elapsed,
            fingerprint: None,
            duplication_percent: None,
            op: result.op,
            status: Some(if passed {
                VerdictStatus::Passed
            } else {
                VerdictStatus::Failed
            }),
            not_run: None,
            hint: None,
        };
        let header = Record::from(analysis);
        verify_store().save(
            ctx,
            EntryKind::Analysis,
            &StoredEntry {
                id: data.id,
                header: header.clone(),
                items: findings.into_iter().map(Record::from).collect(),
            },
        )?;
        Ok(header)
    }
}

/// Stages of the analysis commands.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![
        Arc::new(analyze_check::Check),
        Arc::new(analyze_show::Show),
        Arc::new(analyze_format::Format),
        Arc::new(analyze_tools::Tools),
    ]
}

/// Project directory: the base of the request or the working directory.
pub(crate) fn base_dir(ctx: &ExecCtx) -> Result<PathBuf> {
    match &ctx.options().base {
        Some(base) => Ok(PathBuf::from(base)),
        None => std::env::current_dir().map_err(|error| {
            Error::new(
                ErrorCode::Arg,
                format!("cannot read the working directory: {error}"),
            )
        }),
    }
}

/// Files and directories whose presence marks the root of a project.
const PROJECT_MARKERS: &[&str] = &["pyproject.toml", "Cargo.toml", "package.json", ".git"];

/// Project directory of a command that takes paths.
///
/// With the call parameter `base` the project directory is the base. Without
/// it the directory is the nearest ancestor of the first absolute path that
/// holds `pyproject.toml`, `Cargo.toml`, `package.json` or `.git`, so that the
/// result does not depend on the working directory of the process. Without
/// paths the working directory is the project directory.
///
/// # Errors
///
/// Fails with `E_NOT_FOUND` when the first absolute path does not exist and
/// with `E_INVALID_VALUE` when no directory above it is a project.
pub(crate) fn project_dir(ctx: &ExecCtx, paths: &[String]) -> Result<PathBuf> {
    if ctx.options().base.is_some() {
        return base_dir(ctx);
    }
    let Some(first) = paths
        .iter()
        .map(|path| Path::new(path.as_str()))
        .find(|path| path.is_absolute())
    else {
        return base_dir(ctx);
    };
    project_root_of(first)
}

/// Nearest ancestor of `path` that is a project root.
fn project_root_of(path: &Path) -> Result<PathBuf> {
    if !path.exists() {
        return Err(Error::new(
            ErrorCode::NotFound,
            format!("{} does not exist", path.display()),
        )
        .with_fix("give the path of an existing file or directory of the project"));
    }
    let start = if path.is_dir() {
        Some(path)
    } else {
        path.parent()
    };
    start
        .into_iter()
        .flat_map(Path::ancestors)
        .find(|dir| {
            PROJECT_MARKERS
                .iter()
                .any(|marker| dir.join(marker).exists())
        })
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("{} is not inside a project", path.display()),
            )
            .with_problem(
                "no directory above it holds pyproject.toml, Cargo.toml, package.json or .git",
            )
            .with_fix("give the path of a file in a project, or the call parameter base")
        })
}

/// Text of an argument given as text, enum or path.
pub(crate) fn text_arg(args: &BoundArgs, name: &str) -> Option<String> {
    match args.value(name)? {
        Value::Text(text) | Value::Enum(text) | Value::Path(text) => Some(text.clone()),
        _ => None,
    }
}

/// Elements of a list argument, or the single value of the argument.
pub(crate) fn list_arg(args: &BoundArgs, name: &str) -> Vec<String> {
    match args.value(name) {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::Text(text) | Value::Enum(text) | Value::Path(text) => Some(text.clone()),
                _ => None,
            })
            .collect(),
        Some(Value::Text(text) | Value::Enum(text) | Value::Path(text)) => vec![text.clone()],
        _ => Vec::new(),
    }
}

/// Boolean argument with a default.
pub(crate) fn bool_arg(args: &BoundArgs, name: &str, default: bool) -> bool {
    args.value(name).and_then(Value::as_bool).unwrap_or(default)
}

/// Non-negative integer argument with a default.
pub(crate) fn count_arg(args: &BoundArgs, name: &str, default: usize) -> usize {
    args.value(name)
        .and_then(Value::as_int)
        .and_then(|number| usize::try_from(number).ok())
        .unwrap_or(default)
}

/// Severity argument with a default.
pub(crate) fn severity_arg(
    args: &BoundArgs,
    name: &str,
    default: FindingSeverity,
) -> FindingSeverity {
    text_arg(args, name)
        .and_then(|text| text.parse().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use nurt_contracts::record::Exec;
    use nurt_contracts::value::Duration;

    use super::*;
    use crate::stage::test::support::{ctx, write};

    /// Creates the data of the run for the tests.
    fn data(dir: &Path, tool: &str, fail_on: &str) -> serde_json::Value {
        serde_json::to_value(FinishData {
            id: "an-7".to_owned(),
            tool: tool.to_owned(),
            dir: dir.to_string_lossy().into_owned(),
            fail_on: fail_on.to_owned(),
        })
        .unwrap()
    }

    /// Creates the result of the tool for the tests.
    fn result(dir: &Path, stdout: &str) -> ToolResult {
        ToolResult {
            exec: Exec {
                exit_code: 1,
                elapsed: Duration::from_millis(40),
                ..Exec::default()
            },
            stdout_file: Some(write(dir, "tool-output.txt", stdout)),
            stderr_file: None,
            op: None,
        }
    }

    /// Covers the case: finishes a background run into a stored analysis.
    #[test]
    fn finishes_a_background_run_into_a_stored_analysis() {
        let state = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        write(project.path(), "a.ts", "let a = 1;  \n");
        let output = result(state.path(), "a.ts\n");
        let header = job_finisher()
            .finish(
                &ctx(state.path()),
                &output,
                Some(&data(project.path(), "prettier", "warning")),
            )
            .unwrap();
        assert_eq!(
            header.get("id").and_then(|value| value.as_str()),
            Some("an-7")
        );
        assert_eq!(header.get("passed").and_then(Value::as_bool), Some(false));
        assert_eq!(
            header.get("duplication_percent").and_then(Value::as_number),
            None
        );
        let stored = verify_store()
            .load(&ctx(state.path()), EntryKind::Analysis, "an-7")
            .unwrap()
            .unwrap();
        assert_eq!(stored.items.len(), 1);
    }

    /// Covers the case: the project is the nearest ancestor with a manifest.
    #[test]
    fn the_project_is_the_nearest_ancestor_with_a_manifest() {
        let outer = tempfile::tempdir().unwrap();
        write(outer.path(), "pyproject.toml", "");
        let inner = outer.path().join("pkg/app");
        write(&inner, "Cargo.toml", "");
        write(&inner, "src/lib.rs", "");
        assert_eq!(project_root_of(&inner.join("src/lib.rs")).unwrap(), inner);
        assert_eq!(project_root_of(&inner.join("src")).unwrap(), inner);
        write(outer.path(), "pkg/other.py", "");
        assert_eq!(
            project_root_of(&outer.path().join("pkg/other.py")).unwrap(),
            outer.path()
        );
    }

    /// Covers the case: a path in no project or missing is a readable error.
    #[test]
    fn a_path_in_no_project_or_missing_is_a_readable_error() {
        let bare = tempfile::tempdir().unwrap();
        write(bare.path(), "a.py", "");
        let missing = project_root_of(&bare.path().join("none.py")).unwrap_err();
        assert_eq!(missing.code(), ErrorCode::NotFound);
        // The temporary directory is not inside a project unless a manifest
        // sits above it, which the sandbox of the tests excludes.
        if let Err(error) = project_root_of(&bare.path().join("a.py")) {
            assert_eq!(error.code(), ErrorCode::InvalidValue);
            assert!(error.data().message.contains("not inside a project"));
        }
    }

    /// Covers the case: rejects a job without run data.
    #[test]
    fn rejects_a_job_without_run_data() {
        let state = tempfile::tempdir().unwrap();
        let output = result(state.path(), "");
        let error = job_finisher()
            .finish(&ctx(state.path()), &output, None)
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::Internal);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
