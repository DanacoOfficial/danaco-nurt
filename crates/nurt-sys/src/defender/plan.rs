// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::defender::plan
// Responsibility:   Requests, plans and calls of the Microsoft Defender commands against a WMI provider.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The requests of the Defender commands, their plans and the calls of the
//! provider `root\Microsoft\Windows\Defender` of WMI.
//!
//! | Request | Class | Method |
//! |---|---|---|
//! | status | `MSFT_MpComputerStatus` | read |
//! | preferences | `MSFT_MpPreference` | read |
//! | threats | `MSFT_MpThreat` | read |
//! | detections | `MSFT_MpThreatDetection` | read |
//! | scan | `MSFT_MpScan` | `Start(ScanType, ScanPath)` |
//! | signature update | `MSFT_MpSignature` | `Update(UpdateSource)` |
//! | exclusion | `MSFT_MpPreference` | `Add` or `Remove` with `ExclusionPath`, `ExclusionExtension` or `ExclusionProcess` |
//!
//! The methods are static. A return value other than 0 ends the command with
//! `E_STAGE_FAILED`; the value is in the details.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::CimObject;
use nurt_contracts::value::Value;

use crate::cim::invoke::Argument;

/// Namespace of the provider of Microsoft Defender.
#[allow(
    dead_code,
    reason = "kept for the platform backends and the next stages of this module"
)]
pub(crate) const NAMESPACE: &str = "root\\Microsoft\\Windows\\Defender";

/// Reason recorded for a scan, which changes no setting.
pub(crate) const SCAN_REASON: &str =
    "a scan reads files and may quarantine threats; it changes no setting that undo could restore";

/// Reason recorded for an update of the signatures.
pub(crate) const UPDATE_REASON: &str =
    "an update of the signatures cannot be undone; the previous signatures are not kept";

/// The provider of Defender: reads and static method calls.
pub(crate) trait Provider {
    /// Instances of `class` with the given properties (all when empty).
    ///
    /// # Errors
    ///
    /// The errors of the query.
    fn read(&mut self, class: &str, properties: &[&str]) -> Result<Vec<CimObject>>;

    /// Calls the static `method` of `class` and returns its `ReturnValue`.
    ///
    /// # Errors
    ///
    /// The errors of the call.
    fn call_static(
        &mut self,
        class: &str,
        method: &str,
        arguments: Vec<(String, Argument)>,
    ) -> Result<i64>;
}

/// Builds the error of an invalid argument.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// What `defender.status` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusKind {
    /// The state of the protection and of the signatures.
    Status,
    /// The settings, the exclusions among them.
    Preference,
    /// The threats that were found.
    Threat,
    /// The detections of the threats.
    Detection,
}

impl StatusKind {
    /// The kind named `word`.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "status" => Some(Self::Status),
            "preference" => Some(Self::Preference),
            "threat" => Some(Self::Threat),
            "detection" => Some(Self::Detection),
            _ => None,
        }
    }

    /// The class of the provider.
    pub(crate) const fn class(self) -> &'static str {
        match self {
            Self::Status => "MSFT_MpComputerStatus",
            Self::Preference => "MSFT_MpPreference",
            Self::Threat => "MSFT_MpThreat",
            Self::Detection => "MSFT_MpThreatDetection",
        }
    }

    /// The properties read when the call names none.
    pub(crate) const fn usual(self) -> &'static [&'static str] {
        match self {
            Self::Status => &[
                "AMServiceEnabled",
                "AntivirusEnabled",
                "AntispywareEnabled",
                "RealTimeProtectionEnabled",
                "BehaviorMonitorEnabled",
                "IoavProtectionEnabled",
                "AntivirusSignatureVersion",
                "AntivirusSignatureLastUpdated",
                "AMEngineVersion",
                "AMProductVersion",
                "QuickScanEndTime",
                "FullScanEndTime",
                "ComputerState",
            ],
            Self::Preference => &[
                "DisableRealtimeMonitoring",
                "ExclusionPath",
                "ExclusionExtension",
                "ExclusionProcess",
                "ScanScheduleDay",
                "ScanScheduleTime",
                "SignatureUpdateInterval",
            ],
            Self::Threat => &[
                "ThreatID",
                "ThreatName",
                "SeverityID",
                "CategoryID",
                "IsActive",
                "DidThreatExecute",
                "Resources",
            ],
            Self::Detection => &[
                "DetectionID",
                "ThreatID",
                "InitialDetectionTime",
                "LastThreatStatusChangeTime",
                "ThreatStatusID",
                "ActionSuccess",
                "Resources",
                "ProcessName",
            ],
        }
    }
}

/// Reads the objects of `kind`; `properties` replaces the usual ones.
///
/// # Errors
///
/// The errors of the provider.
pub(crate) fn status(
    provider: &mut dyn Provider,
    kind: StatusKind,
    properties: Option<&[String]>,
) -> Result<Vec<CimObject>> {
    match properties {
        Some(names) => {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            provider.read(kind.class(), &names)
        }
        None => provider.read(kind.class(), kind.usual()),
    }
}

/// The kind of a scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScanKind {
    /// The places where malware usually stays.
    Quick,
    /// Every file and running program.
    Full,
    /// The files under one path.
    Custom,
}

impl ScanKind {
    /// The kind named `word`.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "quick" => Some(Self::Quick),
            "full" => Some(Self::Full),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }

    /// The word of the kind.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Full => "full",
            Self::Custom => "custom",
        }
    }

    /// The value of `ScanType` of `MSFT_MpScan.Start`.
    const fn scan_type(self) -> i64 {
        match self {
            Self::Quick => 1,
            Self::Full => 2,
            Self::Custom => 3,
        }
    }
}

/// The list of exclusions that `defender.exclusion` changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExclusionKind {
    /// A file or a directory.
    Path,
    /// A file name extension.
    Extension,
    /// A process by the path or the name of its program.
    Process,
}

impl ExclusionKind {
    /// The kind named `word`.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "path" => Some(Self::Path),
            "extension" => Some(Self::Extension),
            "process" => Some(Self::Process),
            _ => None,
        }
    }

    /// The word of the kind.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Extension => "extension",
            Self::Process => "process",
        }
    }

    /// The property of `MSFT_MpPreference` and the argument of `Add` and
    /// `Remove`.
    pub(crate) const fn property(self) -> &'static str {
        match self {
            Self::Path => "ExclusionPath",
            Self::Extension => "ExclusionExtension",
            Self::Process => "ExclusionProcess",
        }
    }
}

/// A change of the exclusions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExclusionRequest {
    /// The list.
    pub(crate) kind: ExclusionKind,
    /// The value: a path, an extension or a program.
    pub(crate) value: String,
    /// Whether the value is added (`true`) or removed.
    pub(crate) add: bool,
}

/// A call that the execution makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// `MSFT_MpScan.Start`.
    Scan {
        /// The kind of the scan.
        kind: ScanKind,
        /// The path of a custom scan.
        path: Option<String>,
    },
    /// `MSFT_MpSignature.Update`.
    Update {
        /// `UpdateSource`: 1 internal definition server, 2 Microsoft Update,
        /// 3 Microsoft Malware Protection Center, 4 file share; none for the
        /// order of the settings.
        source: Option<i64>,
    },
    /// `MSFT_MpPreference.Add` or `Remove`.
    Exclusion(ExclusionRequest),
}

/// The plan of a changing command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The target that the report and the log record.
    pub(crate) target: String,
    /// The state before.
    pub(crate) before: Option<String>,
    /// The state after.
    pub(crate) after: Option<String>,
    /// Why nothing changes, when the state is already the requested one.
    pub(crate) unchanged: Option<String>,
    /// Why the change cannot be undone, when it cannot.
    pub(crate) irreversible: Option<String>,
    /// The call; none when nothing changes.
    pub(crate) action: Option<Action>,
}

/// The target of a scan.
pub(crate) const SCAN_TARGET: &str = "defender:scan";

/// The target of the signatures.
pub(crate) const SIGNATURE_TARGET: &str = "defender:signatures";

/// Prefix of the target of an exclusion: `defender:exclusion:<kind>:<value>`.
pub(crate) const EXCLUSION_PREFIX: &str = "defender:exclusion:";

/// Plans a scan.
///
/// # Errors
///
/// `E_MISSING_PARAM` for a custom scan without a path, `E_INVALID_VALUE`
/// for a path given to another kind.
pub(crate) fn plan_scan(kind: ScanKind, path: Option<String>) -> Result<Plan> {
    match (kind, &path) {
        (ScanKind::Custom, None) => {
            return Err(Error::new(
                ErrorCode::MissingParam,
                "`defender.scan` of the kind custom needs `path`",
            ));
        }
        (ScanKind::Quick | ScanKind::Full, Some(_)) => {
            return Err(invalid("`path` is given only to a scan of the kind custom"));
        }
        _ => {}
    }
    Ok(Plan {
        target: SCAN_TARGET.to_owned(),
        before: None,
        after: Some(kind.word().to_owned()),
        unchanged: None,
        irreversible: Some(SCAN_REASON.to_owned()),
        action: Some(Action::Scan { kind, path }),
    })
}

/// Plans an update of the signatures; the version before is read from
/// `MSFT_MpComputerStatus`.
///
/// # Errors
///
/// The errors of the provider.
pub(crate) fn plan_update(provider: &mut dyn Provider, source: Option<i64>) -> Result<Plan> {
    let status = provider.read("MSFT_MpComputerStatus", &["AntivirusSignatureVersion"])?;
    let version = status.first().and_then(|object| {
        match object.properties.get("AntivirusSignatureVersion") {
            Some(Value::Text(text)) => Some(text.clone()),
            _ => None,
        }
    });
    Ok(Plan {
        target: SIGNATURE_TARGET.to_owned(),
        before: version,
        after: Some("updated".to_owned()),
        unchanged: None,
        irreversible: Some(UPDATE_REASON.to_owned()),
        action: Some(Action::Update { source }),
    })
}

/// The values of a list property of an object, compared without regard to
/// case.
fn listed(object: &CimObject, property: &str) -> Vec<String> {
    match object.properties.get(property) {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::Text(text) => Some(text.clone()),
                _ => None,
            })
            .collect(),
        Some(Value::Text(text)) => vec![text.clone()],
        _ => Vec::new(),
    }
}

/// Plans a change of the exclusions: the value is added when it is absent
/// and removed when it is present; otherwise nothing changes.
///
/// # Errors
///
/// The errors of the provider, and `E_INVALID_VALUE` for an empty value.
pub(crate) fn plan_exclusion(
    provider: &mut dyn Provider,
    request: &ExclusionRequest,
) -> Result<Plan> {
    if request.value.trim().is_empty() {
        return Err(invalid("`value` of `defender.exclusion` is not empty"));
    }
    let property = request.kind.property();
    let preferences = provider.read("MSFT_MpPreference", &[property])?;
    let present = preferences
        .first()
        .map(|object| listed(object, property))
        .unwrap_or_default()
        .iter()
        .any(|value| value.eq_ignore_ascii_case(&request.value));
    let target = format!(
        "{EXCLUSION_PREFIX}{}:{}",
        request.kind.word(),
        request.value
    );
    let before = if present { "present" } else { "absent" };
    let after = if request.add { "present" } else { "absent" };
    if present == request.add {
        return Ok(Plan {
            target,
            before: Some(before.to_owned()),
            after: Some(after.to_owned()),
            unchanged: Some(format!(
                "the {} exclusion is already {after}",
                request.kind.word()
            )),
            irreversible: None,
            action: None,
        });
    }
    Ok(Plan {
        target,
        before: Some(before.to_owned()),
        after: Some(after.to_owned()),
        unchanged: None,
        irreversible: None,
        action: Some(Action::Exclusion(request.clone())),
    })
}

/// Fails with `E_STAGE_FAILED` when a call did not return 0.
fn check(code: i64, method: &str) -> Result<()> {
    if code == 0 {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::StageFailed,
        format!("`{method}` of Microsoft Defender returned {code} (0x{code:08X})"),
    )
    .with_detail("return_value", serde_json::Value::from(code)))
}

/// Makes the call of a plan.
///
/// # Errors
///
/// The errors of the provider, and `E_STAGE_FAILED` for a return value other
/// than 0.
pub(crate) fn execute(provider: &mut dyn Provider, action: &Action) -> Result<()> {
    match action {
        Action::Scan { kind, path } => {
            let mut arguments = vec![("ScanType".to_owned(), Argument::Int(kind.scan_type()))];
            if let Some(path) = path {
                arguments.push(("ScanPath".to_owned(), Argument::Text(path.clone())));
            }
            let code = provider.call_static("MSFT_MpScan", "Start", arguments)?;
            check(code, "MSFT_MpScan.Start")
        }
        Action::Update { source } => {
            let arguments = source
                .map(|value| vec![("UpdateSource".to_owned(), Argument::Int(value))])
                .unwrap_or_default();
            let code = provider.call_static("MSFT_MpSignature", "Update", arguments)?;
            check(code, "MSFT_MpSignature.Update")
        }
        Action::Exclusion(request) => {
            let method = if request.add { "Add" } else { "Remove" };
            let arguments = vec![(
                request.kind.property().to_owned(),
                Argument::TextList(vec![request.value.clone()]),
            )];
            let code = provider.call_static("MSFT_MpPreference", method, arguments)?;
            check(code, &format!("MSFT_MpPreference.{method}"))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
pub(crate) mod tests {
    use super::*;

    /// A provider with fixed objects that records the calls.
    #[derive(Default)]
    pub(crate) struct FakeProvider {
        pub(crate) objects: Vec<CimObject>,
        pub(crate) calls: Vec<String>,
        pub(crate) code: i64,
    }

    impl Provider for FakeProvider {
        /// Returns the prepared objects of the class for the tests.
        fn read(&mut self, class: &str, _properties: &[&str]) -> Result<Vec<CimObject>> {
            Ok(self
                .objects
                .iter()
                .filter(|object| object.class == class)
                .cloned()
                .collect())
        }

        /// Records the static call and returns the prepared reply for the tests.
        fn call_static(
            &mut self,
            class: &str,
            method: &str,
            arguments: Vec<(String, Argument)>,
        ) -> Result<i64> {
            let names: Vec<String> = arguments.into_iter().map(|(name, _)| name).collect();
            self.calls
                .push(format!("{class}.{method}({})", names.join(",")));
            Ok(self.code)
        }
    }

    /// Builds an object of the preferences for the tests.
    fn preference(paths: &[&str]) -> CimObject {
        let mut object = CimObject {
            class: "MSFT_MpPreference".to_owned(),
            path: "MSFT_MpPreference".to_owned(),
            properties: Default::default(),
        };
        object.properties.insert(
            "ExclusionPath".to_owned(),
            Value::List(
                paths
                    .iter()
                    .map(|path| Value::Text((*path).to_owned()))
                    .collect(),
            ),
        );
        object
    }

    /// Covers the case: an exclusion that is absent is added.
    #[test]
    fn an_exclusion_that_is_absent_is_added() {
        let mut provider = FakeProvider {
            objects: vec![preference(&["C:\\build"])],
            ..FakeProvider::default()
        };
        let request = ExclusionRequest {
            kind: ExclusionKind::Path,
            value: "C:\\cache".to_owned(),
            add: true,
        };
        let plan = plan_exclusion(&mut provider, &request).unwrap();
        assert_eq!(plan.before.as_deref(), Some("absent"));
        assert_eq!(plan.target, "defender:exclusion:path:C:\\cache");
        execute(&mut provider, plan.action.as_ref().unwrap()).unwrap();
        assert_eq!(provider.calls, vec!["MSFT_MpPreference.Add(ExclusionPath)"]);
    }

    /// Covers the case: an exclusion that is present is unchanged when added.
    #[test]
    fn an_exclusion_that_is_present_is_unchanged_when_added() {
        let mut provider = FakeProvider {
            objects: vec![preference(&["C:\\Build"])],
            ..FakeProvider::default()
        };
        let request = ExclusionRequest {
            kind: ExclusionKind::Path,
            value: "c:\\build".to_owned(),
            add: true,
        };
        let plan = plan_exclusion(&mut provider, &request).unwrap();
        assert!(plan.unchanged.is_some());
        assert!(plan.action.is_none());
    }

    /// Covers the case: a custom scan needs a path and others take none.
    #[test]
    fn a_custom_scan_needs_a_path_and_others_take_none() {
        assert!(plan_scan(ScanKind::Custom, None).is_err());
        assert!(plan_scan(ScanKind::Quick, Some("C:\\x".to_owned())).is_err());
        let plan = plan_scan(ScanKind::Custom, Some("C:\\x".to_owned())).unwrap();
        let mut provider = FakeProvider::default();
        execute(&mut provider, plan.action.as_ref().unwrap()).unwrap();
        assert_eq!(provider.calls, vec!["MSFT_MpScan.Start(ScanType,ScanPath)"]);
    }

    /// Covers the case: a return value other than zero fails.
    #[test]
    fn a_return_value_other_than_zero_fails() {
        let mut provider = FakeProvider {
            code: 2,
            ..FakeProvider::default()
        };
        let error = execute(&mut provider, &Action::Update { source: None }).unwrap_err();
        assert_eq!(error.code(), ErrorCode::StageFailed);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
