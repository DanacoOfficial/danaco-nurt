// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/url.rs
// Responsibility:   The internalBinding('url') binding: WHATWG URL parsing, setters and the component offsets of Ada.
// Dependencies:     nurt_js, url, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `url` binding.
//!
//! `lib/internal/url.js` keeps a parsed URL as its serialization (`href`) and
//! nine offsets in it, the components of the Ada parser that Node uses. After
//! every `parse`, `update` and `pathToFileURL` the binding writes the offsets
//! of the result into `urlComponents`, a `Uint32Array` of nine numbers:
//!
//! | Index | Offset |
//! |---|---|
//! | 0 | `protocol_end`: after the `:` of the scheme |
//! | 1 | `username_end` |
//! | 2 | `host_start`: at the `@` when the URL has credentials |
//! | 3 | `host_end` |
//! | 4 | `port`, or 4294967295 without a port |
//! | 5 | `pathname_start` |
//! | 6 | `search_start` (at `?`), or 4294967295 |
//! | 7 | `hash_start` (at `#`), or 4294967295 |
//! | 8 | `scheme_type`: HTTP 0, not special 1, HTTPS 2, WS 3, FTP 4, WSS 5, FILE 6 |
//!
//! The parser is the crate `url`, which follows the WHATWG URL Standard as Ada
//! does. `update(href, action, value)` applies the setter of the action
//! (`kProtocol` 0 to `kHref` 9) and returns the new `href`, or `false` when the
//! setter refuses the value.

use nurt_js::{CallInfo, ErrorKind, ErrorSpec, JsResult, Persistent, Scope, ScopeExt, Thrown, TypedArrayKind, Value, ValueKind};
use ::url::Url;
use ::url::quirks;

use crate::environment::Environment;

/// Host data key of the `urlComponents` array.
const COMPONENTS_KEY: &str = "url.components";
/// The value of an omitted offset.
const OMITTED: u32 = u32::MAX;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let storage = scope.new_array_buffer(9 * 4)?;
    let components = scope.new_typed_array(TypedArrayKind::Uint32, storage, 0, 9)?;
    scope.set_named(exports, "urlComponents", components)?;
    let kept = scope.persist(components, 1)?;
    scope.store_host_data(COMPONENTS_KEY, kept);
    scope.set_method(exports, "parse", 3, parse)?;
    scope.set_method(exports, "canParse", 2, can_parse)?;
    scope.set_method(exports, "update", 3, update)?;
    scope.set_method(exports, "format", 5, format)?;
    scope.set_method(exports, "domainToASCII", 1, domain_to_ascii)?;
    scope.set_method(exports, "domainToUnicode", 1, domain_to_unicode)?;
    scope.set_method(exports, "getOrigin", 1, get_origin)?;
    scope.set_method(exports, "pathToFileURL", 3, path_to_file_url)?;
    Ok(())
}

/// The nine offsets of Ada for a parsed URL.
#[must_use]
pub fn components(url: &Url) -> [u32; 9] {
    let parts = quirks::internal_components(url);
    let href = url.as_str().as_bytes();
    let has_credentials = parts.host_start > 0 && href.get(parts.host_start as usize - 1) == Some(&b'@');
    let host_start = if has_credentials { parts.host_start - 1 } else { parts.host_start };
    let scheme_type = match url.scheme() {
        "http" => 0,
        "https" => 2,
        "ws" => 3,
        "ftp" => 4,
        "wss" => 5,
        "file" => 6,
        _ => 1,
    };
    [
        parts.scheme_end + 1,
        parts.username_end,
        host_start,
        parts.host_end,
        parts.port.map_or(OMITTED, u32::from),
        parts.path_start,
        parts.query_start.unwrap_or(OMITTED),
        parts.fragment_start.unwrap_or(OMITTED),
        scheme_type,
    ]
}

/// Publishes the components of the parsed URL as the result of the call.
fn publish(scope: &mut dyn Scope, url: &Url) -> JsResult<Value> {
    let values = components(url);
    if let Some(kept) = scope.host_data_as::<Persistent>(COMPONENTS_KEY)
        && let Some(array) = scope.persistent_get(*kept)
    {
        scope.with_bytes(array, &mut |bytes: &mut [u8]| {
            for (index, value) in values.iter().enumerate() {
                if let Some(slot) = bytes.get_mut(index * 4..index * 4 + 4) {
                    slot.copy_from_slice(&value.to_ne_bytes());
                }
            }
        });
    }
    scope.string(url.as_str())
}

/// Builds the error that reports an invalid URL for the given input and base.
fn invalid_url(input: &str, base: Option<&str>) -> Thrown {
    let mut spec = ErrorSpec::new(ErrorKind::TypeError, "Invalid URL")
        .with_code("ERR_INVALID_URL")
        .with_property("input", input);
    if let Some(base) = base {
        spec = spec.with_property("base", base);
    }
    Thrown::Error(spec)
}

/// Returns the string held by the value, or none when the value is not a string.
fn optional_string(scope: &mut dyn Scope, value: Value) -> JsResult<Option<String>> {
    match scope.kind(value) {
        ValueKind::Undefined => Ok(None),
        _ => scope.to_rust_string(value).map(Some),
    }
}

/// Parses `input` against the optional `base` as the URL constructor does.
fn parse_with_base(input: &str, base: Option<&str>) -> Option<Url> {
    match base {
        None => Url::parse(input).ok(),
        Some(base) => Url::parse(base).ok()?.join(input).ok(),
    }
}

/// Parses the URL given as the first argument against the optional base.
fn parse(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let input = scope.to_rust_string(input)?;
    let base = call.arg(scope, 1);
    let base = optional_string(scope, base)?;
    let raise_value = call.arg(scope, 2);
    let raise = scope.to_boolean(raise_value);
    match parse_with_base(&input, base.as_deref()) {
        Some(url) => publish(scope, &url),
        None if raise => Err(invalid_url(&input, base.as_deref())),
        None => Ok(scope.undefined()),
    }
}

/// Returns whether the URL given as the first argument can be parsed against the optional base.
fn can_parse(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let input = scope.to_rust_string(input)?;
    let base = call.arg(scope, 1);
    let base = optional_string(scope, base)?;
    let parsed = parse_with_base(&input, base.as_deref()).is_some();
    Ok(scope.boolean(parsed))
}

/// Applies the setter `action` of `lib/internal/url.js` to `url`; `false`
/// when the setter refuses the value.
#[must_use]
pub fn apply_update(url: &mut Url, action: u32, value: &str) -> bool {
    match action {
        0 => quirks::set_protocol(url, value).is_ok(),
        1 => quirks::set_host(url, value).is_ok(),
        2 => quirks::set_hostname(url, value).is_ok(),
        3 => quirks::set_port(url, value).is_ok(),
        4 => quirks::set_username(url, value).is_ok(),
        5 => quirks::set_password(url, value).is_ok(),
        6 => {
            quirks::set_pathname(url, value);
            true
        }
        7 => {
            quirks::set_search(url, value);
            true
        }
        8 => {
            quirks::set_hash(url, value);
            true
        }
        9 => quirks::set_href(url, value).is_ok(),
        _ => false,
    }
}

/// Updates the component of the URL given in the arguments and returns the new URL.
fn update(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let href = call.arg(scope, 0);
    let href = scope.to_rust_string(href)?;
    let action = call.arg(scope, 1);
    let action = num_traits::AsPrimitive::<u32>::as_(scope.to_number(action)?);
    let value = call.arg(scope, 2);
    let value = scope.to_rust_string(value)?;
    let Ok(mut url) = Url::parse(&href) else {
        return Ok(scope.boolean(false));
    };
    if apply_update(&mut url, action, &value) {
        publish(scope, &url)
    } else {
        Ok(scope.boolean(false))
    }
}

/// The serialization of `url` for `url.format(URL, options)`.
#[must_use]
pub fn format_url(mut url: Url, fragment: bool, unicode: bool, search: bool, auth: bool) -> String {
    if !fragment {
        url.set_fragment(None);
    }
    if !search {
        url.set_query(None);
    }
    if !auth {
        url.set_username("").ok();
        url.set_password(None).ok();
    }
    let text = url.as_str().to_owned();
    if unicode
        && let Some(host) = url.host_str()
        && host.contains("xn--")
    {
        let parts = quirks::internal_components(&url);
        let start = parts.host_start as usize;
        let end = parts.host_end as usize;
        let unicode_host = quirks::domain_to_unicode(host);
        return format!("{}{}{}", &text[..start], unicode_host, &text[end..]);
    }
    text
}

/// Formats the URL according to the options given in the arguments.
fn format(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let href = call.arg(scope, 0);
    let href = scope.to_rust_string(href)?;
    let mut flags = [true; 4];
    for (index, flag) in flags.iter_mut().enumerate() {
        let value = call.arg(scope, index + 1);
        *flag = scope.to_boolean(value);
    }
    let Ok(url) = Url::parse(&href) else {
        return scope.string(&href);
    };
    let text = format_url(url, flags[0], flags[1], flags[2], flags[3]);
    scope.string(&text)
}

/// Converts the domain given as the first argument to its ASCII form.
fn domain_to_ascii(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let domain = call.arg(scope, 0);
    let domain = scope.to_rust_string(domain)?;
    if domain.is_empty() {
        return scope.string("");
    }
    scope.string(&quirks::domain_to_ascii(&domain))
}

/// Converts the domain given as the first argument to its Unicode form.
fn domain_to_unicode(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let domain = call.arg(scope, 0);
    let domain = scope.to_rust_string(domain)?;
    if domain.is_empty() {
        return scope.string("");
    }
    scope.string(&quirks::domain_to_unicode(&domain))
}

/// Returns the origin of the URL given as the first argument.
fn get_origin(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let input = scope.to_rust_string(input)?;
    match Url::parse(&input) {
        Ok(url) => scope.string(&url.origin().ascii_serialization()),
        Err(_) => Err(invalid_url(&input, None)),
    }
}

/// Escapes the characters of a path that the URL parser would read as syntax.
#[must_use]
pub fn escape_path(path: &str, windows: bool) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    for c in path.chars() {
        match c {
            '%' => out.push_str("%25"),
            '\\' if windows => out.push('/'),
            '\\' => out.push_str("%5C"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            '\t' => out.push_str("%09"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            other => out.push(other),
        }
    }
    out
}

/// Converts the file system path given as the first argument to a file URL.
fn path_to_file_url(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = call.arg(scope, 0);
    let path = scope.to_rust_string(path)?;
    let windows_value = call.arg(scope, 1);
    let windows = scope.to_boolean(windows_value);
    let hostname = call.arg(scope, 2);
    let hostname = optional_string(scope, hostname)?;
    let escaped = escape_path(&path, windows);
    let text = if escaped.starts_with('/') {
        format!("file://{escaped}")
    } else {
        format!("file:///{escaped}")
    };
    let Ok(mut url) = Url::parse(&text) else {
        return Err(invalid_url(&path, None));
    };
    if windows
        && let Some(hostname) = hostname.filter(|name| !name.is_empty())
        && quirks::set_hostname(&mut url, &hostname).is_err()
    {
        return Err(invalid_url(&path, None));
    }
    publish(scope, &url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(text: &str) -> [u32; 9] {
        components(&Url::parse(text).unwrap())
    }

    /// Covers the case: offsets match ada.
    #[test]
    fn offsets_match_ada() {
        let href = "https://user:pass@example.com:8080/a/b?q=1#frag";
        let c = parts(href);
        assert_eq!(&href[..c[0] as usize], "https:");
        assert_eq!(&href[c[0] as usize + 2..c[1] as usize], "user");
        assert_eq!(&href[c[1] as usize + 1..c[2] as usize], "pass");
        assert_eq!(&href[c[2] as usize + 1..c[3] as usize], "example.com");
        assert_eq!(c[4], 8080);
        assert_eq!(&href[c[5] as usize..c[6] as usize], "/a/b");
        assert_eq!(&href[c[6] as usize..c[7] as usize], "?q=1");
        assert_eq!(&href[c[7] as usize..], "#frag");
        assert_eq!(c[8], 2);
    }

    /// Covers the case: urls without credentials or authority.
    #[test]
    fn urls_without_credentials_or_authority() {
        let c = parts("http://example.com/");
        assert_eq!((c[0], c[1], c[2], c[3]), (5, 7, 7, 18));
        assert_eq!((c[4], c[6], c[7], c[8]), (OMITTED, OMITTED, OMITTED, 0));
        let c = parts("mailto:someone@example.com");
        assert_eq!((c[0], c[1], c[2], c[3], c[5], c[8]), (7, 7, 7, 7, 7, 1));
        let c = parts("file:///tmp/x");
        assert_eq!((c[0], c[1], c[2], c[3], c[5], c[8]), (5, 7, 7, 7, 7, 6));
    }

    /// Covers the case: setters follow the standard.
    #[test]
    fn setters_follow_the_standard() {
        let mut url = Url::parse("http://example.com/path").unwrap();
        assert!(apply_update(&mut url, 3, "8080"));
        assert!(apply_update(&mut url, 7, "a=b"));
        assert!(apply_update(&mut url, 8, "top"));
        assert_eq!(url.as_str(), "http://example.com:8080/path?a=b#top");
        assert!(!apply_update(&mut url, 3, "99999999"));
        assert!(apply_update(&mut url, 0, "https"));
        assert_eq!(url.scheme(), "https");
    }

    /// Covers the case: paths become file urls.
    #[test]
    fn paths_become_file_urls() {
        assert_eq!(escape_path("/a b/c#d?.txt", false), "/a b/c%23d%3F.txt");
        assert_eq!(escape_path("C:\\dir\\f.txt", true), "C:/dir/f.txt");
        let url = Url::parse(&format!("file://{}", escape_path("/a b/%x", false))).unwrap();
        assert_eq!(url.as_str(), "file:///a%20b/%25x");
        let url = Url::parse(&format!("file:///{}", escape_path("C:\\x", true))).unwrap();
        assert_eq!(url.as_str(), "file:///C:/x");
    }

    /// Covers the case: format drops the parts it is told to.
    #[test]
    fn format_drops_the_parts_it_is_told_to() {
        let url = Url::parse("http://u:p@xn--fiq228c.com/?s#h").unwrap();
        assert_eq!(format_url(url.clone(), false, false, false, false), "http://xn--fiq228c.com/");
        assert_eq!(format_url(url, true, true, true, true), "http://u:p@中文.com/?s#h");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
