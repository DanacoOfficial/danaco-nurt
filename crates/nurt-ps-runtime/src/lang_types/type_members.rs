// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::lang_types::type_members
// Responsibility:   Implementation of the type interface for the language types: names, construction, static and instance members.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Returns the numeric limit of the primitive type.
pub(super) fn numeric_limits(prim: Prim, name: &str) -> Option<Value> {
    let lower = name.to_ascii_lowercase();
    let range = match prim {
        Prim::SByte => (i128::from(i8::MIN), i128::from(i8::MAX)),
        Prim::Byte => (0, i128::from(u8::MAX)),
        Prim::Int16 => (i128::from(i16::MIN), i128::from(i16::MAX)),
        Prim::UInt16 => (0, i128::from(u16::MAX)),
        Prim::Int32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
        Prim::UInt32 => (0, i128::from(u32::MAX)),
        Prim::Int64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
        Prim::UInt64 => (0, i128::from(u64::MAX)),
        Prim::Double => {
            return match lower.as_str() {
                "maxvalue" => Some(Value::Double(f64::MAX)),
                "minvalue" => Some(Value::Double(f64::MIN)),
                "epsilon" => Some(Value::Double(f64::from_bits(1))),
                "nan" => Some(Value::Double(f64::NAN)),
                "positiveinfinity" => Some(Value::Double(f64::INFINITY)),
                "negativeinfinity" => Some(Value::Double(f64::NEG_INFINITY)),
                _ => None,
            };
        }
        Prim::Single => {
            return match lower.as_str() {
                "maxvalue" => Some(Value::Single(f32::MAX)),
                "minvalue" => Some(Value::Single(f32::MIN)),
                "nan" => Some(Value::Single(f32::NAN)),
                _ => None,
            };
        }
        Prim::Decimal => {
            return match lower.as_str() {
                "maxvalue" => Some(Value::Decimal(rust_decimal::Decimal::MAX)),
                "minvalue" => Some(Value::Decimal(rust_decimal::Decimal::MIN)),
                "zero" => Some(Value::Decimal(rust_decimal::Decimal::ZERO)),
                "one" => Some(Value::Decimal(rust_decimal::Decimal::ONE)),
                _ => None,
            };
        }
        Prim::Char => {
            return match lower.as_str() {
                "maxvalue" => Some(Value::Char(0xFFFF)),
                "minvalue" => Some(Value::Char(0)),
                _ => None,
            };
        }
        Prim::DateTime => {
            return match lower.as_str() {
                "minvalue" => Some(Value::DateTime(PsDateTime::new(
                    0,
                    DateTimeKind::Unspecified,
                ))),
                "maxvalue" => Some(Value::DateTime(PsDateTime::new(
                    3_155_378_975_999_999_999,
                    DateTimeKind::Unspecified,
                ))),
                _ => None,
            };
        }
        Prim::TimeSpan => {
            return match lower.as_str() {
                "zero" => Some(Value::TimeSpan(PsTimeSpan::from_ticks(0))),
                "maxvalue" => Some(Value::TimeSpan(PsTimeSpan::from_ticks(i64::MAX))),
                "minvalue" => Some(Value::TimeSpan(PsTimeSpan::from_ticks(i64::MIN))),
                _ => None,
            };
        }
        _ => return None,
    };
    match lower.as_str() {
        "maxvalue" => Some(prim.make_int(range.1)),
        "minvalue" => Some(prim.make_int(range.0)),
        _ => None,
    }
}

impl LangType {
    /// Returns the primitive type of the language type.
    pub(super) fn prim(&self) -> Option<Prim> {
        match &self.which {
            LangKind::Primitive(prim) => Some(*prim),
            _ => None,
        }
    }

    /// Returns the static member of the primitive type.
    pub(super) fn static_prim(
        &self,
        prim: Prim,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        if prim == Prim::Str {
            return Ok(Some(match (lower.as_str(), args.len()) {
                ("isnullorempty", 1) => Value::Bool(match &arg(args, 0) {
                    Value::Null | Value::AutomationNull => true,
                    Value::String(text) => text.is_empty(),
                    _ => false,
                }),
                ("isnullorwhitespace", 1) => Value::Bool(match &arg(args, 0) {
                    Value::Null | Value::AutomationNull => true,
                    Value::String(text) => text.trim().is_empty(),
                    _ => false,
                }),
                ("join", _) if !args.is_empty() => {
                    let separator = cx.to_text(&arg(args, 0));
                    let mut parts = Vec::new();
                    let rest: Vec<Value> = if args.len() == 2 {
                        match &arg(args, 1) {
                            Value::Array(array) => array.to_vec(),
                            other => match other {
                                Value::Instance(instance) => instance
                                    .enumerate(cx)
                                    .unwrap_or_else(|| vec![other.clone()]),
                                _ => vec![other.clone()],
                            },
                        }
                    } else {
                        args.get(1..).unwrap_or_default().to_vec()
                    };
                    for item in &rest {
                        parts.push(cx.to_text(item));
                    }
                    s(parts.join(&separator))
                }
                ("concat", _) => {
                    let mut result = String::new();
                    for arg in args {
                        result.push_str(&cx.to_text(arg));
                    }
                    s(result)
                }
                ("format", _) if !args.is_empty() => {
                    let format = cx.to_text(&arg(args, 0));
                    let rest: Vec<Value> = if args.len() == 2 {
                        match &arg(args, 1) {
                            Value::Array(array) => array.to_vec(),
                            other => vec![other.clone()],
                        }
                    } else {
                        args.get(1..).unwrap_or_default().to_vec()
                    };
                    let text = crate::operators::format_string(&format, &rest, cx)?;
                    s(text)
                }
                ("compare", 2) | ("compare", 3) => {
                    let a = cx.to_text(&arg(args, 0));
                    let b = cx.to_text(&arg(args, 1));
                    let ignore = args.len() == 3 && cx.to_bool(&arg(args, 2));
                    Value::Int32(match compare_text(&a, &b, !ignore) {
                        Ordering::Less => -1,
                        Ordering::Equal => 0,
                        Ordering::Greater => 1,
                    })
                }
                ("equals", 2) => {
                    Value::Bool(cx.to_text(&arg(args, 0)) == cx.to_text(&arg(args, 1)))
                }
                ("copy", 1) => s(cx.to_text(&arg(args, 0))),
                _ => return Ok(None),
            }));
        }
        if prim == Prim::Char {
            let c = args
                .first()
                .map(|v| char_list(v, cx).first().copied().unwrap_or('\0'));
            return Ok(Some(match (lower.as_str(), c) {
                ("isdigit", Some(c)) => Value::Bool(
                    c.is_ascii_digit()
                        || (c.is_numeric() && c.is_alphanumeric() && !c.is_alphabetic()),
                ),
                ("isletter", Some(c)) => Value::Bool(c.is_alphabetic()),
                ("isletterordigit", Some(c)) => Value::Bool(c.is_alphanumeric()),
                ("iswhitespace", Some(c)) => Value::Bool(c.is_whitespace()),
                ("isupper", Some(c)) => Value::Bool(c.is_uppercase()),
                ("islower", Some(c)) => Value::Bool(c.is_lowercase()),
                ("ispunctuation", Some(c)) => Value::Bool(c.is_ascii_punctuation()),
                ("toupper", Some(c)) => Value::Char(num_traits::AsPrimitive::<u16>::as_(
                    c.to_uppercase().next().unwrap_or(c) as u32,
                )),
                ("tolower", Some(c)) => Value::Char(num_traits::AsPrimitive::<u16>::as_(
                    c.to_lowercase().next().unwrap_or(c) as u32,
                )),
                _ => return Ok(None),
            }));
        }
        if prim == Prim::DateTime {
            return Ok(Some(match (lower.as_str(), args.len()) {
                ("now", 0) => Value::DateTime(local_now()),
                ("utcnow", 0) => {
                    Value::DateTime(PsDateTime::new(local_now().ticks, DateTimeKind::Utc))
                }
                ("today", 0) => {
                    let now = local_now();
                    Value::DateTime(PsDateTime::new(
                        now.ticks - now.ticks.rem_euclid(numfmt::TICKS_PER_DAY),
                        DateTimeKind::Local,
                    ))
                }
                ("parse", 1) | ("parse", 2) => {
                    let text = cx.to_text(&arg(args, 0));
                    match parse_datetime_text(&text) {
                        Some(date) => Value::DateTime(date),
                        None => {
                            return Err(call_error(
                                name,
                                args.len(),
                                &format!("String '{text}' was not recognized as a valid DateTime."),
                            ));
                        }
                    }
                }
                ("daysinmonth", 2) => {
                    let year = num_traits::AsPrimitive::<i32>::as_(arg_long(args, 0, cx)?);
                    let month = num_traits::AsPrimitive::<u32>::as_(arg_long(args, 1, cx)?);
                    if !(1..=12).contains(&month) {
                        return Err(call_error(
                            name,
                            2,
                            "Year, Month, and Day parameters describe an un-representable DateTime.",
                        ));
                    }
                    Value::Int32(num_traits::AsPrimitive::<i32>::as_(numfmt::days_in_month(
                        year, month,
                    )))
                }
                ("isleapyear", 1) => {
                    Value::Bool(numfmt::is_leap_year(num_traits::AsPrimitive::<i32>::as_(
                        arg_long(args, 0, cx)?,
                    )))
                }
                _ => return Ok(None),
            }));
        }
        if prim == Prim::TimeSpan {
            let unit = |factor: f64, cx: &mut dyn CallContext| -> Result<Value, RuntimeError> {
                let amount = arg_double(args, 0, cx)?;
                Ok(Value::TimeSpan(PsTimeSpan::from_ticks(
                    num_traits::AsPrimitive::<i64>::as_((amount * factor).round()),
                )))
            };
            return Ok(Some(match (lower.as_str(), args.len()) {
                ("fromdays", 1) => unit(numfmt::TICKS_PER_DAY as f64, cx)?,
                ("fromhours", 1) => unit(3600.0 * TICKS_PER_SECOND as f64, cx)?,
                ("fromminutes", 1) => unit(60.0 * TICKS_PER_SECOND as f64, cx)?,
                ("fromseconds", 1) => unit(TICKS_PER_SECOND as f64, cx)?,
                ("frommilliseconds", 1) => unit(10_000.0, cx)?,
                ("fromticks", 1) => Value::TimeSpan(PsTimeSpan::from_ticks(arg_long(args, 0, cx)?)),
                ("parse", 1) => {
                    let text = cx.to_text(&arg(args, 0));
                    match parse_timespan_text(&text) {
                        Some(span) => Value::TimeSpan(span),
                        None => {
                            return Err(call_error(
                                name,
                                1,
                                &format!("String '{text}' was not recognized as a valid TimeSpan."),
                            ));
                        }
                    }
                }
                _ => return Ok(None),
            }));
        }
        if prim == Prim::Bool && lower == "parse" && args.len() == 1 {
            let text = cx.to_text(&arg(args, 0));
            return match text.trim().to_ascii_lowercase().as_str() {
                "true" => Ok(Some(Value::Bool(true))),
                "false" => Ok(Some(Value::Bool(false))),
                _ => Err(call_error(
                    name,
                    1,
                    &format!("String '{text}' was not recognized as a valid Boolean."),
                )),
            };
        }
        if prim.is_numeric() {
            match (lower.as_str(), args.len()) {
                ("parse", 1) | ("parse", 2) => {
                    let text = cx.to_text(&arg(args, 0));
                    let parsed = parse_number_text(&text);
                    return match parsed {
                        Some(_) => Ok(Some(cx.convert_to(&Value::from(text), prim.full_name())?)),
                        None => Err(call_error(
                            name,
                            args.len(),
                            &format!("The input string '{text}' was not in a correct format."),
                        )),
                    };
                }
                ("tryparse", 2) | ("tryparse", 3) => {
                    let text = cx.to_text(&arg(args, 0));
                    let target = args.last();
                    let converted = parse_number_text(&text)
                        .and_then(|_| cx.convert_to(&Value::from(text), prim.full_name()).ok());
                    return match (converted, target) {
                        (Some(value), Some(Value::Reference(reference))) => {
                            *reference.cell.write() = value;
                            Ok(Some(Value::Bool(true)))
                        }
                        (None, Some(Value::Reference(reference))) => {
                            *reference.cell.write() = cx
                                .convert_to(&Value::Int32(0), prim.full_name())
                                .unwrap_or(Value::Int32(0));
                            Ok(Some(Value::Bool(false)))
                        }
                        _ => Ok(Some(Value::Bool(false))),
                    };
                }
                ("isnan", 1) => {
                    return Ok(Some(Value::Bool(
                        float_of(&arg(args, 0)).is_some_and(f64::is_nan),
                    )));
                }
                ("isinfinity", 1) => {
                    return Ok(Some(Value::Bool(
                        float_of(&arg(args, 0)).is_some_and(f64::is_infinite),
                    )));
                }
                ("isnegative", 1) => {
                    return Ok(Some(Value::Bool(
                        float_of(&arg(args, 0)).is_some_and(|f| f < 0.0),
                    )));
                }
                _ => {}
            }
        }
        Ok(None)
    }
}

impl PsType for LangType {
    /// Returns the full name of the type.
    fn full_name(&self) -> &str {
        &self.name
    }

    /// Returns the kind of the type.
    fn kind(&self) -> TypeKind {
        self.kind
    }

    /// Returns the base type of the type.
    fn base_type(&self) -> Option<TypeRef> {
        let base = self.base?;
        let registry = self.types.as_ref()?;
        registry.resolve(base, &[], &[])
    }

    /// Returns the element type of the array type.
    fn element_type(&self) -> Option<TypeRef> {
        match &self.which {
            LangKind::Array { element, .. } => Some(element.clone()),
            _ => None,
        }
    }

    /// Returns whether the value is an instance of the type.
    fn is_instance(&self, value: &Value) -> bool {
        match &self.which {
            LangKind::Primitive(Prim::Object) => !value.is_null(),
            LangKind::PsObject => !value.is_null(),
            LangKind::ArrayBase => matches!(value, Value::Array(_)),
            LangKind::Array { element, .. } => match value {
                Value::Array(array) => match &array.element_type {
                    Some(actual) => actual.full_name() == element.full_name(),
                    None => element.full_name() == "System.Object",
                },
                _ => false,
            },
            LangKind::Exception => match value {
                Value::Instance(instance) => {
                    let mut current = Some(instance.ps_type());
                    while let Some(ty) = current {
                        if exception_is_a(ty.full_name(), &self.name) {
                            return true;
                        }
                        current = ty.base_type();
                    }
                    false
                }
                _ => false,
            },
            _ => {
                let target = fold_case(&self.name);
                match value {
                    Value::Instance(instance) => {
                        let mut current = Some(instance.ps_type());
                        while let Some(ty) = current {
                            if fold_case(ty.full_name()) == target {
                                return true;
                            }
                            current = ty.base_type();
                        }
                        false
                    }
                    other => other
                        .type_name()
                        .is_some_and(|name| fold_case(&name) == target),
                }
            }
        }
    }

    /// Creates an instance of the type with the arguments.
    fn construct(&self, args: &[Value], cx: &mut dyn CallContext) -> Result<Value, RuntimeError> {
        match &self.which {
            LangKind::Primitive(Prim::Str) => match args {
                [] => Ok(Value::from("")),
                [Value::Array(array)] => {
                    let chars: Vec<char> = array
                        .to_vec()
                        .iter()
                        .flat_map(|v| char_list(v, cx))
                        .collect();
                    Ok(s(chars_to_string(&chars)))
                }
                [c, count] => {
                    let ch = char_list(c, cx).first().copied().unwrap_or(' ');
                    let n = num_traits::AsPrimitive::<usize>::as_(arg_long(std::slice::from_ref(count), 0, cx)?.max(0));
                    Ok(s(std::iter::repeat_n(ch, n).collect()))
                }
                _ => Err(no_overload("new", args.len())),
            },
            LangKind::Primitive(Prim::Object) => Ok(Value::Object(Arc::new(
                crate::psobject::PsObject::wrap(Value::Null, vec!["System.Object".to_owned()]),
            ))),
            LangKind::Primitive(Prim::DateTime) => match args.len() {
                1 => match cx.convert_to(&arg(args, 0), "long") {
                    Ok(Value::Int64(ticks)) => Ok(Value::DateTime(PsDateTime::new(ticks, DateTimeKind::Unspecified))),
                    _ => Err(no_overload("new", 1)),
                },
                3..=7 => {
                    let mut parts = [0i64; 7];
                    for (index, slot) in parts.iter_mut().take(args.len()).enumerate() {
                        *slot = arg_long(args, index, cx)?;
                    }
                    let ticks = numfmt::ticks_from_civil(
                        num_traits::AsPrimitive::<i32>::as_(parts[0]),
                        num_traits::AsPrimitive::<u32>::as_(parts[1]),
                        num_traits::AsPrimitive::<u32>::as_(parts[2]),
                        num_traits::AsPrimitive::<u32>::as_(parts[3]),
                        num_traits::AsPrimitive::<u32>::as_(parts[4]),
                        num_traits::AsPrimitive::<u32>::as_(parts[5]),
                        num_traits::AsPrimitive::<u32>::as_(parts[6] * 10_000),
                    );
                    match ticks {
                        Some(ticks) => Ok(Value::DateTime(PsDateTime::new(ticks, DateTimeKind::Unspecified))),
                        None => Err(call_error(
                            "new",
                            args.len(),
                            "Year, Month, and Day parameters describe an un-representable DateTime.",
                        )),
                    }
                }
                _ => Err(no_overload("new", args.len())),
            },
            LangKind::Primitive(Prim::TimeSpan) => match args.len() {
                0 => Ok(Value::TimeSpan(PsTimeSpan::from_ticks(0))),
                1 => Ok(Value::TimeSpan(PsTimeSpan::from_ticks(arg_long(args, 0, cx)?))),
                3..=5 => {
                    let mut parts = [0i64; 5];
                    let offset = if args.len() == 3 { 1 } else { 0 };
                    for (index, slot) in parts
                        .iter_mut()
                        .skip(offset)
                        .take(args.len())
                        .enumerate()
                    {
                        *slot = arg_long(args, index, cx)?;
                    }
                    let ticks = parts[0] * numfmt::TICKS_PER_DAY
                        + parts[1] * 3600 * TICKS_PER_SECOND
                        + parts[2] * 60 * TICKS_PER_SECOND
                        + parts[3] * TICKS_PER_SECOND
                        + parts[4] * 10_000;
                    Ok(Value::TimeSpan(PsTimeSpan::from_ticks(ticks)))
                }
                _ => Err(no_overload("new", args.len())),
            },
            LangKind::Hashtable { ordered } => {
                let table = crate::value::PsHashtable::new(*ordered);
                if let Some(Value::Hashtable(source)) = args.first() {
                    for (key, value) in source.entries() {
                        table.insert(key, value);
                    }
                }
                Ok(Value::Hashtable(table))
            }
            LangKind::CustomObject => Ok(Value::Object(Arc::new(crate::psobject::PsObject::custom()))),
            LangKind::PsObject => match args.first() {
                Some(value) => cx.convert_to(value, "System.Management.Automation.PSObject"),
                None => Ok(Value::Object(Arc::new(crate::psobject::PsObject::custom()))),
            },
            LangKind::Array { element, .. } => {
                let count = num_traits::AsPrimitive::<usize>::as_(arg_long(args, 0, cx)?.max(0));
                let default = match element.full_name() {
                    "System.String" => Value::Null,
                    other => match prim_of(other) {
                        Some(prim) if prim.is_numeric() => {
                            cx.convert_to(&Value::Int32(0), other).unwrap_or(Value::Null)
                        }
                        Some(Prim::Bool) => Value::Bool(false),
                        _ => Value::Null,
                    },
                };
                Ok(Value::Array(PsArray::typed(vec![default; count], element.clone())))
            }
            LangKind::Exception => {
                let message = match args.first() {
                    Some(value) => cx.to_text(value),
                    None => format!("Exception of type '{}' was thrown.", self.name),
                };
                let error = RuntimeError::new(self.name.clone(), message);
                Ok(crate::errors::exception_value(&error))
            }
            LangKind::Primitive(Prim::Decimal)
            | LangKind::Primitive(Prim::Double)
            | LangKind::Primitive(Prim::Int32)
            | LangKind::Primitive(Prim::Int64)
                if args.is_empty() =>
            {
                cx.convert_to(&Value::Int32(0), &self.name)
            }
            LangKind::Primitive(prim) if prim.is_numeric() && args.len() == 1 => {
                cx.convert_to(&arg(args, 0), &self.name)
            }
            _ => Err(RuntimeError::new(
                "System.Management.Automation.MethodException",
                format!(
                    "A constructor was not found. Cannot find an appropriate constructor for type {}.",
                    self.name
                ),
            )
            .with_id("CannotFindAppropriateCtor")),
        }
    }

    /// Returns the value of the static member.
    fn get_static(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match &self.which {
            LangKind::Primitive(Prim::Str) if lower == "empty" => Ok(Some(Value::from(""))),
            LangKind::Primitive(prim) => Ok(numeric_limits(*prim, name)),
            LangKind::EnumType(values) => {
                for (entry, number) in *values {
                    if entry.eq_ignore_ascii_case(name) {
                        let enum_type = cx
                            .types()
                            .resolve(&self.name, &[], &[])
                            .ok_or_else(|| RuntimeError::dotnet_unavailable(&self.name))?;
                        return Ok(Some(Value::Enum(EnumValue {
                            enum_type,
                            value: *number,
                        })));
                    }
                }
                Ok(None)
            }
            LangKind::Array { .. } | LangKind::ArrayBase if lower == "empty" => {
                Ok(Some(Value::array(Vec::new())))
            }
            _ => Ok(None),
        }
    }

    /// Invokes the static method.
    fn invoke_static(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match &self.which {
            LangKind::Primitive(prim) => self.static_prim(*prim, name, args, cx),
            LangKind::ScriptBlock if lower == "create" && args.len() == 1 => {
                let text = cx.to_text(&arg(args, 0));
                Ok(Some(cx.convert_to(&Value::from(text), "scriptblock")?))
            }
            LangKind::ArrayBase | LangKind::Array { .. } => match (lower.as_str(), args.len()) {
                ("indexof", 2) => {
                    if let Value::Array(array) = &arg(args, 0) {
                        for (index, item) in array.to_vec().iter().enumerate() {
                            if cx.equals(item, &arg(args, 1), false) {
                                return Ok(Some(Value::Int32(
                                    num_traits::AsPrimitive::<i32>::as_(index),
                                )));
                            }
                        }
                    }
                    Ok(Some(Value::Int32(-1)))
                }
                ("reverse", 1) => {
                    if let Value::Array(array) = &arg(args, 0) {
                        array.items.write().reverse();
                    }
                    Ok(Some(Value::AutomationNull))
                }
                ("sort", 1) => {
                    if let Value::Array(array) = &arg(args, 0) {
                        let mut items = array.to_vec();
                        let mut failure: Option<RuntimeError> = None;
                        items.sort_by(|a, b| match cx.compare(a, b, false) {
                            Ok(order) => order,
                            Err(error) => {
                                failure.get_or_insert(error);
                                Ordering::Equal
                            }
                        });
                        if let Some(error) = failure {
                            return Err(error);
                        }
                        *array.items.write() = items;
                    }
                    Ok(Some(Value::AutomationNull))
                }
                _ => Ok(None),
            },
            LangKind::Exception if lower == "new" => Ok(Some(self.construct(args, cx)?)),
            _ => Ok(None),
        }
    }

    /// Returns the value of the property of the instance.
    fn get_instance_property(
        &self,
        target: &Value,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match (&self.which, target) {
            (LangKind::Primitive(Prim::Str), Value::String(text)) => Ok(match lower.as_str() {
                "length" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    text.chars().count(),
                ))),
                _ => None,
            }),
            (LangKind::Primitive(Prim::DateTime), Value::DateTime(date)) => {
                Ok(date_part(*date, &lower, cx))
            }
            (LangKind::Primitive(Prim::TimeSpan), Value::TimeSpan(span)) => {
                Ok(span_part(*span, &lower))
            }
            (LangKind::Primitive(Prim::Char), Value::Char(_)) => Ok(None),
            (LangKind::Primitive(Prim::Switch), Value::Switch(flag)) => Ok(match lower.as_str() {
                "ispresent" => Some(Value::Bool(*flag)),
                _ => None,
            }),
            (LangKind::Array { .. } | LangKind::ArrayBase, Value::Array(array)) => {
                Ok(match lower.as_str() {
                    "length" | "count" | "longlength" => Some(Value::Int32(
                        num_traits::AsPrimitive::<i32>::as_(array.len()),
                    )),
                    "rank" => Some(Value::Int32(1)),
                    "isfixedsize" => Some(Value::Bool(true)),
                    "isreadonly" => Some(Value::Bool(false)),
                    "issynchronized" => Some(Value::Bool(false)),
                    "syncroot" => Some(target.clone()),
                    _ => None,
                })
            }
            (LangKind::Hashtable { .. }, Value::Hashtable(table)) => Ok(match lower.as_str() {
                "count" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    table.len(),
                ))),
                "keys" => Some(Value::array(
                    table.entries().into_iter().map(|(k, _)| k).collect(),
                )),
                "values" => Some(Value::array(
                    table.entries().into_iter().map(|(_, v)| v).collect(),
                )),
                "isreadonly" | "isfixedsize" | "issynchronized" => Some(Value::Bool(false)),
                "syncroot" => Some(target.clone()),
                _ => None,
            }),
            (LangKind::Reference, Value::Reference(reference)) => Ok(match lower.as_str() {
                "value" => Some(reference.cell.read().clone()),
                _ => None,
            }),
            (LangKind::ScriptBlock, Value::ScriptBlock(block)) => Ok(match lower.as_str() {
                "file" => Some(match &block.file {
                    Some(file) => Value::from(file.to_string_lossy().into_owned()),
                    None => Value::Null,
                }),
                "isfilter" => Some(Value::Bool(block.is_filter)),
                _ => None,
            }),
            _ => Ok(None),
        }
    }

    /// Sets the value of the property of the instance.
    fn set_instance_property(
        &self,
        target: &Value,
        name: &str,
        value: Value,
        _cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        match (&self.which, target) {
            (LangKind::Reference, Value::Reference(reference))
                if name.eq_ignore_ascii_case("value") =>
            {
                *reference.cell.write() = value;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Invokes the method of the instance.
    fn invoke_instance_method(
        &self,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match (&self.which, target) {
            (LangKind::Primitive(Prim::Str), Value::String(text)) => {
                string_method(text, name, args, cx)
            }
            (LangKind::Primitive(Prim::DateTime), Value::DateTime(date)) => {
                date_method(*date, name, args, cx)
            }
            (LangKind::Primitive(Prim::TimeSpan), Value::TimeSpan(span)) => {
                span_method(*span, name, args, cx)
            }
            (LangKind::Primitive(Prim::Bool), Value::Bool(flag)) => Ok(match lower.as_str() {
                "tostring" => Some(Value::from(if *flag { "True" } else { "False" })),
                "equals" if args.len() == 1 => Some(Value::Bool(
                    matches!(&arg(args, 0), Value::Bool(other) if other == flag),
                )),
                _ => None,
            }),
            (LangKind::Primitive(Prim::Switch), Value::Switch(flag)) => Ok(match lower.as_str() {
                "tobool" => Some(Value::Bool(*flag)),
                "tostring" => Some(Value::from(if *flag { "True" } else { "False" })),
                _ => None,
            }),
            (LangKind::Primitive(Prim::Char), Value::Char(c)) => Ok(match lower.as_str() {
                "tostring" => Some(s(cx.to_text(target))),
                "equals" if args.len() == 1 => Some(Value::Bool(
                    matches!(&arg(args, 0), Value::Char(other) if other == c),
                )),
                "compareto" if args.len() == 1 => match &arg(args, 0) {
                    Value::Char(other) => Some(Value::Int32(match c.cmp(other) {
                        Ordering::Less => -1,
                        Ordering::Equal => 0,
                        Ordering::Greater => 1,
                    })),
                    _ => None,
                },
                _ => None,
            }),
            (LangKind::Primitive(prim), number) if prim.is_numeric() => {
                match (lower.as_str(), args.len()) {
                    ("tostring", 0) => Ok(Some(s(cx.to_text(number)))),
                    ("tostring", 1) | ("tostring", 2) => {
                        let format = arg_text(args, 0, cx)?;
                        match number_to_string(number, &format) {
                            Ok(text) => Ok(Some(s(text))),
                            Err(error) => Err(call_error(name, args.len(), &error.message)),
                        }
                    }
                    ("equals", 1) => Ok(Some(Value::Bool(cx.equals(number, &arg(args, 0), false)))),
                    ("compareto", 1) => match compare_values(number, &arg(args, 0)) {
                        Some(order) => Ok(Some(Value::Int32(match order {
                            Ordering::Less => -1,
                            Ordering::Equal => 0,
                            Ordering::Greater => 1,
                        }))),
                        None => Err(call_error(name, 1, "Object must be of the same type.")),
                    },
                    ("gethashcode", 0) => Ok(Some(Value::Int32(
                        num_traits::AsPrimitive::<i32>::as_(int_of(number).unwrap_or(0)),
                    ))),
                    _ => Ok(None),
                }
            }
            (LangKind::Array { .. } | LangKind::ArrayBase, Value::Array(array)) => {
                match (lower.as_str(), args.len()) {
                    ("getvalue", 1) => {
                        let index = arg_long(args, 0, cx)?;
                        let items = array.items.read();
                        match usize::try_from(index).ok().and_then(|i| items.get(i)) {
                            Some(item) => Ok(Some(item.clone())),
                            None => Err(call_error(
                                name,
                                1,
                                "Index was outside the bounds of the array.",
                            )),
                        }
                    }
                    ("setvalue", 2) => {
                        let index = arg_long(args, 1, cx)?;
                        let mut items = array.items.write();
                        match usize::try_from(index).ok().filter(|i| *i < items.len()) {
                            Some(i) => {
                                if let Some(slot) = items.get_mut(i) {
                                    *slot = arg(args, 0);
                                }
                                Ok(Some(Value::AutomationNull))
                            }
                            None => Err(call_error(
                                name,
                                2,
                                "Index was outside the bounds of the array.",
                            )),
                        }
                    }
                    ("clone", 0) => Ok(Some(Value::Array(PsArray {
                        items: Arc::new(parking_lot::RwLock::new(array.to_vec())),
                        element_type: array.element_type.clone(),
                    }))),
                    ("contains", 1) => {
                        for item in array.to_vec() {
                            if cx.equals(&item, &arg(args, 0), false) {
                                return Ok(Some(Value::Bool(true)));
                            }
                        }
                        Ok(Some(Value::Bool(false)))
                    }
                    ("indexof", 1) => {
                        for (index, item) in array.to_vec().iter().enumerate() {
                            if cx.equals(item, &arg(args, 0), false) {
                                return Ok(Some(Value::Int32(
                                    num_traits::AsPrimitive::<i32>::as_(index),
                                )));
                            }
                        }
                        Ok(Some(Value::Int32(-1)))
                    }
                    ("getlength", 1) => Ok(Some(Value::Int32(
                        num_traits::AsPrimitive::<i32>::as_(array.len()),
                    ))),
                    ("getenumerator", 0) => Ok(Some(target.clone())),
                    ("add", 1) | ("remove", 1) | ("insert", 2) | ("removeat", 1) | ("clear", 0) => {
                        Err(call_error(
                            name,
                            args.len(),
                            "Collection was of a fixed size.",
                        ))
                    }
                    _ => Ok(None),
                }
            }
            (LangKind::Hashtable { .. }, Value::Hashtable(table)) => {
                match (lower.as_str(), args.len()) {
                    ("containskey", 1) | ("contains", 1) => {
                        Ok(Some(Value::Bool(table.contains_key(&arg(args, 0)))))
                    }
                    ("containsvalue", 1) => {
                        for (_, value) in table.entries() {
                            if cx.equals(&value, &arg(args, 0), false) {
                                return Ok(Some(Value::Bool(true)));
                            }
                        }
                        Ok(Some(Value::Bool(false)))
                    }
                    ("add", 2) => {
                        if arg(args, 0).is_null() {
                            return Err(call_error(
                                name,
                                2,
                                "Key cannot be null. (Parameter 'key')",
                            ));
                        }
                        if table.contains_key(&arg(args, 0)) {
                            let key = cx.to_text(&arg(args, 0));
                            return Err(call_error(
                                name,
                                2,
                                &format!(
                                    "Item has already been added. Key in dictionary: '{key}'  Key being added: '{key}'"
                                ),
                            ));
                        }
                        table.insert(arg(args, 0), arg(args, 1));
                        Ok(Some(Value::AutomationNull))
                    }
                    ("remove", 1) => {
                        table.remove(&arg(args, 0));
                        Ok(Some(Value::AutomationNull))
                    }
                    ("clear", 0) => {
                        table.data.write().entries.clear();
                        Ok(Some(Value::AutomationNull))
                    }
                    ("clone", 0) => {
                        let copy = crate::value::PsHashtable::new(table.is_ordered());
                        for (key, value) in table.entries() {
                            copy.insert(key, value);
                        }
                        Ok(Some(Value::Hashtable(copy)))
                    }
                    ("getenumerator", 0) => {
                        let entries: Vec<Value> = table
                            .entries()
                            .into_iter()
                            .map(|(key, value)| {
                                let entry = crate::psobject::PsObject::custom();
                                entry.insert_type_name("System.Collections.DictionaryEntry");
                                entry.set_note("Key", key);
                                entry.set_note("Value", value);
                                entry.set_note("Name", Value::Null);
                                Value::Object(Arc::new(entry))
                            })
                            .collect();
                        Ok(Some(Value::array(entries)))
                    }
                    _ => Ok(None),
                }
            }
            (LangKind::ScriptBlock, Value::ScriptBlock(block)) => match lower.as_str() {
                "invoke" => {
                    let output = cx.invoke_script_block(block, None, None, args.to_vec())?;
                    Ok(Some(Value::array(output)))
                }
                "invokereturnasis" => {
                    let output = cx.invoke_script_block(block, None, None, args.to_vec())?;
                    Ok(Some(match output.len() {
                        0 => Value::AutomationNull,
                        1 => output.into_iter().next().unwrap_or(Value::Null),
                        _ => Value::array(output),
                    }))
                }
                "tostring" => Ok(Some(s(cx.to_text(target)))),
                "getnewclosure" => {
                    let mut closure = (**block).clone();
                    closure.captured = Some(Arc::new(cx.local_variables()));
                    Ok(Some(Value::ScriptBlock(Arc::new(closure))))
                }
                _ => Ok(None),
            },
            (LangKind::Type, Value::Type(ty)) => Ok(match lower.as_str() {
                "tostring" => Some(s(ty.full_name().to_owned())),
                "isinstanceoftype" if args.len() == 1 => {
                    Some(Value::Bool(ty.is_instance(&arg(args, 0))))
                }
                "isassignablefrom" if args.len() == 1 => match &arg(args, 0) {
                    Value::Type(other) => {
                        let mut current = Some(other.clone());
                        let mut found = false;
                        while let Some(candidate) = current {
                            if candidate.full_name().eq_ignore_ascii_case(ty.full_name()) {
                                found = true;
                                break;
                            }
                            current = candidate.base_type();
                        }
                        Some(Value::Bool(found))
                    }
                    _ => Some(Value::Bool(false)),
                },
                "getelementtype" => ty.element_type().map(Value::Type),
                "getenumnames" => ty.enum_values().map(|values| {
                    Value::array(values.into_iter().map(|(n, _)| Value::from(n)).collect())
                }),
                _ => None,
            }),
            _ => Ok(None),
        }
    }

    /// Returns the static members of the type.
    fn static_members(&self) -> Vec<MemberInfo> {
        match &self.which {
            LangKind::Primitive(Prim::Str) => vec![
                MemberInfo::method("Join", "string Join(string separator, string[] value)")
                    .into_static(),
                MemberInfo::method("IsNullOrEmpty", "bool IsNullOrEmpty(string value)")
                    .into_static(),
                MemberInfo::method(
                    "IsNullOrWhiteSpace",
                    "bool IsNullOrWhiteSpace(string value)",
                )
                .into_static(),
                MemberInfo::method("Format", "string Format(string format, Object[] args)")
                    .into_static(),
                MemberInfo::method("Concat", "string Concat(Object[] args)").into_static(),
                MemberInfo::property("Empty", "static string Empty {get;}").into_static(),
            ],
            LangKind::Primitive(prim) if prim.is_numeric() => vec![
                MemberInfo::method("Parse", "static Parse(string s)").into_static(),
                MemberInfo::method("TryParse", "static bool TryParse(string s, [ref] result)")
                    .into_static(),
                MemberInfo::property("MaxValue", "static MaxValue {get;}").into_static(),
                MemberInfo::property("MinValue", "static MinValue {get;}").into_static(),
            ],
            _ => Vec::new(),
        }
    }

    /// Returns the instance members of the type.
    fn instance_members(&self) -> Vec<MemberInfo> {
        match &self.which {
            LangKind::Primitive(Prim::Str) => vec![
                MemberInfo::property("Length", "int Length {get;}"),
                MemberInfo::method("Contains", "bool Contains(string value)"),
                MemberInfo::method("EndsWith", "bool EndsWith(string value)"),
                MemberInfo::method("IndexOf", "int IndexOf(string value)"),
                MemberInfo::method("Insert", "string Insert(int startIndex, string value)"),
                MemberInfo::method("PadLeft", "string PadLeft(int totalWidth)"),
                MemberInfo::method("PadRight", "string PadRight(int totalWidth)"),
                MemberInfo::method("Remove", "string Remove(int startIndex)"),
                MemberInfo::method(
                    "Replace",
                    "string Replace(string oldValue, string newValue)",
                ),
                MemberInfo::method("Split", "string[] Split(char separator)"),
                MemberInfo::method("StartsWith", "bool StartsWith(string value)"),
                MemberInfo::method("Substring", "string Substring(int startIndex)"),
                MemberInfo::method("ToCharArray", "char[] ToCharArray()"),
                MemberInfo::method("ToLower", "string ToLower()"),
                MemberInfo::method("ToString", "string ToString()"),
                MemberInfo::method("ToUpper", "string ToUpper()"),
                MemberInfo::method("Trim", "string Trim()"),
                MemberInfo::method("TrimEnd", "string TrimEnd()"),
                MemberInfo::method("TrimStart", "string TrimStart()"),
            ],
            LangKind::Primitive(Prim::DateTime) => vec![
                MemberInfo::property("Date", "datetime Date {get;}"),
                MemberInfo::property("Day", "int Day {get;}"),
                MemberInfo::property("DayOfWeek", "System.DayOfWeek DayOfWeek {get;}"),
                MemberInfo::property("Hour", "int Hour {get;}"),
                MemberInfo::property("Month", "int Month {get;}"),
                MemberInfo::property("Year", "int Year {get;}"),
                MemberInfo::method("AddDays", "datetime AddDays(double value)"),
                MemberInfo::method("ToString", "string ToString(string format)"),
            ],
            LangKind::Primitive(Prim::TimeSpan) => vec![
                MemberInfo::property("Days", "int Days {get;}"),
                MemberInfo::property("Hours", "int Hours {get;}"),
                MemberInfo::property("TotalSeconds", "double TotalSeconds {get;}"),
                MemberInfo::method("ToString", "string ToString(string format)"),
            ],
            LangKind::Array { .. } | LangKind::ArrayBase => vec![
                MemberInfo::property("Length", "int Length {get;}"),
                MemberInfo::property("Count", "int Count {get;}"),
                MemberInfo::method("Clone", "System.Object Clone()"),
                MemberInfo::method("GetValue", "System.Object GetValue(int index)"),
                MemberInfo::method("SetValue", "void SetValue(System.Object value, int index)"),
            ],
            LangKind::Hashtable { .. } => vec![
                MemberInfo::property("Count", "int Count {get;}"),
                MemberInfo::property("Keys", "System.Collections.ICollection Keys {get;}"),
                MemberInfo::property("Values", "System.Collections.ICollection Values {get;}"),
                MemberInfo::method("Add", "void Add(System.Object key, System.Object value)"),
                MemberInfo::method("Clear", "void Clear()"),
                MemberInfo::method("Clone", "System.Object Clone()"),
                MemberInfo::method("ContainsKey", "bool ContainsKey(System.Object key)"),
                MemberInfo::method("ContainsValue", "bool ContainsValue(System.Object value)"),
                MemberInfo::method("Remove", "void Remove(System.Object key)"),
            ],
            _ => Vec::new(),
        }
    }

    /// Returns the names and values of the enumeration.
    fn enum_values(&self) -> Option<Vec<(String, i128)>> {
        match &self.which {
            LangKind::EnumType(values) => {
                Some(values.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect())
            }
            _ => None,
        }
    }

    /// Returns whether the enumeration is a set of flags.
    fn is_flags(&self) -> bool {
        self.flags
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
