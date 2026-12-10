// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::cim
// Responsibility:   The cmdlets of CimCmdlets and the compatibility cmdlet Get-WmiObject on the windows.cim command.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of `CimCmdlets` (`Get-CimInstance`, `Get-CimClass`,
//! `Invoke-CimMethod`, `New-CimSession`) and `Get-WmiObject` on the command
//! `windows.cim`.
//!
//! The commands exist on Windows only, so the cmdlets are registered there.
//! A remote `-ComputerName` needs WMI over DCOM or WSMan and reports
//! `E_PSRP_UNSUPPORTED`. A WQL `-Query` is translated to the parameters
//! `properties`, `class` and `where` of the command when it has the form
//! `SELECT <properties> FROM <class> [WHERE <condition>]`.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Prog, add_all, change, elements, emit, execute, invalid_parameters, is_local_computer,
    json_to_value, list, literal_of, object, object_cim, p, property, psrp_unsupported, raw,
    record_text, records, sw, text, value_text, wildcard,
};

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "CimCmdlets";
    let query_params = || {
        vec![
            p("ClassName", "string").position(0),
            p("Query", "string"),
            p("Namespace", "string"),
            p("Filter", "string"),
            p("Property", "string[]")
                .position(2)
                .aliases(&["SelectProperties"]),
            sw("KeyOnly"),
            p("ComputerName", "string[]").aliases(&["CN", "ServerName"]),
            p("CimSession", "object[]"),
        ]
    };
    let method_params = vec![
        p("ClassName", "string").position(0),
        p("MethodName", "string").position(1).mandatory(),
        p("Arguments", "hashtable").position(2).aliases(&["Args"]),
        p("Namespace", "string"),
        p("Query", "string"),
        p("InputObject", "object").from_pipeline(),
        p("ComputerName", "string[]").aliases(&["CN", "ServerName"]),
        p("CimSession", "object[]"),
    ];
    let wmi_params = vec![
        p("Class", "string").position(0).aliases(&["ClassName"]),
        p("Namespace", "string"),
        p("Filter", "string"),
        p("Query", "string"),
        p("Property", "string[]").position(1),
        p("ComputerName", "string[]").aliases(&["Cn"]),
    ];
    let defs = vec![
        Def::new(
            "Get-CimInstance",
            MODULE,
            "Gets the CIM instances of a class from a CIM server.",
            get_cim_instance,
        )
        .params(query_params())
        .windows(),
        Def::new(
            "Get-CimClass",
            MODULE,
            "Gets a list of CIM classes in a specific namespace.",
            get_cim_class,
        )
        .params(vec![
            p("ClassName", "string").position(0),
            p("Namespace", "string"),
            p("ComputerName", "string[]").aliases(&["CN", "ServerName"]),
        ])
        .windows(),
        Def::new(
            "Invoke-CimMethod",
            MODULE,
            "Invokes a method of a CIM class.",
            invoke_cim_method,
        )
        .params(method_params)
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "New-CimSession",
            MODULE,
            "Creates a CIM session.",
            new_cim_session,
        )
        .params(vec![
            p("ComputerName", "string[]")
                .position(0)
                .aliases(&["CN", "ServerName"]),
        ])
        .windows(),
        Def::new(
            "Get-WmiObject",
            "Microsoft.PowerShell.Management",
            "Gets instances of WMI classes (compatibility with Windows PowerShell 5.1).",
            get_wmi_object,
        )
        .params(wmi_params)
        .aliases(&["gwmi"])
        .windows(),
    ];
    add_all(registry, platform, defs);
}

/// `root/cimv2` for `root\cimv2`.
fn normalize_namespace(namespace: &str) -> String {
    namespace.replace('\\', "/").trim_matches('/').to_owned()
}

/// The properties, class and condition of `SELECT … FROM … [WHERE …]`.
fn parse_wql(query: &str) -> Option<(Vec<String>, String, Option<String>)> {
    let lower = query.to_ascii_lowercase();
    let select = lower.find("select ")?;
    let from = lower.find(" from ")?;
    if from < select + 7 {
        return None;
    }
    let properties: Vec<String> = query[select + 7..from]
        .split(',')
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty() && part != "*")
        .collect();
    let rest = &query[from + 6..];
    let lower_rest = &lower[from + 6..];
    let (class, condition) = match lower_rest.find(" where ") {
        Some(position) => (
            rest[..position].trim().to_owned(),
            Some(rest[position + 7..].trim().to_owned()),
        ),
        None => (rest.trim().to_owned(), None),
    };
    if class.is_empty() || class.contains(char::is_whitespace) {
        return None;
    }
    Some((properties, class, condition))
}

/// The arguments of one query shared by `Get-CimInstance` and
/// `Get-WmiObject`.
struct Query {
    class: String,
    namespace: String,
    filter: Option<String>,
    properties: Vec<String>,
}

/// Rejects the remote parameters that the feature does not support.
fn reject_remote(cx: &mut dyn CmdletContext, feature: &str) -> Result<(), RuntimeError> {
    for computer in list(cx, "ComputerName") {
        if !is_local_computer(cx, &computer) {
            return Err(psrp_unsupported(&format!(
                "{feature} -ComputerName {computer}"
            )));
        }
    }
    if let Some(sessions) = raw(cx, "CimSession") {
        for session in elements(&sessions) {
            if let Some(name) = property(&session, "ComputerName") {
                let computer = value_text(cx, &name);
                if !is_local_computer(cx, &computer) {
                    return Err(psrp_unsupported(&format!(
                        "{feature} -CimSession {computer}"
                    )));
                }
            }
        }
    }
    Ok(())
}

/// Reads the query from the parameters of the cmdlet.
fn read_query(cx: &mut dyn CmdletContext, class_parameter: &str) -> Result<Query, RuntimeError> {
    let namespace = text(cx, "Namespace").map_or_else(
        || "root/cimv2".to_owned(),
        |value| normalize_namespace(&value),
    );
    let mut properties = list(cx, "Property");
    let mut filter = text(cx, "Filter");
    let class_name = text(cx, class_parameter);
    let query = text(cx, "Query");
    let class = match (class_name, query) {
        (Some(_), Some(_)) => {
            return Err(invalid_parameters(
                "-ClassName and -Query cannot be used together.",
            ));
        }
        (Some(class), None) => class,
        (None, Some(query)) => {
            let (selected, class, condition) = parse_wql(&query).ok_or_else(|| {
                invalid_parameters(
                    "The query must have the form SELECT <properties> FROM <class> [WHERE <condition>].",
                )
            })?;
            if properties.is_empty() {
                properties = selected;
            }
            if filter.is_none() {
                filter = condition;
            }
            class
        }
        (None, None) => {
            return Err(invalid_parameters("-ClassName or -Query is required."));
        }
    };
    Ok(Query {
        class,
        namespace,
        filter,
        properties,
    })
}

/// Builds the program that runs the query.
fn query_program(query: &Query) -> Prog {
    let mut program = Prog::new("windows.cim").pos(&query.class);
    if query.namespace != "root/cimv2" {
        program = program.str("namespace", &query.namespace);
    }
    program = program.opt("where", query.filter.as_deref());
    program.list("properties", &query.properties)
}

/// An instance of a CIM class from a record of `windows.cim`.
fn cim_instance(record: &serde_json::Value, namespace: &str, class: &str) -> Value {
    let reported = record_text(record, &["class", "__CLASS"]);
    let class_name = if reported.is_empty() {
        class
    } else {
        reported.as_str()
    };
    let nested = record
        .get("properties")
        .and_then(serde_json::Value::as_object);
    let source = nested.or_else(|| record.as_object());
    let mut properties: Vec<(&str, Value)> = Vec::new();
    if let Some(map) = source {
        for (name, value) in map {
            if nested.is_none() && matches!(name.as_str(), "class" | "path") {
                continue;
            }
            properties.push((name.as_str(), json_to_value(value)));
        }
    }
    properties.push(("PSComputerName", Value::Null));
    object_cim(properties, namespace, class_name)
}

/// Runs the query of the class and writes the instances to the output.
fn run_query(
    cx: &mut dyn CmdletContext,
    feature: &str,
    class_parameter: &str,
) -> Result<(), RuntimeError> {
    reject_remote(cx, feature)?;
    let query = read_query(cx, class_parameter)?;
    let program = query_program(&query).build();
    let result = execute(cx, "windows.cim", &program, false)?;
    let out: Vec<Value> = records(&result)
        .iter()
        .map(|record| cim_instance(record, &query.namespace, &query.class))
        .collect();
    emit(cx, out)
}

/// Implements the Get-CimInstance cmdlet.
fn get_cim_instance(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    run_query(cx, "Get-CimInstance", "ClassName")
}

/// Implements the Get-WmiObject cmdlet.
fn get_wmi_object(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    run_query(cx, "Get-WmiObject", "Class")
}

/// Implements the Get-CimClass cmdlet.
fn get_cim_class(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    reject_remote(cx, "Get-CimClass")?;
    let namespace = text(cx, "Namespace").map_or_else(
        || "root/cimv2".to_owned(),
        |value| normalize_namespace(&value),
    );
    let pattern = text(cx, "ClassName");
    let mut program = Prog::new("windows.cim").pos("meta_class");
    if namespace != "root/cimv2" {
        program = program.str("namespace", &namespace);
    }
    if let Some(pattern) = &pattern
        && !pattern.contains('*')
        && !pattern.contains('?')
    {
        program = program.str(
            "where",
            &format!("__CLASS = '{}'", pattern.replace('\'', "''")),
        );
    }
    let result = execute(cx, "windows.cim", &program.build(), false)?;
    let mut out = Vec::new();
    for record in records(&result) {
        let name = record_text(record, &["__CLASS", "CimClassName", "class", "name"]);
        if let Some(pattern) = &pattern
            && !wildcard(pattern, &name)
        {
            continue;
        }
        out.push(object_cim(
            vec![
                ("CimClassName", Value::from(name.as_str())),
                (
                    "CimSuperClassName",
                    Value::from(record_text(record, &["__SUPERCLASS", "CimSuperClassName"])),
                ),
                ("CimClassProperties", Value::Null),
                ("CimClassMethods", Value::Null),
            ],
            &namespace,
            "CimClass",
        ));
    }
    emit(cx, out)
}

/// Implements the Invoke-CimMethod cmdlet.
fn invoke_cim_method(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    reject_remote(cx, "Invoke-CimMethod")?;
    let method = text(cx, "MethodName").unwrap_or_default();
    let mut query = Query {
        class: String::new(),
        namespace: text(cx, "Namespace").map_or_else(
            || "root/cimv2".to_owned(),
            |value| normalize_namespace(&value),
        ),
        filter: None,
        properties: Vec::new(),
    };
    if let Some(input) = raw(cx, "InputObject") {
        let names = super::support::type_names_of(&input);
        let class = names
            .iter()
            .find_map(|name| {
                name.rsplit_once('#')
                    .map(|(_, rest)| rest.rsplit('/').next().unwrap_or(rest).to_owned())
            })
            .unwrap_or_default();
        query.class = class;
        for key in ["Name", "ProcessId", "Handle", "DeviceID"] {
            if let Some(value) = property(&input, key) {
                let rendered = value_text(cx, &value);
                let condition =
                    if rendered.chars().all(|c| c.is_ascii_digit()) && !rendered.is_empty() {
                        format!("{key} = {rendered}")
                    } else {
                        format!("{key} = '{}'", rendered.replace('\'', "''"))
                    };
                query.filter = Some(condition);
                break;
            }
        }
    } else if text(cx, "ClassName").is_some() || text(cx, "Query").is_some() {
        let read = read_query(cx, "ClassName")?;
        query = read;
    } else {
        return Err(invalid_parameters(
            "-ClassName, -Query or -InputObject is required.",
        ));
    }
    let mut arguments: Vec<(String, String)> = Vec::new();
    if let Some(Value::Hashtable(table)) = raw(cx, "Arguments") {
        for (key, value) in table.entries() {
            let name = value_text(cx, &key);
            arguments.push((name, literal_of(cx, &value)));
        }
    }
    let mut program = Prog::new("windows.cim").pos(&query.class);
    if query.namespace != "root/cimv2" {
        program = program.str("namespace", &query.namespace);
    }
    program = program
        .opt("where", query.filter.as_deref())
        .str("invoke", &method)
        .map("arguments", &arguments);
    let built = program.build();
    let target = format!("{}.{}", query.class, method);
    if let Some(result) = change(cx, &target, "Invoke-CimMethod", "windows.cim", &built)? {
        let value = result
            .records
            .iter()
            .find_map(|record| record.get("return_value"))
            .map_or(Value::Int64(0), json_to_value);
        emit(
            cx,
            vec![object(
                vec![("ReturnValue", value), ("PSComputerName", Value::Null)],
                &["Microsoft.Management.Infrastructure.CimMethodResult"],
            )],
        )?;
    }
    Ok(())
}

/// Implements the New-CimSession cmdlet.
fn new_cim_session(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let mut computers = list(cx, "ComputerName");
    if computers.is_empty() {
        computers.push("localhost".to_owned());
    }
    let mut out = Vec::new();
    for computer in computers {
        if !is_local_computer(cx, &computer) {
            return Err(psrp_unsupported(&format!(
                "New-CimSession -ComputerName {computer}"
            )));
        }
        out.push(object(
            vec![
                ("ComputerName", Value::from(computer.as_str())),
                ("Protocol", Value::from("Local")),
                ("Id", Value::Int32(1)),
            ],
            &["Microsoft.Management.Infrastructure.CimSession"],
        ));
    }
    emit(cx, out)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
