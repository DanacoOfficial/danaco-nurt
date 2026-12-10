// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/file_url.rs
// Responsibility:   Conversion between file system paths and file: URLs, for POSIX and Windows paths.
// Dependencies:     url, percent-encoding, crate::platform, crate::error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Conversion between paths and `file:` URLs.
//!
//! [`path_to_file_url`] and [`file_url_to_path`] follow `url.pathToFileURL`
//! and `url.fileURLToPath` of Node.js, including the Windows forms: drive
//! letters (`C:\dir` is `file:///C:/dir`), UNC paths (`\\server\share\dir` is
//! `file://server/share/dir`), the extended prefix `\\?\UNC\`, the rejection
//! of encoded separators and the rejection of a host on POSIX.

use percent_encoding::percent_decode_str;
use url::Url;

use crate::error::ResolveError;
use crate::platform::PathStyle;

/// Converts an absolute path to a `file:` URL.
///
/// The characters `%`, `?`, `#`, line breaks and tabs are percent-encoded
/// before parsing, and a backslash is encoded on POSIX, because it is a
/// legal file name character there. A trailing separator of the input is
/// kept in the URL.
pub fn path_to_file_url(style: PathStyle, path: &str) -> Result<Url, ResolveError> {
    if !style.is_absolute(path) {
        return Err(ResolveError::invalid_arg_value(
            "path",
            path,
            "must be an absolute path",
        ));
    }
    let trailing = style.has_trailing_separator(path);
    if style.is_windows() && is_unc(path) {
        let normalized = path.replace('/', "\\");
        let extended = normalized.starts_with("\\\\?\\UNC\\");
        let prefix = if extended { 8 } else { 2 };
        let Some(host_end) = normalized[prefix..].find('\\').map(|index| index + prefix) else {
            return Err(ResolveError::invalid_arg_value(
                "path",
                &normalized,
                "Missing UNC resource path",
            ));
        };
        if host_end == 2 {
            return Err(ResolveError::invalid_arg_value(
                "path",
                &normalized,
                "Empty UNC servername",
            ));
        }
        let host = &normalized[prefix..host_end];
        let encoded = encode_path(style, &normalized[host_end..].replace('\\', "/"));
        return parse_file_url(&format!("file://{host}{encoded}"), path);
    }
    let mut resolved = style.normalize(path);
    if trailing && !style.has_trailing_separator(&resolved) {
        resolved.push('/');
    }
    let slashed = if style.is_windows() {
        if resolved.as_bytes().get(1) != Some(&b':') {
            return Err(ResolveError::invalid_arg_value(
                "path",
                path,
                "must include a drive letter",
            ));
        }
        format!("/{}", resolved.replace('\\', "/"))
    } else {
        resolved
    };
    parse_file_url(&format!("file://{}", encode_path(style, &slashed)), path)
}

/// Reports whether the path is a UNC path.
fn is_unc(path: &str) -> bool {
    path.starts_with("\\\\")
        || (path.starts_with("//") && path.len() > 2 && !path[2..].starts_with('/'))
}

/// Parses the URL text, naming the input in the error.
fn parse_file_url(text: &str, input: &str) -> Result<Url, ResolveError> {
    Url::parse(text).map_err(|_| ResolveError::invalid_url(input))
}

/// Encodes the characters of the path that a file URL does not allow.
fn encode_path(style: PathStyle, path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for c in path.chars() {
        match c {
            '%' => encoded.push_str("%25"),
            '?' => encoded.push_str("%3F"),
            '#' => encoded.push_str("%23"),
            '\n' => encoded.push_str("%0A"),
            '\r' => encoded.push_str("%0D"),
            '\t' => encoded.push_str("%09"),
            '\\' if !style.is_windows() => encoded.push_str("%5C"),
            other => encoded.push(other),
        }
    }
    encoded
}

/// Converts a `file:` URL to a path.
///
/// On POSIX the host must be empty and the path must not contain `%2F`. On
/// Windows a host makes a UNC path, otherwise the path must start with a drive
/// letter, and neither `%2F` nor `%5C` may occur. The query and the fragment
/// are not part of the path.
pub fn file_url_to_path(style: PathStyle, url: &Url) -> Result<String, ResolveError> {
    if url.scheme() != "file" {
        return Err(ResolveError::invalid_url_scheme("file"));
    }
    let hostname = url.host_str().unwrap_or("");
    let pathname = url.path();
    if style.is_windows() {
        file_url_to_windows_path(url, hostname, pathname)
    } else {
        if !hostname.is_empty() {
            return Err(ResolveError::invalid_file_url_host(style.platform_name()));
        }
        if has_encoded(pathname, false) {
            return Err(ResolveError::invalid_file_url_path(
                "must not include encoded / characters",
                url.as_str(),
            ));
        }
        decode(pathname, url)
    }
}

/// Converts the path of a file URL to a Windows path, rejecting encoded separators.
fn file_url_to_windows_path(
    url: &Url,
    hostname: &str,
    pathname: &str,
) -> Result<String, ResolveError> {
    if has_encoded(pathname, true) {
        return Err(ResolveError::invalid_file_url_path(
            "must not include encoded \\ or / characters",
            url.as_str(),
        ));
    }
    let decoded = decode(&pathname.replace('/', "\\"), url)?;
    if !hostname.is_empty() {
        return Ok(format!("\\\\{hostname}{decoded}"));
    }
    let bytes = decoded.as_bytes();
    if !matches!(bytes, [_, drive, b':', ..] if drive.is_ascii_alphabetic()) {
        return Err(ResolveError::invalid_file_url_path(
            "must be absolute",
            url.as_str(),
        ));
    }
    Ok(decoded[1..].to_string())
}

/// `true` when the text contains `%2F` (and `%5C` when `backslash` is set),
/// in either case.
fn has_encoded(pathname: &str, backslash: bool) -> bool {
    let bytes = pathname.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b'%' {
            continue;
        }
        let first = bytes.get(index + 1).copied().unwrap_or(0);
        let third = bytes.get(index + 2).copied().unwrap_or(0) | 0x20;
        if first == b'2' && third == b'f' {
            return true;
        }
        if backslash && first == b'5' && third == b'c' {
            return true;
        }
    }
    false
}

/// Percent-decodes the text of the URL.
fn decode(text: &str, url: &Url) -> Result<String, ResolveError> {
    if !text.contains('%') {
        return Ok(text.to_string());
    }
    percent_decode_str(text)
        .decode_utf8()
        .map(|decoded| decoded.into_owned())
        .map_err(|_| {
            ResolveError::invalid_file_url_path("contains malformed percent-encoding", url.as_str())
        })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
