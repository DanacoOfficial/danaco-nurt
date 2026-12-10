// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::testing
// Responsibility:   A stand-in for the runtime services used by the tests of the emulated types.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A minimal [`CallContext`] for tests.
//!
//! The conversions implement the rules the tests need: numbers, text,
//! booleans, characters, enums by name and the `convert_from` hook of the
//! target type. Script blocks cannot be invoked.

use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::Arc;

use nurt_ps_runtime::context::{CallContext, HostStream, Platform, PsHost};
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::gateway::SystemGateway;
use nurt_ps_runtime::instance::NetInstance;
use nurt_ps_runtime::types::{PsType, TypeProvider, TypeRef, TypeRegistry};
use nurt_ps_runtime::value::{EnumValue, ScriptBlockRef, Value, fold_case};

/// A host that records output and answers input from a queue.
#[derive(Default)]
pub(crate) struct BufferHost {
    pub(crate) output: String,
    pub(crate) errors: String,
    pub(crate) input: Vec<String>,
}

impl PsHost for BufferHost {
    /// Returns the name of the test host.
    fn name(&self) -> &str {
        "TestHost"
    }

    /// Writes the text to the stream of the test host.
    fn write(&mut self, stream: HostStream, text: &str) {
        match stream {
            HostStream::Error => self.errors.push_str(text),
            _ => self.output.push_str(text),
        }
    }

    /// Reads the next input line of the test host.
    fn read_line(&mut self, _prompt: Option<&str>) -> Option<String> {
        if self.input.is_empty() {
            None
        } else {
            Some(self.input.remove(0))
        }
    }

    /// Reads the next input line of the test host as a secure line.
    fn read_line_secure(&mut self, prompt: Option<&str>) -> Option<String> {
        self.read_line(prompt)
    }

    /// Returns the width of the test host.
    fn width(&self) -> usize {
        120
    }

    /// Returns false because the test host is not interactive.
    fn is_interactive(&self) -> bool {
        false
    }

    /// Returns false because the test host does not support ANSI sequences.
    fn supports_ansi(&self) -> bool {
        false
    }
}

/// The test context.
pub(crate) struct TestContext {
    registry: TypeRegistry,
    env: Vec<(String, String)>,
    dir: PathBuf,
    pub(crate) host: BufferHost,
    gateway: Option<Arc<dyn SystemGateway>>,
}

impl TestContext {
    /// A context that resolves types through `provider`.
    pub(crate) fn new(provider: Arc<dyn TypeProvider>) -> Self {
        let registry = TypeRegistry::new();
        registry.add_provider(provider);
        TestContext {
            registry,
            env: vec![
                ("HOME".to_owned(), "/home/user".to_owned()),
                ("USER".to_owned(), "user".to_owned()),
                ("LANG".to_owned(), "en_US.UTF-8".to_owned()),
            ],
            dir: std::env::temp_dir(),
            host: BufferHost::default(),
            gateway: None,
        }
    }

    /// Sets the directory relative paths resolve against.
    pub(crate) fn set_dir(&mut self, dir: PathBuf) {
        self.dir = dir;
    }

    /// Installs a gateway.
    pub(crate) fn set_gateway(&mut self, gateway: Option<Arc<dyn SystemGateway>>) {
        self.gateway = gateway;
    }

    /// The type named `name`, resolved as a script does.
    pub(crate) fn ty(&self, name: &str) -> Result<TypeRef, RuntimeError> {
        self.registry
            .resolve(name, &[], &[])
            .ok_or_else(|| RuntimeError::dotnet_unavailable(name))
    }

    /// A generic type with arguments.
    pub(crate) fn generic(&self, name: &str, args: &[&str]) -> Result<TypeRef, RuntimeError> {
        let mut resolved = Vec::new();
        for a in args {
            resolved.push(self.ty(a)?);
        }
        self.registry
            .resolve(name, &resolved, &[])
            .ok_or_else(|| RuntimeError::dotnet_unavailable(name))
    }

    /// `[type]::member` as a property.
    pub(crate) fn static_get(&mut self, ty: &str, member: &str) -> Result<Value, RuntimeError> {
        let t = self.ty(ty)?;
        match t.get_static(member, self)? {
            Some(v) => Ok(v),
            None => Err(RuntimeError::runtime(format!(
                "no static property {ty}::{member}"
            ))),
        }
    }

    /// `[type]::member(args)`.
    pub(crate) fn static_call(
        &mut self,
        ty: &str,
        member: &str,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let t = self.ty(ty)?;
        match t.invoke_static(member, args, self)? {
            Some(v) => Ok(v),
            None => Err(RuntimeError::runtime(format!(
                "no static method {ty}::{member}"
            ))),
        }
    }

    /// `[type]::new(args)`.
    pub(crate) fn new_object(&mut self, ty: &str, args: &[Value]) -> Result<Value, RuntimeError> {
        let t = self.ty(ty)?;
        t.construct(args, self)
    }

    /// `[Generic[args]]::new(ctor)`.
    pub(crate) fn new_generic(
        &mut self,
        name: &str,
        type_args: &[&str],
        ctor: &[Value],
    ) -> Result<Value, RuntimeError> {
        let t = self.generic(name, type_args)?;
        t.construct(ctor, self)
    }

    /// Returns the type of the value.
    fn type_for_value(&self, value: &Value) -> Result<TypeRef, RuntimeError> {
        let name = match value {
            Value::Array(_) => "System.Array".to_owned(),
            Value::Hashtable(t) => {
                if t.is_ordered() {
                    "System.Collections.Specialized.OrderedDictionary".to_owned()
                } else {
                    "System.Collections.Hashtable".to_owned()
                }
            }
            other => other
                .type_name()
                .ok_or_else(|| RuntimeError::runtime("null has no members"))?,
        };
        self.ty(&name)
    }

    /// `$value.member(args)`.
    pub(crate) fn call(
        &mut self,
        target: &Value,
        member: &str,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        if let Value::Instance(instance) = target {
            return match instance.invoke_method(member, args, self)? {
                Some(v) => Ok(v),
                None => Err(RuntimeError::runtime(format!("no method {member}"))),
            };
        }
        let t = self.type_for_value(target)?;
        match t.invoke_instance_method(target, member, args, self)? {
            Some(v) => Ok(v),
            None => Err(RuntimeError::runtime(format!("no method {member}"))),
        }
    }

    /// `$value.member`.
    pub(crate) fn prop(&mut self, target: &Value, member: &str) -> Result<Value, RuntimeError> {
        if let Value::Instance(instance) = target {
            return match instance.get_property(member, self)? {
                Some(v) => Ok(v),
                None => Err(RuntimeError::runtime(format!("no property {member}"))),
            };
        }
        let t = self.type_for_value(target)?;
        match t.get_instance_property(target, member, self)? {
            Some(v) => Ok(v),
            None => Err(RuntimeError::runtime(format!("no property {member}"))),
        }
    }

    /// The text of a value.
    pub(crate) fn text(&mut self, value: &Value) -> String {
        self.to_text(value)
    }

    /// Returns the value as a floating point number when it is numeric.
    fn number(&self, value: &Value) -> Option<f64> {
        Some(match value {
            Value::SByte(n) => f64::from(*n),
            Value::Byte(n) => f64::from(*n),
            Value::Int16(n) => f64::from(*n),
            Value::UInt16(n) => f64::from(*n),
            Value::Int32(n) => f64::from(*n),
            Value::UInt32(n) => f64::from(*n),
            Value::Int64(n) => *n as f64,
            Value::UInt64(n) => *n as f64,
            Value::Single(n) => f64::from(*n),
            Value::Double(n) => *n,
            Value::Char(n) => f64::from(*n),
            Value::Bool(b) => f64::from(u8::from(*b)),
            Value::Enum(e) => e.value as f64,
            _ => return None,
        })
    }

    /// Converts the value to the type with the name.
    fn convert_named(&mut self, value: &Value, name: &str) -> Result<Value, RuntimeError> {
        let bad = |from: &Value, to: &str| {
            RuntimeError::invalid_cast(
                &format!("{from:?}"),
                &from.type_name().unwrap_or_default(),
                to,
            )
        };
        let as_text = |this: &mut TestContext| this.to_text(value);
        match name {
            "System.Object" => Ok(value.clone()),
            "System.String" => Ok(Value::string(as_text(self))),
            "System.Boolean" => Ok(Value::Bool(self.to_bool(value))),
            "System.Char" => match value {
                Value::Char(c) => Ok(Value::Char(*c)),
                Value::String(s) if s.encode_utf16().count() == 1 => {
                    Ok(Value::Char(s.encode_utf16().next().unwrap_or(0)))
                }
                other => match self.number(other) {
                    Some(n) => Ok(Value::Char(num_traits::AsPrimitive::<u16>::as_(n))),
                    None => Err(bad(value, name)),
                },
            },
            "System.Int32" | "System.Int64" | "System.Int16" | "System.Byte" | "System.UInt32"
            | "System.UInt64" | "System.UInt16" | "System.SByte" => {
                let n: f64 = match value {
                    Value::String(s) => match s.trim().parse::<f64>() {
                        Ok(n) => n,
                        Err(_) => return Err(bad(value, name)),
                    },
                    other => self.number(other).ok_or_else(|| bad(value, name))?,
                };
                let r = num_traits::AsPrimitive::<i64>::as_(n.round_ties_even());
                Ok(match name {
                    "System.Int32" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(r)),
                    "System.Int64" => Value::Int64(r),
                    "System.Int16" => Value::Int16(num_traits::AsPrimitive::<i16>::as_(r)),
                    "System.Byte" => Value::Byte(num_traits::AsPrimitive::<u8>::as_(r)),
                    "System.UInt32" => Value::UInt32(num_traits::AsPrimitive::<u32>::as_(r)),
                    "System.UInt64" => Value::UInt64(num_traits::AsPrimitive::<u64>::as_(r)),
                    "System.UInt16" => Value::UInt16(num_traits::AsPrimitive::<u16>::as_(r)),
                    _ => Value::SByte(num_traits::AsPrimitive::<i8>::as_(r)),
                })
            }
            "System.Double" | "System.Single" => {
                let n: f64 = match value {
                    Value::String(s) => s.trim().parse::<f64>().map_err(|_| bad(value, name))?,
                    other => self.number(other).ok_or_else(|| bad(value, name))?,
                };
                Ok(if name == "System.Double" {
                    Value::Double(n)
                } else {
                    Value::Single(num_traits::AsPrimitive::<f32>::as_(n))
                })
            }
            "System.Decimal" => {
                let text = as_text(self);
                text.parse::<rust_decimal::Decimal>()
                    .map(Value::Decimal)
                    .map_err(|_| bad(value, name))
            }
            _ => {
                let target = self.ty(name)?;
                self.convert(value, &target)
            }
        }
    }
}

impl CallContext for TestContext {
    /// Returns the type registry.
    fn types(&self) -> &TypeRegistry {
        &self.registry
    }

    /// Converts the value to the type.
    fn convert(&mut self, value: &Value, target: &TypeRef) -> Result<Value, RuntimeError> {
        if target.is_instance(value) && !matches!(value, Value::String(_)) {
            return Ok(value.clone());
        }
        if let Some(values) = target.enum_values() {
            let found = match value {
                Value::String(text) => values
                    .iter()
                    .find(|(n, _)| fold_case(n) == fold_case(text))
                    .map(|(_, v)| *v),
                other => self.number(other).map(num_traits::AsPrimitive::<i128>::as_),
            };
            return match found {
                Some(v) => Ok(Value::Enum(EnumValue {
                    enum_type: target.clone(),
                    value: v,
                })),
                None => Err(RuntimeError::invalid_cast(
                    &self.to_text(value),
                    &value.type_name().unwrap_or_default(),
                    target.full_name(),
                )),
            };
        }
        if let Some(converted) = target.convert_from(value, self)? {
            return Ok(converted);
        }
        match target.full_name() {
            "System.Int32" | "System.Int64" | "System.Int16" | "System.Byte" | "System.UInt32"
            | "System.UInt64" | "System.UInt16" | "System.SByte" | "System.Double"
            | "System.Single" | "System.Decimal" | "System.Boolean" | "System.Char"
            | "System.String" | "System.Object" => {
                let name = target.full_name().to_owned();
                self.convert_named(value, &name)
            }
            other => {
                if target.is_instance(value) {
                    Ok(value.clone())
                } else {
                    Err(RuntimeError::invalid_cast(
                        &self.to_text(value),
                        &value.type_name().unwrap_or_default(),
                        other,
                    ))
                }
            }
        }
    }

    /// Converts the value to the type with the name.
    fn convert_to(&mut self, value: &Value, type_name: &str) -> Result<Value, RuntimeError> {
        let target = self.ty(type_name)?;
        let name = target.full_name().to_owned();
        match name.as_str() {
            "System.Int32" | "System.Int64" | "System.Int16" | "System.Byte" | "System.UInt32"
            | "System.UInt64" | "System.UInt16" | "System.SByte" | "System.Double"
            | "System.Single" | "System.Decimal" | "System.Boolean" | "System.Char"
            | "System.String" | "System.Object" => self.convert_named(value, &name),
            _ => self.convert(value, &target),
        }
    }

    /// Returns the text of the value.
    fn to_text(&mut self, value: &Value) -> String {
        match value {
            Value::Null | Value::AutomationNull => String::new(),
            Value::String(s) => s.to_string(),
            Value::Bool(b) | Value::Switch(b) => (if *b { "True" } else { "False" }).to_owned(),
            Value::Char(c) => String::from_utf16_lossy(&[*c]),
            Value::Int32(n) => n.to_string(),
            Value::Int64(n) => n.to_string(),
            Value::Int16(n) => n.to_string(),
            Value::UInt16(n) => n.to_string(),
            Value::UInt32(n) => n.to_string(),
            Value::UInt64(n) => n.to_string(),
            Value::Byte(n) => n.to_string(),
            Value::SByte(n) => n.to_string(),
            Value::Single(n) => n.to_string(),
            Value::Double(n) => n.to_string(),
            Value::Decimal(n) => n.to_string(),
            Value::BigInt(n) => n.to_string(),
            Value::Enum(e) => {
                let values = e.enum_type.enum_values().unwrap_or_default();
                match values.iter().find(|(_, v)| *v == e.value) {
                    Some((n, _)) => n.clone(),
                    None => e.value.to_string(),
                }
            }
            Value::Array(a) => {
                let items = a.to_vec();
                let parts: Vec<String> = items.iter().map(|v| self.to_text(v)).collect();
                parts.join(" ")
            }
            Value::Instance(i) => i.to_text(self),
            Value::Type(t) => t.full_name().to_owned(),
            other => format!("{other:?}"),
        }
    }

    /// Returns the boolean meaning of the value.
    fn to_bool(&mut self, value: &Value) -> bool {
        match value {
            Value::Null | Value::AutomationNull => false,
            Value::Bool(b) | Value::Switch(b) => *b,
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            other => self.number(other) != Some(0.0),
        }
    }

    /// Compares the two values.
    fn compare(
        &mut self,
        left: &Value,
        right: &Value,
        case_sensitive: bool,
    ) -> Result<Ordering, RuntimeError> {
        if let (Some(a), Some(b)) = (self.number(left), self.number(right)) {
            return Ok(a.partial_cmp(&b).unwrap_or(Ordering::Equal));
        }
        match (left, right) {
            (Value::String(a), Value::String(b)) => Ok(if case_sensitive {
                a.cmp(b)
            } else {
                fold_case(a).cmp(&fold_case(b))
            }),
            (Value::DateTime(a), Value::DateTime(b)) => Ok(a.ticks.cmp(&b.ticks)),
            (Value::TimeSpan(a), Value::TimeSpan(b)) => Ok(a.ticks.cmp(&b.ticks)),
            (Value::Instance(a), other) => a
                .compare(other, self)
                .ok_or_else(|| RuntimeError::runtime("values are not comparable")),
            _ => Err(RuntimeError::runtime("values are not comparable")),
        }
    }

    /// Returns whether the two values are equal, optionally ignoring the case.
    fn equals(&mut self, left: &Value, right: &Value, case_sensitive: bool) -> bool {
        if left.is_null() || right.is_null() {
            return left.is_null() && right.is_null();
        }
        if let (Some(a), Some(b)) = (self.number(left), self.number(right)) {
            return a.partial_cmp(&b) == Some(std::cmp::Ordering::Equal);
        }
        match (left, right) {
            (Value::String(a), Value::String(b)) => {
                if case_sensitive {
                    a == b
                } else {
                    fold_case(a) == fold_case(b)
                }
            }
            (Value::DateTime(a), Value::DateTime(b)) => a.ticks == b.ticks,
            (Value::TimeSpan(a), Value::TimeSpan(b)) => a.ticks == b.ticks,
            (Value::Decimal(a), Value::Decimal(b)) => a == b,
            (Value::Instance(a), other) => a.equals(other, self),
            (a, b) => a == b,
        }
    }

    /// Reports that the test context cannot invoke script blocks.
    fn invoke_script_block(
        &mut self,
        _block: &ScriptBlockRef,
        _this: Option<Value>,
        _input: Option<Value>,
        _args: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        Err(RuntimeError::runtime(
            "script blocks cannot be invoked in this test context",
        ))
    }

    /// Returns no variable because the test context has none.
    fn get_variable(&self, _name: &str) -> Option<Value> {
        None
    }

    /// Returns the strict mode level, which is zero.
    fn strict_mode(&self) -> u32 {
        0
    }

    /// Returns the current location of the test context.
    fn location(&self) -> PathBuf {
        self.dir.clone()
    }

    /// Returns the process directory of the test context.
    fn process_directory(&self) -> PathBuf {
        self.dir.clone()
    }

    /// Resolves the path against the directory of the test context.
    fn resolve_path(&self, path: &str) -> PathBuf {
        let p = std::path::Path::new(path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.dir.join(p)
        }
    }

    /// Returns the value of the environment variable of the test context.
    fn env_var(&self, name: &str) -> Option<String> {
        self.env
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }

    /// Sets or removes the environment variable of the test context.
    fn set_env_var(&mut self, name: &str, value: Option<String>) {
        self.env.retain(|(k, _)| k != name);
        if let Some(v) = value {
            self.env.push((name.to_owned(), v));
        }
    }

    /// Returns the environment of the test context.
    fn environment(&self) -> Vec<(String, String)> {
        self.env.clone()
    }

    /// Returns the platform of the test context.
    fn platform(&self) -> Platform {
        Platform::current()
    }

    /// Returns the system gateway of the test context.
    fn system(&self) -> Option<Arc<dyn SystemGateway>> {
        self.gateway.clone()
    }

    /// Returns the host of the test context.
    fn host(&mut self) -> &mut dyn PsHost {
        &mut self.host
    }

    /// Returns false because the test context is never stopping.
    fn stopping(&self) -> bool {
        false
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
