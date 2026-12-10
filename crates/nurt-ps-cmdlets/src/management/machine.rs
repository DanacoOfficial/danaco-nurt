// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::management::machine
// Responsibility:   Computer cmdlets: Get-ComputerInfo, Restart-Computer, Stop-Computer, time zone, clipboard and network cmdlets.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Computer cmdlets. `Get-ComputerInfo` and `Get-TimeZone` read the record
//! of `host`; `Restart-Computer` and `Stop-Computer` run `power.restart` and
//! `power.shutdown`; `Set-TimeZone` runs `clock.timezone_set`;
//! `Test-Connection`, `Resolve-DnsName` and `Test-NetConnection` run
//! `network.ping` and `network.resolve`. The engine has no command for the
//! clipboard, so `Get-Clipboard` and `Set-Clipboard` report that.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, RuntimeError, Value,
};

use crate::program::{Prog, duration_text};
use crate::support::{
    Args, Flow, Run, Spec, ji64, jstr, nothing, p, run_change, run_nurt, sw, unsupported,
};
use crate::values::{custom_owned, custom_typed, expand_property, wildcard_match};

const MODULE: &str = "Microsoft.PowerShell.Management";
const NET_MODULE: &str = "NetTCPIP";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_get_computerinfo(registry, platform);
    register_stop_computer(registry, platform);
    register_set_timezone(registry, platform);
    register_set_clipboard(registry, platform);
    register_resolve_dnsname(registry, platform);
}

/// Performs the step of `register` that covers `Get-ComputerInfo`.
fn register_get_computerinfo(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-ComputerInfo",
        MODULE,
        "Gets a consolidated object of system and operating system properties.",
    )
    .params(vec![p("Property", "string[]").position(0)])
    .add(registry, platform, || {
        Flow::boxed((), computer_info_step, nothing)
    });

    Spec::new(
        "Restart-Computer",
        MODULE,
        "Restarts the operating system on local and remote computers.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        p("ComputerName", "string[]").position(0),
        sw("Force"),
        sw("Wait"),
        p("Delay", "int"),
        p("Timeout", "int"),
        p("Credential", "object"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), restart_computer_step, nothing)
    });
}

/// Performs the step of `register` that covers `Stop-Computer`.
fn register_stop_computer(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Stop-Computer",
        MODULE,
        "Stops (shuts down) local and remote computers.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        p("ComputerName", "string[]").position(0),
        sw("Force"),
        p("Credential", "object"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), stop_computer_step, nothing)
    });

    Spec::new(
        "Get-TimeZone",
        MODULE,
        "Gets the current time zone or a list of available time zones.",
    )
    .params(vec![
        p("Name", "string[]").position(0).sets(&["Name"]),
        p("Id", "string[]").mandatory().sets(&["Id"]),
        sw("ListAvailable").sets(&["ListAvailable"]),
    ])
    .default_set("Name")
    .add(registry, platform, || {
        Flow::boxed((), get_time_zone_step, nothing)
    });
}

/// Performs the step of `register` that covers `Set-TimeZone`.
fn register_set_timezone(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Set-TimeZone",
        MODULE,
        "Sets the system time zone to a specified time zone.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        p("Name", "string")
            .position(0)
            .mandatory()
            .from_property()
            .sets(&["Name"]),
        p("Id", "string").mandatory().from_property().sets(&["Id"]),
        p("InputObject", "object")
            .mandatory()
            .from_pipeline()
            .sets(&["InputObject"]),
        sw("PassThru"),
    ])
    .default_set("Name")
    .add(registry, platform, || {
        Flow::boxed((), set_time_zone_step, nothing)
    });

    Spec::new(
        "Get-Clipboard",
        MODULE,
        "Gets the contents of the clipboard.",
    )
    .params(vec![sw("Raw")])
    .add(registry, platform, || {
        Flow::boxed((), clipboard_step, nothing)
    });
}

/// Performs the step of `register` that covers `Set-Clipboard`.
fn register_set_clipboard(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Set-Clipboard",
        MODULE,
        "Sets the contents of the clipboard.",
    )
    .params(vec![
        p("Value", "string[]")
            .position(0)
            .mandatory()
            .from_pipeline(),
        sw("Append"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), clipboard_step, nothing)
    });

    Spec::new(
        "Test-Connection",
        MODULE,
        "Sends ICMP echo request packets to one or more computers.",
    )
    .params(vec![
        p("TargetName", "string[]")
            .position(0)
            .mandatory()
            .aliases(&["ComputerName"]),
        p("Count", "int"),
        p("TimeoutSeconds", "int"),
        sw("Quiet"),
        sw("IPv4"),
        sw("IPv6"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), test_connection_step, nothing)
    });
}

/// Performs the step of `register` that covers `Resolve-DnsName`.
fn register_resolve_dnsname(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Resolve-DnsName",
        NET_MODULE,
        "Performs a DNS query for the specified name.",
    )
    .params(vec![
        p("Name", "string[]")
            .position(0)
            .mandatory()
            .from_pipeline(),
        p("Type", "string").position(1),
        p("Server", "string[]").position(2),
        sw("DnsOnly"),
        sw("NoHostsFile"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), resolve_dns_step, nothing)
    });

    Spec::new(
        "Test-NetConnection",
        NET_MODULE,
        "Displays diagnostic information for a connection.",
    )
    .aliases(&["tnc"])
    .params(vec![
        p("ComputerName", "string")
            .position(0)
            .from_property()
            .aliases(&["RemoteAddress"]),
        p("Port", "int").aliases(&["RemotePort"]),
        p("CommonTCPPort", "string"),
        sw("TraceRoute"),
        p("InformationLevel", "string").one_of(&["Quiet", "Detailed"]),
    ])
    .add(registry, platform, || {
        Flow::boxed((), test_net_connection_step, nothing)
    });
}

/// Returns the record of the host.
fn host_record(cx: &mut dyn CmdletContext) -> Result<serde_json::Value, RuntimeError> {
    let result = run_nurt(cx, &Prog::new("host").text(), false)?;
    Ok(result
        .records
        .into_iter()
        .next()
        .unwrap_or(serde_json::Value::Null))
}

/// Returns the text of the key or a null value.
fn text_or_null(record: &serde_json::Value, key: &str) -> Value {
    match jstr(record, key) {
        Some(text) => Value::from(text),
        None => Value::Null,
    }
}

/// Implements the Get-ComputerInfo cmdlet.
fn computer_info_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let record = host_record(cx)?;
    let os = jstr(&record, "os").unwrap_or_default();
    let os_name = match os.as_str() {
        "windows" => "Microsoft Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let memory = ji64(&record, "memory_total").unwrap_or(0);
    let free = ji64(&record, "memory_free");
    let properties: Vec<(String, Value)> = vec![
        ("CsName".to_owned(), text_or_null(&record, "hostname")),
        ("CsUserName".to_owned(), text_or_null(&record, "user")),
        (
            "CsNumberOfLogicalProcessors".to_owned(),
            Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                ji64(&record, "cpus").unwrap_or(0),
            )),
        ),
        (
            "CsTotalPhysicalMemory".to_owned(),
            Value::UInt64(num_traits::AsPrimitive::<u64>::as_(memory.max(0))),
        ),
        ("OsName".to_owned(), Value::from(os_name)),
        ("OsVersion".to_owned(), text_or_null(&record, "os_version")),
        (
            "OsArchitecture".to_owned(),
            text_or_null(&record, "architecture"),
        ),
        ("OsLocale".to_owned(), text_or_null(&record, "locale")),
        (
            "OsFreePhysicalMemory".to_owned(),
            match free {
                Some(bytes) => {
                    Value::UInt64(num_traits::AsPrimitive::<u64>::as_(bytes.max(0) / 1024))
                }
                None => Value::Null,
            },
        ),
        (
            "OsUptime".to_owned(),
            match record.get("uptime").and_then(|v| v.as_f64()) {
                Some(milliseconds) => crate::objects::seconds_span(milliseconds / 1000.0),
                None => Value::Null,
            },
        ),
        ("TimeZone".to_owned(), text_or_null(&record, "timezone")),
        ("OsKernel".to_owned(), text_or_null(&record, "kernel")),
        ("HostHome".to_owned(), text_or_null(&record, "home")),
    ];
    let object = custom_owned(properties);
    let wanted = args.texts(cx, "Property");
    if wanted.is_empty() {
        return cx.write_object(object);
    }
    let mut chosen: Vec<(String, Value)> = Vec::new();
    for pattern in &wanted {
        for name in expand_property(&object, pattern) {
            if let Some(value) = crate::values::get_member(cx, &object, &name)? {
                chosen.push((name, value));
            }
        }
    }
    cx.write_object(custom_owned(chosen))
}

/// Builds the program of the power command.
fn power_program(command: &str, args: &Args) -> Prog {
    let program = Prog::new(command);
    match args.int("Delay") {
        Some(seconds) if seconds > 0 => program.opt_raw("delay", &duration_text(seconds * 1000)),
        _ => program,
    }
}

/// Implements the Restart-Computer cmdlet.
fn restart_computer_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if args.has("ComputerName") || args.has("Credential") {
        return Err(unsupported("Restarting a remote computer"));
    }
    let program = power_program("power.restart", args);
    run_change(cx, "localhost", "Restart-Computer", &program.text())?;
    Ok(())
}

/// Implements the Stop-Computer cmdlet.
fn stop_computer_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if args.has("ComputerName") || args.has("Credential") {
        return Err(unsupported("Stopping a remote computer"));
    }
    let program = power_program("power.shutdown", args);
    run_change(cx, "localhost", "Stop-Computer", &program.text())?;
    Ok(())
}

/// Builds the object of the time zone with the identifier.
fn time_zone_object(id: &str) -> Value {
    custom_typed(
        &["System.TimeZoneInfo", "System.Object"],
        vec![
            ("Id", Value::from(id)),
            ("DisplayName", Value::from(id)),
            ("StandardName", Value::from(id)),
            ("DaylightName", Value::from(id)),
            ("SupportsDaylightSavingTime", Value::Bool(true)),
        ],
    )
}

/// Implements the Get-TimeZone cmdlet.
fn get_time_zone_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let wanted: Vec<String> = {
        let mut list = args.texts(cx, "Id");
        list.extend(args.texts(cx, "Name"));
        list
    };
    let record = host_record(cx)?;
    let current = jstr(&record, "timezone").unwrap_or_else(|| "UTC".to_owned());
    if wanted.is_empty() {
        return cx.write_object(time_zone_object(&current));
    }
    for pattern in wanted {
        if wildcard_match(&pattern, &current) {
            cx.write_object(time_zone_object(&current))?;
        } else {
            cx.write_object(time_zone_object(&pattern))?;
        }
    }
    Ok(())
}

/// Implements the Set-TimeZone cmdlet.
fn set_time_zone_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let name = match args.text(cx, "Id").or_else(|| args.text(cx, "Name")) {
        Some(name) => name,
        None => match args.value("InputObject") {
            Some(object) => match crate::values::get_member(cx, &object, "Id")? {
                Some(id) => cx.to_text(&id),
                None => cx.to_text(&object),
            },
            None => return Ok(()),
        },
    };
    let program = Prog::new("clock.timezone_set").arg(&name);
    let result = run_change(cx, &name, "Set-TimeZone", &program.text())?;
    if result.is_some() && !cx.what_if() && args.flag("PassThru") {
        cx.write_object(time_zone_object(&name))?;
    }
    Ok(())
}

/// Implements the Get-Clipboard cmdlet.
fn clipboard_step(_state: &mut (), _cx: &mut dyn CmdletContext, _args: &Args) -> Run {
    Err(unsupported(
        "The clipboard (the engine has no command for it)",
    ))
}

/// Implements the Test-Connection cmdlet.
fn test_connection_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let count = args.int("Count").unwrap_or(4).max(1);
    let timeout = args.int("TimeoutSeconds").unwrap_or(2).max(1);
    let source = match cx
        .env_var("HOSTNAME")
        .or_else(|| cx.env_var("COMPUTERNAME"))
    {
        Some(name) => name,
        None => "localhost".to_owned(),
    };
    for target in args.texts(cx, "TargetName") {
        let program = Prog::new("network.ping")
            .arg(&target)
            .opt_int("count", count)
            .opt_raw("timeout", &duration_text(timeout * 1000));
        let result = run_nurt(cx, &program.text(), false)?;
        let record = result
            .records
            .into_iter()
            .next()
            .unwrap_or(serde_json::Value::Null);
        let sent = ji64(&record, "sent").unwrap_or(count);
        let received = ji64(&record, "received").unwrap_or(0);
        if args.flag("Quiet") {
            cx.write_object(Value::Bool(received > 0))?;
            continue;
        }
        let address = jstr(&record, "address").unwrap_or_default();
        let latency = record.get("rtt_avg").and_then(|v| v.as_f64());
        for index in 0..sent {
            let ok = index < received;
            cx.write_object(custom_typed(
                &[
                    "Microsoft.PowerShell.Commands.TestConnectionCommand+PingStatus",
                    "System.Object",
                ],
                vec![
                    (
                        "Ping",
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(index) + 1),
                    ),
                    ("Source", Value::from(source.as_str())),
                    ("Destination", Value::from(target.as_str())),
                    ("Address", Value::from(address.as_str())),
                    (
                        "Latency",
                        match (ok, latency) {
                            (true, Some(ms)) => {
                                Value::Int64(num_traits::AsPrimitive::<i64>::as_(ms.round()))
                            }
                            _ => Value::Int64(0),
                        },
                    ),
                    (
                        "Status",
                        Value::from(if ok { "Success" } else { "TimedOut" }),
                    ),
                    ("BufferSize", Value::Int32(32)),
                ],
            ))?;
        }
    }
    Ok(())
}

/// Converts the DNS record to its type name and its properties.
fn dns_value(record: &serde_json::Value) -> (String, Vec<(&'static str, Value)>) {
    let kind = jstr(record, "type").unwrap_or_default().to_uppercase();
    let data = jstr(record, "value").unwrap_or_default();
    let extra: Vec<(&'static str, Value)> = match kind.as_str() {
        "A" | "AAAA" => vec![("IPAddress", Value::from(data.as_str()))],
        "CNAME" | "NS" => vec![("NameHost", Value::from(data.as_str()))],
        "TXT" => vec![("Strings", Value::array(vec![Value::from(data.as_str())]))],
        "MX" => {
            let mut parts = data.splitn(2, ' ');
            let preference = parts
                .next()
                .and_then(|n| n.parse::<i32>().ok())
                .unwrap_or(0);
            let exchange = parts.next().unwrap_or("").to_owned();
            vec![
                ("NameExchange", Value::from(exchange)),
                ("Preference", Value::Int32(preference)),
            ]
        }
        _ => vec![("Data", Value::from(data.as_str()))],
    };
    (kind, extra)
}

/// Implements the Resolve-DnsName cmdlet.
fn resolve_dns_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let kind = args
        .text(cx, "Type")
        .unwrap_or_else(|| "A".to_owned())
        .to_ascii_lowercase();
    let known = ["a", "aaaa", "mx", "txt", "ns", "cname", "any"];
    if !known.contains(&kind.as_str()) {
        return Err(unsupported(&format!("The DNS record type {kind}")));
    }
    let servers = args.texts(cx, "Server");
    for name in args.texts(cx, "Name") {
        let mut program = Prog::new("network.resolve")
            .arg(&name)
            .opt_raw("type", &kind);
        if let Some(server) = servers.first() {
            program = program.opt("server", server);
        }
        let result = run_nurt(cx, &program.text(), false)?;
        if result.records.is_empty() {
            cx.write_error(
                RuntimeError::new(
                    "System.ComponentModel.Win32Exception",
                    format!("{name} : DNS name does not exist"),
                )
                .with_id("DNS_ERROR_RCODE_NAME_ERROR,Microsoft.DnsClient.Commands.ResolveDnsName")
                .with_category(ErrorCategory::ResourceUnavailable)
                .with_target(Value::from(name.as_str())),
            )?;
            continue;
        }
        for record in result.records {
            let (record_type, extra) = dns_value(&record);
            let ttl = record.get("ttl").and_then(|v| v.as_i64()).unwrap_or(0);
            let ttl_seconds = ttl / 1000;
            let mut properties: Vec<(&str, Value)> = vec![
                (
                    "Name",
                    Value::from(jstr(&record, "name").unwrap_or_else(|| name.clone())),
                ),
                ("Type", Value::from(record_type)),
                (
                    "TTL",
                    Value::Int32(num_traits::AsPrimitive::<i32>::as_(ttl_seconds)),
                ),
                ("Section", Value::from("Answer")),
            ];
            properties.extend(extra);
            cx.write_object(custom_typed(
                &["Microsoft.DnsClient.Commands.DnsRecord", "System.Object"],
                properties,
            ))?;
        }
    }
    Ok(())
}

/// Implements the Test-NetConnection cmdlet.
fn test_net_connection_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if args.has("Port") || args.has("CommonTCPPort") {
        return Err(unsupported(
            "Testing a TCP port (the engine has no command for it)",
        ));
    }
    if args.flag("TraceRoute") {
        return Err(unsupported(
            "Tracing a route (the engine has no command for it)",
        ));
    }
    let target = args
        .text(cx, "ComputerName")
        .unwrap_or_else(|| "internetbeacon.msedge.net".to_owned());
    let program = Prog::new("network.ping").arg(&target).opt_int("count", 1);
    let result = run_nurt(cx, &program.text(), false)?;
    let record = result
        .records
        .into_iter()
        .next()
        .unwrap_or(serde_json::Value::Null);
    let received = ji64(&record, "received").unwrap_or(0);
    let succeeded = received > 0;
    if args
        .text(cx, "InformationLevel")
        .is_some_and(|level| level.eq_ignore_ascii_case("Quiet"))
    {
        return cx.write_object(Value::Bool(succeeded));
    }
    cx.write_object(custom_typed(
        &[
            "NetConnectionResults.TestNetConnectionResult",
            "System.Object",
        ],
        vec![
            ("ComputerName", Value::from(target.as_str())),
            (
                "RemoteAddress",
                Value::from(jstr(&record, "address").unwrap_or_default()),
            ),
            ("PingSucceeded", Value::Bool(succeeded)),
            (
                "PingReplyDetails",
                match record.get("rtt_avg").and_then(|v| v.as_f64()) {
                    Some(ms) => custom_typed(
                        &["System.Net.NetworkInformation.PingReply", "System.Object"],
                        vec![
                            ("Status", Value::from("Success")),
                            (
                                "RoundtripTime",
                                Value::Int64(num_traits::AsPrimitive::<i64>::as_(ms.round())),
                            ),
                        ],
                    ),
                    None => Value::Null,
                },
            ),
        ],
    ))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
