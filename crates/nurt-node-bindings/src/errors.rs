// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/errors.rs
// Responsibility:   Node.js error codes (ERR_*) and constructors of the errors that bindings throw.
// Dependencies:     nurt_js
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors with Node.js codes.
//!
//! A binding fails with a [`Thrown`]. The functions of this module build the
//! errors with the `code` and the message text that Node's `lib/internal/errors`
//! produces, so that scripts that compare `err.code` or the message behave as
//! they do in Node.
//!
//! The [`codes`] module lists the codes that the bindings of the crate use.
//! A binding that needs another code calls [`node_error`] with the code and
//! the text.

use nurt_js::{ErrorKind, ErrorSpec, Scope, ScopeExt, Thrown, Value, ValueKind};

/// The `ERR_*` codes that the bindings use.
pub mod codes {
    /// An argument has the wrong type.
    pub const ERR_INVALID_ARG_TYPE: &str = "ERR_INVALID_ARG_TYPE";
    /// An argument has an invalid value.
    pub const ERR_INVALID_ARG_VALUE: &str = "ERR_INVALID_ARG_VALUE";
    /// A number is outside of the permitted range.
    pub const ERR_OUT_OF_RANGE: &str = "ERR_OUT_OF_RANGE";
    /// A required argument is missing.
    pub const ERR_MISSING_ARGS: &str = "ERR_MISSING_ARGS";
    /// A method is not implemented.
    pub const ERR_METHOD_NOT_IMPLEMENTED: &str = "ERR_METHOD_NOT_IMPLEMENTED";
    /// A feature does not exist on the platform.
    pub const ERR_FEATURE_UNAVAILABLE_ON_PLATFORM: &str = "ERR_FEATURE_UNAVAILABLE_ON_PLATFORM";
    /// A method was called on an object of another type.
    pub const ERR_INVALID_THIS: &str = "ERR_INVALID_THIS";
    /// An operation is not valid in the current state.
    pub const ERR_INVALID_STATE: &str = "ERR_INVALID_STATE";
    /// A signal name is unknown.
    pub const ERR_UNKNOWN_SIGNAL: &str = "ERR_UNKNOWN_SIGNAL";
    /// An internal binding does not exist.
    pub const ERR_INVALID_MODULE: &str = "ERR_INVALID_MODULE";
    /// A promise was rejected and nothing handled the rejection.
    pub const ERR_UNHANDLED_REJECTION: &str = "ERR_UNHANDLED_REJECTION";
    /// An error event had no listener.
    pub const ERR_UNHANDLED_ERROR: &str = "ERR_UNHANDLED_ERROR";
    /// A callback is invoked in a context in which it is not allowed.
    pub const ERR_ASYNC_CALLBACK: &str = "ERR_ASYNC_CALLBACK";
    /// A buffer access is outside of the buffer.
    pub const ERR_BUFFER_OUT_OF_BOUNDS: &str = "ERR_BUFFER_OUT_OF_BOUNDS";
    /// A directory change or similar operation is not supported in a worker.
    pub const ERR_WORKER_UNSUPPORTED_OPERATION: &str = "ERR_WORKER_UNSUPPORTED_OPERATION";
    /// The process object rejected an assignment.
    pub const ERR_INVALID_PROCESS_STATE: &str = "ERR_INVALID_PROCESS_STATE";
    /// A native module cannot be loaded.
    pub const ERR_DLOPEN_FAILED: &str = "ERR_DLOPEN_FAILED";
    /// A data size exceeds the limit.
    pub const ERR_STRING_TOO_LONG: &str = "ERR_STRING_TOO_LONG";
}

/// Failure that throws an error of the given class with a `code`.
pub fn node_error(kind: ErrorKind, code: &str, message: impl Into<String>) -> Thrown {
    Thrown::Error(ErrorSpec::new(kind, message).with_code(code))
}

/// Short description of a value for the `Received ...` part of a message, in
/// the manner of Node: `undefined`, `null`, `function f`, `an instance of X`,
/// `type string ('abc')`.
pub fn describe_received(scope: &mut dyn Scope, value: Value) -> String {
    match scope.kind(value) {
        ValueKind::Undefined => "undefined".to_owned(),
        ValueKind::Null => "null".to_owned(),
        ValueKind::Boolean => {
            let flag = scope.as_bool(value).unwrap_or(false);
            format!("type boolean ({flag})")
        }
        ValueKind::Number => {
            let number = scope.as_number(value).unwrap_or(f64::NAN);
            format!("type number ({})", format_number(number))
        }
        ValueKind::String => {
            let text = scope.as_string(value).unwrap_or_default();
            let shown = truncate_chars(&text, 25);
            format!("type string ('{shown}')")
        }
        ValueKind::Symbol => {
            let description = scope
                .symbol_description(value)
                .flatten()
                .unwrap_or_default();
            format!("type symbol (Symbol({description}))")
        }
        ValueKind::BigInt => {
            let digits = scope.to_rust_string(value).unwrap_or_default();
            format!("type bigint ({digits}n)")
        }
        ValueKind::Function => match constructor_or_function_name(scope, value) {
            Some(name) if !name.is_empty() => format!("function {name}"),
            _ => "function".to_owned(),
        },
        ValueKind::External | ValueKind::Object => {
            match constructor_or_function_name(scope, value) {
                Some(name) if !name.is_empty() => format!("an instance of {name}"),
                _ => "an object".to_owned(),
            }
        }
    }
}

/// Formats the number as text.
fn format_number(number: f64) -> String {
    if number.is_nan() {
        "NaN".to_owned()
    } else if number.is_infinite() {
        if number > 0.0 {
            "Infinity".to_owned()
        } else {
            "-Infinity".to_owned()
        }
    } else if number.partial_cmp(&number.trunc()) == Some(std::cmp::Ordering::Equal)
        && number.abs() < 1e15
    {
        format!("{number:.0}")
    } else {
        format!("{number}")
    }
}

/// Truncates the text to the given number of characters.
fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let kept: String = text.chars().take(limit).collect();
    format!("{kept}...")
}

/// Returns the name of the constructor or the function of the given value when it exists.
fn constructor_or_function_name(scope: &mut dyn Scope, value: Value) -> Option<String> {
    let source = if scope.kind(value) == ValueKind::Function {
        value
    } else {
        scope.get_named(value, "constructor").ok()?
    };
    let name = scope.get_named(source, "name").ok()?;
    scope.as_string(name)
}

/// `TypeError [ERR_INVALID_ARG_TYPE]`: `The "name" argument must be of type
/// string. Received <value>`.
///
/// `expected` lists the accepted types: a name that starts with a lower case
/// letter is a primitive type (`string`, `number`, `function`, `object`), a
/// name that starts with an upper case letter is a class (`Buffer`).
pub fn invalid_arg_type(
    scope: &mut dyn Scope,
    name: &str,
    expected: &[&str],
    value: Value,
) -> Thrown {
    let received = describe_received(scope, value);
    invalid_arg_type_text(name, expected, &received)
}

/// Variant of [`invalid_arg_type`] with the `Received` text given by the
/// caller.
pub fn invalid_arg_type_text(name: &str, expected: &[&str], received: &str) -> Thrown {
    let subject = if name.ends_with(" argument") {
        format!("The {name}")
    } else if name.contains('.') {
        format!("The \"{name}\" property")
    } else {
        format!("The \"{name}\" argument")
    };
    let phrase = expected_phrase(expected);
    node_error(
        ErrorKind::TypeError,
        codes::ERR_INVALID_ARG_TYPE,
        format!("{subject} must be {phrase}. Received {received}"),
    )
}

/// The `of type string or number or an instance of Buffer` part of a message.
fn expected_phrase(expected: &[&str]) -> String {
    let is_class = |name: &&str| name.chars().next().is_some_and(char::is_uppercase);
    let primitives: Vec<&str> = expected
        .iter()
        .copied()
        .filter(|name| !is_class(name))
        .collect();
    let classes: Vec<&str> = expected
        .iter()
        .copied()
        .filter(|name| is_class(name))
        .collect();
    let mut phrase = String::new();
    if !primitives.is_empty() {
        phrase.push_str("of type ");
        phrase.push_str(&primitives.join(" or "));
    }
    if !classes.is_empty() {
        if !phrase.is_empty() {
            phrase.push_str(" or ");
        }
        phrase.push_str("an instance of ");
        phrase.push_str(&classes.join(" or "));
    }
    phrase
}

/// `TypeError [ERR_INVALID_ARG_VALUE]`: `The argument 'name' <reason>.
/// Received <value>`; the default reason is `is invalid`.
pub fn invalid_arg_value(name: &str, reason: Option<&str>, received: &str) -> Thrown {
    let reason = reason.unwrap_or("is invalid");
    node_error(
        ErrorKind::TypeError,
        codes::ERR_INVALID_ARG_VALUE,
        format!("The argument '{name}' {reason}. Received {received}"),
    )
}

/// `RangeError [ERR_OUT_OF_RANGE]`: `The value of "name" is out of range. It
/// must be <range>. Received <value>`.
pub fn out_of_range(name: &str, range: &str, received: &str) -> Thrown {
    node_error(
        ErrorKind::RangeError,
        codes::ERR_OUT_OF_RANGE,
        format!("The value of \"{name}\" is out of range. It must be {range}. Received {received}"),
    )
}

/// `TypeError [ERR_MISSING_ARGS]`: `The "a" and "b" arguments must be
/// specified`.
pub fn missing_args(names: &[&str]) -> Thrown {
    let quoted: Vec<String> = names.iter().map(|name| format!("\"{name}\"")).collect();
    let text = match quoted.as_slice() {
        [] => "Missing arguments".to_owned(),
        [one] => format!("The {one} argument must be specified"),
        [first, second] => format!("The {first} and {second} arguments must be specified"),
        [rest @ .., last] => {
            format!(
                "The {}, and {last} arguments must be specified",
                rest.join(", ")
            )
        }
    };
    node_error(ErrorKind::TypeError, codes::ERR_MISSING_ARGS, text)
}

/// `Error [ERR_METHOD_NOT_IMPLEMENTED]`: `The <method> method is not
/// implemented`.
pub fn method_not_implemented(method: &str) -> Thrown {
    node_error(
        ErrorKind::Error,
        codes::ERR_METHOD_NOT_IMPLEMENTED,
        format!("The {method} method is not implemented"),
    )
}

/// `TypeError [ERR_FEATURE_UNAVAILABLE_ON_PLATFORM]`: `The feature <name> is
/// unavailable on the current platform, which is being used to run Node.js`.
pub fn feature_unavailable_on_platform(feature: &str) -> Thrown {
    node_error(
        ErrorKind::TypeError,
        codes::ERR_FEATURE_UNAVAILABLE_ON_PLATFORM,
        format!(
            "The feature {feature} is unavailable on the current platform, which is being used to run Node.js"
        ),
    )
}

/// `TypeError [ERR_INVALID_THIS]`: `Value of "this" must be of type <type>`.
pub fn invalid_this(expected: &str) -> Thrown {
    node_error(
        ErrorKind::TypeError,
        codes::ERR_INVALID_THIS,
        format!("Value of \"this\" must be of type {expected}"),
    )
}

/// `Error [ERR_INVALID_STATE]`: `Invalid state: <reason>`.
pub fn invalid_state(reason: &str) -> Thrown {
    node_error(
        ErrorKind::Error,
        codes::ERR_INVALID_STATE,
        format!("Invalid state: {reason}"),
    )
}

/// `TypeError [ERR_UNKNOWN_SIGNAL]`: `Unknown signal: <name>`.
pub fn unknown_signal(name: &str) -> Thrown {
    node_error(
        ErrorKind::TypeError,
        codes::ERR_UNKNOWN_SIGNAL,
        format!("Unknown signal: {name}"),
    )
}

/// `Error [ERR_INVALID_MODULE]`: `No such binding: <name>`, the error of
/// `internalBinding` for a name that is not registered.
pub fn no_such_binding(name: &str) -> Thrown {
    node_error(
        ErrorKind::Error,
        codes::ERR_INVALID_MODULE,
        format!("No such binding: {name}"),
    )
}

/// Error that Node throws for the rejection that nothing handled and whose
/// reason is not an error object, the `unhandledRejection` mode `throw`.
pub fn unhandled_rejection(reason_text: &str) -> ErrorSpec {
    ErrorSpec::error(format!(
        "This error originated either by throwing inside of an async function without a catch block, or by rejecting a promise which was not handled with .catch(). The promise rejected with the reason \"{reason_text}\"."
    ))
    .with_code(codes::ERR_UNHANDLED_REJECTION)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
