// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/cim/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::config::Config;
use nurt_contracts::env::{BootId, Clock, ClockStamp, Host, HostInfo, Os, PathStyle, WallTime};
use nurt_contracts::spec::{Os as SpecOs, StageSpec};
use nurt_contracts::stage::{ArgValue, CancelReason, CancelToken, Demand, Limits, StageFrame};

use super::*;

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> WallTime {
        WallTime::UNIX_EPOCH
    }

    fn monotonic(&self) -> Duration {
        Duration::ZERO
    }

    fn stamp(&self) -> ClockStamp {
        ClockStamp {
            wall: WallTime::UNIX_EPOCH,
            boot: BootId("boot".to_owned()),
            since_boot_with_suspend: Duration::ZERO,
            since_boot_active: Duration::ZERO,
        }
    }

    fn sleep(&self, _duration: Duration, cancel: &CancelToken) -> Result<(), CancelReason> {
        cancel.reason().map_or(Ok(()), Err)
    }
}

struct TestHost(HostInfo);

impl Host for TestHost {
    fn info(&self) -> &HostInfo {
        &self.0
    }

    fn env_var(&self, _name: &str) -> Option<std::ffi::OsString> {
        None
    }

    fn env_vars(&self) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
        Vec::new()
    }
}

fn host() -> Arc<TestHost> {
    Arc::new(TestHost(HostInfo {
        os: Os::Linux,
        os_version: "6.8.0".to_owned(),
        architecture: "x86_64".to_owned(),
        hostname: "host".to_owned(),
        user: "user".to_owned(),
        home: "/home/user".into(),
        temp: "/tmp".into(),
        path_style: PathStyle::Posix,
        timezone: "UTC".to_owned(),
        locale: None,
        cpus: 1,
    }))
}

fn ctx() -> ExecCtx {
    ExecCtx::builder(Arc::new(FixedClock), host()).build()
}

fn text(value: &str) -> ArgValue {
    ArgValue::Value(Value::Text(value.to_owned()))
}

fn args(class: &str) -> BoundArgs {
    BoundArgs::new(COMMAND)
        .with(PARAM_CLASS, text(class), false)
        .with(PARAM_WHERE, ArgValue::Absent, false)
        .with(PARAM_NAMESPACE, text(DEFAULT_NAMESPACE), true)
        .with(PARAM_PROPERTIES, ArgValue::Absent, false)
}

fn frozen_entry() -> toml::Value {
    let path = format!(
        "{}/../../catalog/administration.toml",
        std::env::var("CARGO_MANIFEST_DIR")
            .as_deref()
            .unwrap_or(env!("CARGO_MANIFEST_DIR"))
    );
    let text = std::fs::read_to_string(path).unwrap();
    let catalog: toml::Table = text.parse().unwrap();
    catalog["command"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["name"].as_str() == Some(COMMAND))
        .unwrap()
        .clone()
}

fn frozen_spec() -> StageSpec {
    frozen_entry().try_into().unwrap()
}

#[test]
fn catalog_signatures_match_frozen() {
    let spec = frozen_spec();
    assert_eq!(spec.os, [SpecOs::Windows]);
    assert!(spec.external.is_none());
    let names: Vec<&str> = spec
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            PARAM_CLASS,
            PARAM_WHERE,
            PARAM_NAMESPACE,
            PARAM_PROPERTIES,
            invoke::PARAM_INVOKE,
            invoke::PARAM_ARGUMENTS
        ]
    );
    let entry = frozen_entry();
    let params = entry["param"].as_array().unwrap();
    assert_eq!(params[0]["type"].as_str(), Some("text"));
    assert_eq!(params[0]["position"].as_integer(), Some(1));
    assert_eq!(params[0]["required"].as_bool(), Some(true));
    assert_eq!(params[1]["type"].as_str(), Some("text"));
    assert_eq!(params[2]["type"].as_str(), Some("text"));
    assert_eq!(
        params[2]["default"].as_str(),
        Some(format!("\"{DEFAULT_NAMESPACE}\"").as_str())
    );
    assert_eq!(params[3]["type"].as_str(), Some("list<text>"));
    assert_eq!(
        entry["output"].as_array().unwrap()[0].as_str(),
        Some("cim_object")
    );
    assert_eq!(entry["input"].as_array().unwrap()[0].as_str(), Some("none"));
    let descriptor = WindowsCim::new().descriptor();
    assert!(descriptor.source);
    assert_eq!(descriptor.input, InputKinds::None);
}

#[test]
fn catalog_declares_the_effect_of_invoke() {
    let spec = frozen_spec();
    assert_eq!(spec.effects.len(), 1);
    assert_eq!(spec.effects[0].action, invoke::PARAM_INVOKE);
}

#[test]
fn cim_check_validates_query_on_every_system() {
    let host = host();
    let config = Config::default();
    let spec = frozen_spec();
    let check = CheckCtx::new(&spec, host.as_ref(), &config);
    assert!(WindowsCim.check(&args("Win32_Service"), &check).is_ok());
    let error = WindowsCim
        .check(&args("Win32_Service WHERE 1=1"), &check)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);

    let listed = args("Win32_Service").with(
        PARAM_PROPERTIES,
        ArgValue::Value(Value::List(vec![
            Value::Text("Name".to_owned()),
            Value::Text("State".to_owned()),
        ])),
        false,
    );
    let query = query_from_args(&listed).unwrap();
    assert_eq!(query.wql(), "SELECT Name, State FROM Win32_Service");

    let wrong_item = args("Win32_Service").with(
        PARAM_PROPERTIES,
        ArgValue::Value(Value::List(vec![Value::Int(1)])),
        false,
    );
    assert_eq!(
        query_from_args(&wrong_item).unwrap_err().code(),
        ErrorCode::Type
    );
    let wrong_list = args("Win32_Service").with(PARAM_PROPERTIES, text("Name"), false);
    assert_eq!(
        query_from_args(&wrong_list).unwrap_err().code(),
        ErrorCode::Type
    );
    let missing = BoundArgs::new(COMMAND).with(PARAM_CLASS, ArgValue::Absent, false);
    assert_eq!(
        query_from_args(&missing).unwrap_err().code(),
        ErrorCode::MissingParam
    );
    let defaulted = BoundArgs::new(COMMAND).with(PARAM_CLASS, text("Win32_Bios"), false);
    assert_eq!(
        query_from_args(&defaulted).unwrap().namespace,
        DEFAULT_NAMESPACE
    );
}

#[cfg(not(windows))]
#[test]
fn cim_non_windows_os_only() {
    let ctx = ctx();
    let error = WindowsCim
        .execute(&args("Win32_OperatingSystem"), StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::OsOnly);
    assert_eq!(error.details["os"], serde_json::json!(["windows"]));
    let invalid = WindowsCim
        .execute(&args("Win32 OperatingSystem"), StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(invalid.code(), ErrorCode::InvalidValue);
}

#[test]
fn cim_wmi_status_maps_to_error_codes() {
    let query = CimQuery::new("Win32_Nothing", Some("Name = 'x'"), "root/cimv2", &[]).unwrap();
    let cases = [
        (status::WBEM_E_INVALID_CLASS, ErrorCode::NotFound),
        (status::WBEM_E_NOT_FOUND, ErrorCode::NotFound),
        (status::WBEM_E_INVALID_NAMESPACE, ErrorCode::NotFound),
        (status::WBEM_E_INVALID_QUERY, ErrorCode::InvalidValue),
        (status::WBEM_E_INVALID_PROPERTY, ErrorCode::InvalidValue),
        (status::WBEM_E_ACCESS_DENIED, ErrorCode::Privilege),
        (status::E_ACCESSDENIED, ErrorCode::Privilege),
        (0x8004_1001_u32.cast_signed(), ErrorCode::Io),
    ];
    for (code, expected) in cases {
        let error = status_error(code, " message \r\n", &query);
        assert_eq!(error.code(), expected, "{code:#X}");
        assert_eq!(error.details["os_message"], "message");
    }
    let denied = status_error(status::WBEM_E_ACCESS_DENIED, "", &query);
    assert_eq!(denied.details["required"], "administrator");
    assert_eq!(
        status_error(0x8004_1001_u32.cast_signed(), "", &query).details["os_error"],
        "0x80041001"
    );
}

#[test]
fn cim_read_budget_follows_demand_and_limits() {
    let limited = ExecCtx::builder(Arc::new(FixedClock), host())
        .limits(Limits {
            max_records: 10,
            ..Limits::default()
        })
        .frame(StageFrame {
            demand: Demand {
                limit: Some(3),
                ..Demand::default()
            },
            ..StageFrame::default()
        })
        .build();
    assert_eq!(read_budget(&limited), (Some(3), 10));
    assert_eq!(read_budget(&ctx()).0, None);
    assert_eq!(too_many(10).code(), ErrorCode::Limit);
}

#[cfg(windows)]
fn objects(args: &BoundArgs) -> Result<Vec<nurt_contracts::record::CimObject>> {
    let ctx = ctx();
    let output = WindowsCim.execute(args, StageInput::none(), &ctx)?;
    let records = match output.data {
        nurt_contracts::stage::StageData::Records(stream) => stream.collect::<Result<Vec<_>>>()?,
        _ => Vec::new(),
    };
    records
        .into_iter()
        .map(|record| {
            nurt_contracts::record::CimObject::try_from(record)
                .map_err(|error| Error::new(ErrorCode::Type, format!("{error:?}")))
        })
        .collect()
}

#[cfg(windows)]
#[test]
#[ignore = "requires Windows Management Instrumentation"]
fn it_cim_win32_operating_system() {
    let listed = args("Win32_OperatingSystem").with(
        PARAM_PROPERTIES,
        ArgValue::Value(Value::List(vec![
            Value::Text("Caption".to_owned()),
            Value::Text("LastBootUpTime".to_owned()),
        ])),
        false,
    );
    let found = objects(&listed).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].class, "Win32_OperatingSystem");
    assert!(matches!(found[0].properties["Caption"], Value::Text(_)));
    assert!(matches!(
        found[0].properties["LastBootUpTime"],
        Value::Instant(_)
    ));
    let all = objects(&args("Win32_OperatingSystem")).unwrap();
    assert!(all[0].path.contains("Win32_OperatingSystem"));
}

#[cfg(windows)]
#[test]
#[ignore = "requires Windows Management Instrumentation"]
fn it_cim_win32_service_where_name() {
    let filtered = args("Win32_Service").with(PARAM_WHERE, text("Name = 'Winmgmt'"), false);
    let found = objects(&filtered).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].properties["Name"],
        Value::Text("Winmgmt".to_owned())
    );
    assert!(matches!(found[0].properties["ProcessId"], Value::Int(_)));
}

#[cfg(windows)]
#[test]
#[ignore = "requires Windows Management Instrumentation"]
fn it_cim_invalid_class_not_found() {
    let error = objects(&args("Nurt_NoSuchClass")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
    let namespace = args("Win32_Bios").with(PARAM_NAMESPACE, text("root/nurtmissing"), false);
    assert_eq!(objects(&namespace).unwrap_err().code(), ErrorCode::NotFound);
}

#[cfg(windows)]
fn call(args: &BoundArgs) -> Result<Vec<nurt_contracts::value::Record>> {
    let ctx = ctx();
    let plan = WindowsCim.plan(args, StageInput::none(), &ctx)?;
    let mut tx = crate::admin::testing::RecordingTx::default();
    let outcome = WindowsCim.apply(args, plan, &mut tx, &ctx)?;
    assert_eq!(tx.markers.len(), 1);
    assert_eq!(outcome.changes.len(), 1);
    match outcome.output.data {
        nurt_contracts::stage::StageData::Records(stream) => stream.collect::<Result<Vec<_>>>(),
        _ => Ok(Vec::new()),
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires Windows Management Instrumentation"]
fn it_cim_invoke_create_process_returns_zero() {
    let mut fields = nurt_contracts::value::Fields::new();
    fields.insert(
        "CommandLine".to_owned(),
        Value::Text(String::from("cmd.exe /c exit 0")),
    );
    let request = args("Win32_Process")
        .with(invoke::PARAM_INVOKE, text("Create"), false)
        .with(
            invoke::PARAM_ARGUMENTS,
            ArgValue::Value(Value::Map(fields)),
            false,
        );
    let records = call(&request).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].get("return_value"), Some(&Value::Int(0)));
}

#[cfg(windows)]
#[test]
#[ignore = "requires Windows Management Instrumentation"]
fn it_cim_invoke_interrogate_service_on_instances() {
    let request = args("Win32_Service")
        .with(PARAM_WHERE, text("Name = 'Winmgmt'"), false)
        .with(invoke::PARAM_INVOKE, text("InterrogateService"), false);
    let records = call(&request).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].get("return_value"), Some(&Value::Int(0)));
}

#[cfg(not(windows))]
#[test]
fn invoke_is_planned_only_on_windows() {
    let request = args("Win32_Service")
        .with(PARAM_WHERE, text("Name = 'Spooler'"), false)
        .with(invoke::PARAM_INVOKE, text("StopService"), false);
    let error = WindowsCim
        .plan(&request, StageInput::none(), &ctx())
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::OsOnly);
}

#[test]
fn invoke_without_a_condition_or_with_arguments_alone_is_checked() {
    let host = host();
    let config = Config::default();
    let spec = frozen_spec();
    let check = CheckCtx::new(&spec, host.as_ref(), &config);
    let bad = args("Win32_Process").with(invoke::PARAM_INVOKE, text("Bad Name"), false);
    assert_eq!(
        WindowsCim.check(&bad, &check).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let good = args("Win32_Process").with(invoke::PARAM_INVOKE, text("Create"), false);
    assert!(WindowsCim.check(&good, &check).is_ok());
    let context = ctx();
    let read = WindowsCim.execute(&good, StageInput::none(), &context);
    assert_eq!(read.err().unwrap().code(), ErrorCode::Arg);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
