// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/error.rs
// Responsibility:   Errors of module resolution with the codes and messages of Node.js.
// Dependencies:     std, url
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors of module resolution.
//!
//! [`ResolveError`] carries what the error object of Node.js carries: the
//! class (`Error` or `TypeError`), the `code`, the message, and the extra
//! properties (`path`, `url`, `requestPath`, `requireStack`, `input`). The
//! messages are the texts of `lib/internal/errors.js` and of the native
//! `node_modules` binding, so that scripts that print or match them see the
//! same output as under Node.js.

use std::fmt;

use url::Url;

/// Class of the error object that Node.js creates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// `Error`.
    Error,
    /// `TypeError`.
    TypeError,
}

impl ErrorKind {
    /// Name of the JavaScript class.
    pub const fn name(self) -> &'static str {
        match self {
            ErrorKind::Error => "Error",
            ErrorKind::TypeError => "TypeError",
        }
    }
}

/// Code of a resolution error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// `ERR_INVALID_PACKAGE_CONFIG`: a `package.json` cannot be read or has an
    /// invalid structure.
    InvalidPackageConfig,
    /// `ERR_INVALID_PACKAGE_TARGET`: a target in `exports` or `imports` is
    /// invalid.
    InvalidPackageTarget,
    /// `ERR_INVALID_MODULE_SPECIFIER`: the specifier is invalid.
    InvalidModuleSpecifier,
    /// `ERR_MODULE_NOT_FOUND`: the ES module resolution found no file or
    /// package.
    ModuleNotFound,
    /// `MODULE_NOT_FOUND`: the CommonJS resolution found no file.
    CommonJsModuleNotFound,
    /// `ERR_PACKAGE_PATH_NOT_EXPORTED`: `exports` does not define the subpath.
    PackagePathNotExported,
    /// `ERR_PACKAGE_IMPORT_NOT_DEFINED`: `imports` does not define the
    /// specifier.
    PackageImportNotDefined,
    /// `ERR_UNSUPPORTED_DIR_IMPORT`: an ES module specifier names a directory.
    UnsupportedDirImport,
    /// `ERR_UNSUPPORTED_ESM_URL_SCHEME`: the URL scheme is not loadable.
    UnsupportedEsmUrlScheme,
    /// `ERR_UNKNOWN_FILE_EXTENSION`: the extension has no module format.
    UnknownFileExtension,
    /// `ERR_UNKNOWN_BUILTIN_MODULE`: `node:` names no built-in module.
    UnknownBuiltinModule,
    /// `ERR_INVALID_FILE_URL_PATH`: the path of a `file:` URL is unusable.
    InvalidFileUrlPath,
    /// `ERR_INVALID_FILE_URL_HOST`: the host of a `file:` URL is unusable.
    InvalidFileUrlHost,
    /// `ERR_INVALID_URL_SCHEME`: the URL has an unexpected scheme.
    InvalidUrlScheme,
    /// `ERR_INVALID_URL`: the text is not a URL.
    InvalidUrl,
    /// `ERR_UNSUPPORTED_RESOLVE_REQUEST`: the specifier cannot be resolved
    /// against the base URL.
    UnsupportedResolveRequest,
    /// `ERR_INVALID_ARG_VALUE`: an argument has an unusable value.
    InvalidArgValue,
}

impl ErrorCode {
    /// The string of the `code` property.
    pub const fn as_str(self) -> &'static str {
        match self {
            ErrorCode::InvalidPackageConfig => "ERR_INVALID_PACKAGE_CONFIG",
            ErrorCode::InvalidPackageTarget => "ERR_INVALID_PACKAGE_TARGET",
            ErrorCode::InvalidModuleSpecifier => "ERR_INVALID_MODULE_SPECIFIER",
            ErrorCode::ModuleNotFound => "ERR_MODULE_NOT_FOUND",
            ErrorCode::CommonJsModuleNotFound => "MODULE_NOT_FOUND",
            ErrorCode::PackagePathNotExported => "ERR_PACKAGE_PATH_NOT_EXPORTED",
            ErrorCode::PackageImportNotDefined => "ERR_PACKAGE_IMPORT_NOT_DEFINED",
            ErrorCode::UnsupportedDirImport => "ERR_UNSUPPORTED_DIR_IMPORT",
            ErrorCode::UnsupportedEsmUrlScheme => "ERR_UNSUPPORTED_ESM_URL_SCHEME",
            ErrorCode::UnknownFileExtension => "ERR_UNKNOWN_FILE_EXTENSION",
            ErrorCode::UnknownBuiltinModule => "ERR_UNKNOWN_BUILTIN_MODULE",
            ErrorCode::InvalidFileUrlPath => "ERR_INVALID_FILE_URL_PATH",
            ErrorCode::InvalidFileUrlHost => "ERR_INVALID_FILE_URL_HOST",
            ErrorCode::InvalidUrlScheme => "ERR_INVALID_URL_SCHEME",
            ErrorCode::InvalidUrl => "ERR_INVALID_URL",
            ErrorCode::UnsupportedResolveRequest => "ERR_UNSUPPORTED_RESOLVE_REQUEST",
            ErrorCode::InvalidArgValue => "ERR_INVALID_ARG_VALUE",
        }
    }

    /// Class of the error object that Node.js creates for the code.
    pub const fn kind(self) -> ErrorKind {
        match self {
            ErrorCode::InvalidModuleSpecifier
            | ErrorCode::PackageImportNotDefined
            | ErrorCode::UnknownFileExtension
            | ErrorCode::InvalidFileUrlPath
            | ErrorCode::InvalidFileUrlHost
            | ErrorCode::InvalidUrlScheme
            | ErrorCode::InvalidUrl
            | ErrorCode::UnsupportedResolveRequest
            | ErrorCode::InvalidArgValue => ErrorKind::TypeError,
            _ => ErrorKind::Error,
        }
    }
}

impl fmt::Display for ErrorCode {
    /// Writes the name of the error code.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Error of module resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolveError {
    /// The `code` property.
    pub code: ErrorCode,
    /// Class of the error object.
    pub kind: ErrorKind,
    /// The `message` property.
    pub message: String,
    /// The `path` property: the `package.json` or package directory that the
    /// error concerns.
    pub path: Option<String>,
    /// The `url` property of `ERR_MODULE_NOT_FOUND` and
    /// `ERR_UNSUPPORTED_DIR_IMPORT`.
    pub url: Option<String>,
    /// The `requestPath` property of a `MODULE_NOT_FOUND` caused by an invalid
    /// `main` field.
    pub request_path: Option<String>,
    /// The `requireStack` property: the files that required the module,
    /// innermost first.
    pub require_stack: Vec<String>,
    /// The `input` property of `ERR_INVALID_FILE_URL_PATH`.
    pub input: Option<String>,
}

impl ResolveError {
    /// Creates an error with the class that belongs to the code.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> ResolveError {
        ResolveError {
            code,
            kind: code.kind(),
            message: message.into(),
            path: None,
            url: None,
            request_path: None,
            require_stack: Vec::new(),
            input: None,
        }
    }

    /// The text that `String(error)` produces: `TypeError [CODE]: message`.
    /// `MODULE_NOT_FOUND` is a plain `Error` whose code is only a property, so
    /// its text has no bracket.
    pub fn to_node_string(&self) -> String {
        if self.code == ErrorCode::CommonJsModuleNotFound {
            return format!("{}: {}", self.kind.name(), self.message);
        }
        format!(
            "{} [{}]: {}",
            self.kind.name(),
            self.code.as_str(),
            self.message
        )
    }

    /// Sets the path of the error.
    pub(crate) fn with_path(mut self, path: &str) -> ResolveError {
        self.path = Some(path.to_string());
        self
    }

    /// Sets the URL of the error.
    pub(crate) fn with_url(mut self, url: &str) -> ResolveError {
        self.url = Some(url.to_string());
        self
    }

    /// Sets the input of the error.
    pub(crate) fn with_input(mut self, input: &str) -> ResolveError {
        self.input = Some(input.to_string());
        self
    }

    /// `ERR_INVALID_PACKAGE_CONFIG` with the message of the JavaScript
    /// reader: the path, the importing module and an explanation.
    pub(crate) fn invalid_package_config(
        path: &str,
        base: Option<&str>,
        message: Option<&str>,
    ) -> ResolveError {
        let mut text = format!("Invalid package config {path}");
        if let Some(base) = base {
            text.push_str(&format!(" while importing {base}"));
        }
        if let Some(message) = message {
            text.push_str(&format!(". {message}"));
        }
        ResolveError::new(ErrorCode::InvalidPackageConfig, text)
    }

    /// `ERR_INVALID_PACKAGE_CONFIG` with a message of the native reader.
    pub(crate) fn invalid_package_config_text(message: String) -> ResolveError {
        ResolveError::new(ErrorCode::InvalidPackageConfig, message)
    }

    /// `ERR_MODULE_NOT_FOUND`. A set `exact_url` means that a module, not a
    /// package, was looked up.
    pub(crate) fn module_not_found(
        path: &str,
        base: &str,
        exact_url: Option<&str>,
    ) -> ResolveError {
        let subject = if exact_url.is_some() {
            "module"
        } else {
            "package"
        };
        let error = ResolveError::new(
            ErrorCode::ModuleNotFound,
            format!("Cannot find {subject} '{path}' imported from {base}"),
        );
        match exact_url {
            Some(url) => error.with_url(url),
            None => error,
        }
    }

    /// `MODULE_NOT_FOUND` of `require`, with the require stack in the message.
    pub(crate) fn cjs_module_not_found(request: &str, require_stack: Vec<String>) -> ResolveError {
        let mut message = format!("Cannot find module '{request}'");
        if !require_stack.is_empty() {
            message.push_str("\nRequire stack:\n- ");
            message.push_str(&require_stack.join("\n- "));
        }
        let mut error = ResolveError::new(ErrorCode::CommonJsModuleNotFound, message);
        error.require_stack = require_stack;
        error
    }

    /// `MODULE_NOT_FOUND` that the loader creates for a failed `exports` or
    /// `imports` target (no require stack).
    pub(crate) fn cjs_not_found_for_target(request: &str, path: Option<&str>) -> ResolveError {
        let error = ResolveError::new(
            ErrorCode::CommonJsModuleNotFound,
            format!("Cannot find module '{request}'"),
        );
        match path {
            Some(path) => error.with_path(path),
            None => error,
        }
    }

    /// Builds the error for an invalid module specifier with the reason and the importing module.
    pub(crate) fn invalid_module_specifier(
        request: &str,
        reason: &str,
        base: Option<&str>,
    ) -> ResolveError {
        let mut message = format!("Invalid module \"{request}\" {reason}");
        if let Some(base) = base {
            message.push_str(&format!(" imported from {base}"));
        }
        ResolveError::new(ErrorCode::InvalidModuleSpecifier, message)
    }

    /// `ERR_INVALID_PACKAGE_TARGET`. `target` is the text of the target, which
    /// the message quotes as a JSON string.
    pub(crate) fn invalid_package_target(
        package_path: &str,
        key: &str,
        target: &str,
        is_import: bool,
        base: Option<&str>,
    ) -> ResolveError {
        let quoted = json_quote(target);
        let relative_hint = !is_import && !target.is_empty() && !target.starts_with("./");
        let base_text = base
            .map(|b| format!(" imported from {b}"))
            .unwrap_or_default();
        let hint = if relative_hint {
            "; targets must start with \"./\""
        } else {
            ""
        };
        let message = if key == "." {
            format!(
                "Invalid \"exports\" main target {quoted} defined in the package config {package_path}package.json{base_text}{hint}"
            )
        } else {
            let field = if is_import { "imports" } else { "exports" };
            format!(
                "Invalid \"{field}\" target {quoted} defined for '{key}' in the package config {package_path}package.json{base_text}{hint}"
            )
        };
        ResolveError::new(ErrorCode::InvalidPackageTarget, message)
    }

    /// Builds the error for a subpath that the package does not export.
    pub(crate) fn package_path_not_exported(
        package_path: &str,
        subpath: &str,
        base: Option<&str>,
    ) -> ResolveError {
        let base_text = base
            .map(|b| format!(" imported from {b}"))
            .unwrap_or_default();
        let message = if subpath == "." {
            format!("No \"exports\" main defined in {package_path}package.json{base_text}")
        } else {
            format!(
                "Package subpath '{subpath}' is not defined by \"exports\" in {package_path}package.json{base_text}"
            )
        };
        ResolveError::new(ErrorCode::PackagePathNotExported, message)
    }

    /// Builds the error for an import specifier that the package does not define.
    pub(crate) fn package_import_not_defined(
        specifier: &str,
        package_path: Option<&str>,
        base: &str,
    ) -> ResolveError {
        let location = package_path
            .map(|p| format!(" in package {p}package.json"))
            .unwrap_or_default();
        ResolveError::new(
            ErrorCode::PackageImportNotDefined,
            format!(
                "Package import specifier \"{specifier}\" is not defined{location} imported from {base}"
            ),
        )
    }

    /// Builds the error for the import of a directory in an ES module.
    pub(crate) fn unsupported_dir_import(path: &str, base: &str, url: &str) -> ResolveError {
        ResolveError::new(
            ErrorCode::UnsupportedDirImport,
            format!("Directory import '{path}' is not supported resolving ES modules imported from {base}"),
        )
        .with_url(url)
    }

    /// Builds the error for a URL scheme that ES modules do not support.
    pub(crate) fn unsupported_esm_url_scheme(
        url: &Url,
        supported: &[&str],
        windows: bool,
    ) -> ResolveError {
        let protocol = format!("{}:", url.scheme());
        let mut message = format!(
            "Only URLs with a scheme in: {} are supported by the default ESM loader",
            format_list(supported)
        );
        if windows && protocol.len() == 2 {
            message.push_str(". On Windows, absolute paths must be valid file:// URLs");
        }
        message.push_str(&format!(". Received protocol '{protocol}'"));
        ResolveError::new(ErrorCode::UnsupportedEsmUrlScheme, message)
    }

    /// Builds the error for a file with an unknown extension.
    pub(crate) fn unknown_file_extension(extension: &str, path: &str) -> ResolveError {
        ResolveError::new(
            ErrorCode::UnknownFileExtension,
            format!("Unknown file extension \"{extension}\" for {path}"),
        )
    }

    /// Builds the error for a built-in module that does not exist.
    pub(crate) fn unknown_builtin_module(name: &str) -> ResolveError {
        ResolveError::new(
            ErrorCode::UnknownBuiltinModule,
            format!("No such built-in module: {name}"),
        )
    }

    /// Builds the error for an invalid path of a file URL.
    pub(crate) fn invalid_file_url_path(reason: &str, input: &str) -> ResolveError {
        ResolveError::new(
            ErrorCode::InvalidFileUrlPath,
            format!("File URL path {reason}"),
        )
        .with_input(input)
    }

    /// Builds the error for a file URL with a host other than empty or `localhost`.
    pub(crate) fn invalid_file_url_host(platform: &str) -> ResolveError {
        ResolveError::new(
            ErrorCode::InvalidFileUrlHost,
            format!("File URL host must be \"localhost\" or empty on {platform}"),
        )
    }

    /// Builds the error for a URL of the wrong scheme.
    pub(crate) fn invalid_url_scheme(expected: &str) -> ResolveError {
        ResolveError::new(
            ErrorCode::InvalidUrlScheme,
            format!("The URL must be of scheme {expected}"),
        )
    }

    /// Builds the error for a URL that cannot be parsed.
    pub(crate) fn invalid_url(input: &str) -> ResolveError {
        ResolveError::new(ErrorCode::InvalidUrl, "Invalid URL").with_input(input)
    }

    /// Builds the error for a specifier that is not a valid relative or absolute URL against the base.
    pub(crate) fn unsupported_resolve_request(specifier: &str, base: &str) -> ResolveError {
        ResolveError::new(
            ErrorCode::UnsupportedResolveRequest,
            format!(
                "Failed to resolve module specifier \"{specifier}\" from \"{base}\": Invalid relative URL or base scheme is not hierarchical."
            ),
        )
    }

    /// Builds the error for an argument with an invalid value.
    pub(crate) fn invalid_arg_value(name: &str, value: &str, reason: &str) -> ResolveError {
        ResolveError::new(
            ErrorCode::InvalidArgValue,
            format!("The argument '{name}' {reason}. Received '{value}'"),
        )
    }
}

impl fmt::Display for ResolveError {
    /// Writes the message of the error.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ResolveError {}

/// Quotes text as a JSON string literal, as `JSON.stringify` does.
pub(crate) fn json_quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\u{8}' => quoted.push_str("\\b"),
            '\u{c}' => quoted.push_str("\\f"),
            c if (c as u32) < 0x20 => quoted.push_str(&format!("\\u{:04x}", c as u32)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// Joins names the way `formatList` of Node.js does: `a`, `a and b`,
/// `a, b, and c`.
pub(crate) fn format_list(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [only] => (*only).to_string(),
        [first, second] => format!("{first} and {second}"),
        [init @ .., last] => format!("{}, and {last}", init.join(", ")),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
