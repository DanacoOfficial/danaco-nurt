// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/error.rs
// Responsibility:   Error and exception types of the engine facade.
// Dependencies:     thiserror, crate::value
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Error and exception types of the engine facade.
//!
//! Inside a scope, a failure is a [`Thrown`]: either a JavaScript value that is
//! in flight, a description from which the engine builds an error object, or an
//! uncatchable termination. Outside a scope, [`EngineError`] describes the same
//! failures with detached data that does not refer to a frame.

use crate::value::{PlainValue, Value};

/// Result of an operation that can throw a JavaScript exception.
pub type JsResult<T> = Result<T, Thrown>;

/// Class of a built-in error constructor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// `Error`.
    Error,
    /// `TypeError`.
    TypeError,
    /// `RangeError`.
    RangeError,
    /// `SyntaxError`.
    SyntaxError,
    /// `ReferenceError`.
    ReferenceError,
    /// `EvalError`.
    EvalError,
    /// `URIError`.
    UriError,
}

impl ErrorKind {
    /// Name of the constructor, for example `"TypeError"`.
    pub const fn name(self) -> &'static str {
        match self {
            ErrorKind::Error => "Error",
            ErrorKind::TypeError => "TypeError",
            ErrorKind::RangeError => "RangeError",
            ErrorKind::SyntaxError => "SyntaxError",
            ErrorKind::ReferenceError => "ReferenceError",
            ErrorKind::EvalError => "EvalError",
            ErrorKind::UriError => "URIError",
        }
    }
}

/// Description of an error object that the engine builds when the error is
/// thrown or created with [`Scope::new_error`](crate::Scope::new_error).
///
/// The engine creates the object with the constructor of `kind`, so that the
/// object has the `stack` property of the throwing frame, then sets `code`
/// (when present) and every entry of `properties` as an own enumerable data
/// property, in the given order.
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorSpec {
    /// Constructor of the error object.
    pub kind: ErrorKind,
    /// Text of the `message` property.
    pub message: String,
    /// Value of the `code` property, for example `"ERR_INVALID_ARG_TYPE"` or
    /// `"ENOENT"`.
    pub code: Option<String>,
    /// Further own properties, such as `errno`, `syscall` and `path`.
    pub properties: Vec<(String, PlainValue)>,
}

impl ErrorSpec {
    /// Description of an error of the given class with no code.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> ErrorSpec {
        ErrorSpec {
            kind,
            message: message.into(),
            code: None,
            properties: Vec::new(),
        }
    }

    /// Description of a plain `Error`.
    pub fn error(message: impl Into<String>) -> ErrorSpec {
        ErrorSpec::new(ErrorKind::Error, message)
    }

    /// Description of a `TypeError`.
    pub fn type_error(message: impl Into<String>) -> ErrorSpec {
        ErrorSpec::new(ErrorKind::TypeError, message)
    }

    /// Description of a `RangeError`.
    pub fn range_error(message: impl Into<String>) -> ErrorSpec {
        ErrorSpec::new(ErrorKind::RangeError, message)
    }

    /// Description of a `SyntaxError`.
    pub fn syntax_error(message: impl Into<String>) -> ErrorSpec {
        ErrorSpec::new(ErrorKind::SyntaxError, message)
    }

    /// Sets the `code` property.
    #[must_use]
    pub fn with_code(mut self, code: impl Into<String>) -> ErrorSpec {
        self.code = Some(code.into());
        self
    }

    /// Appends an own property.
    #[must_use]
    pub fn with_property(
        mut self,
        name: impl Into<String>,
        value: impl Into<PlainValue>,
    ) -> ErrorSpec {
        self.properties.push((name.into(), value.into()));
        self
    }
}

/// Reason for an uncatchable termination of the running script.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Termination {
    /// The interrupt handler or an [`InterruptHandle`](crate::InterruptHandle)
    /// requested a stop.
    Interrupted,
    /// The host requested the end of the process, as `process.exit` does.
    /// Neither `catch` nor `finally` blocks run while the stack unwinds.
    Exit,
}

/// A failure that propagates through the frames of a scope.
#[derive(Clone, Debug, PartialEq)]
pub enum Thrown {
    /// A JavaScript value in flight, either caught from the engine or created
    /// by the caller (any value can be thrown).
    Value(Value),
    /// A description from which the engine builds the error object at the point
    /// of the throw.
    Error(ErrorSpec),
    /// An uncatchable termination.
    Terminated(Termination),
}

impl Thrown {
    /// Failure that throws a `TypeError`.
    pub fn type_error(message: impl Into<String>) -> Thrown {
        Thrown::Error(ErrorSpec::type_error(message))
    }

    /// Failure that throws a `RangeError`.
    pub fn range_error(message: impl Into<String>) -> Thrown {
        Thrown::Error(ErrorSpec::range_error(message))
    }

    /// Failure that throws an `Error`.
    pub fn error(message: impl Into<String>) -> Thrown {
        Thrown::Error(ErrorSpec::error(message))
    }

    /// Failure that throws a `TypeError` with the given `code`.
    pub fn type_error_with_code(code: impl Into<String>, message: impl Into<String>) -> Thrown {
        Thrown::Error(ErrorSpec::type_error(message).with_code(code))
    }

    /// Failure that throws a `RangeError` with the given `code`.
    pub fn range_error_with_code(code: impl Into<String>, message: impl Into<String>) -> Thrown {
        Thrown::Error(ErrorSpec::range_error(message).with_code(code))
    }

    /// Failure that throws an `Error` with the given `code`.
    pub fn error_with_code(code: impl Into<String>, message: impl Into<String>) -> Thrown {
        Thrown::Error(ErrorSpec::error(message).with_code(code))
    }

    /// Failure that ends the script because the host exits.
    pub const fn exit() -> Thrown {
        Thrown::Terminated(Termination::Exit)
    }
}

impl From<ErrorSpec> for Thrown {
    /// Converts the error specification into a thrown error.
    fn from(spec: ErrorSpec) -> Thrown {
        Thrown::Error(spec)
    }
}

/// Detached description of a thrown value, valid outside of any frame.
#[derive(Clone, Debug, PartialEq)]
pub struct JsException {
    /// Value of the `name` property of an error object, or `"Error"` for a
    /// thrown value that is not an error object.
    pub name: String,
    /// Value of the `message` property of an error object, or the string
    /// conversion of the thrown value.
    pub message: String,
    /// Value of the `stack` property, when it is a string.
    pub stack: Option<String>,
    /// Value of the `code` property, when it is a string.
    pub code: Option<String>,
    /// `true` when the thrown value is an error object.
    pub is_error_object: bool,
}

impl JsException {
    /// Text in the form of an uncaught exception report: the stack when it
    /// exists, otherwise `name: message`.
    pub fn report(&self) -> String {
        match &self.stack {
            Some(stack) if !stack.is_empty() => stack.clone(),
            _ if self.message.is_empty() => self.name.clone(),
            _ => format!("{}: {}", self.name, self.message),
        }
    }
}

/// Failure of an operation of a runtime or a context outside of a scope.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EngineError {
    /// A script, a module or a callback threw an exception.
    #[error("{}", .0.report())]
    Exception(JsException),
    /// Execution ended with an uncatchable termination.
    #[error("execution terminated: {0:?}")]
    Terminated(Termination),
    /// The engine could not allocate memory within the configured limit.
    #[error("out of memory")]
    OutOfMemory,
    /// The bytecode is damaged or was produced by another version of the
    /// engine.
    #[error("invalid bytecode: {0}")]
    InvalidBytecode(String),
    /// The backend does not provide the requested operation.
    #[error("not supported by the engine: {0}")]
    Unsupported(&'static str),
    /// An internal failure of the backend.
    #[error("engine failure: {0}")]
    Internal(String),
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
