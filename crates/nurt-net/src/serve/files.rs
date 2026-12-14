// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::serve::files
// Responsibility:   Static files of the server: resolution of a request path inside a root directory, content type, entity tag and conditional answers.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Static files of the server: resolution of a request path inside a root
//! directory, content type, entity tag and conditional answers.
//!
//! A path is served only when, after every link is resolved, it is a regular
//! file below the root. A segment that starts with a dot, holds a backslash, a
//! colon or a NUL, or is `..` is never served, so that neither `..`, nor a
//! hidden file, nor an alternate data stream of Windows can be reached. A
//! directory is answered with its index file, or with a redirect to the path
//! with a final slash.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::http_wire::{Body, Request, Response, content_type};

/// Segments of a request path as a relative path, or `None` for a path that
/// must not be served.
fn relative_path(path: &str) -> Option<PathBuf> {
    let mut relative = PathBuf::new();
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.starts_with('.') || segment.contains(['\\', ':', '\0']) {
            return None;
        }
        relative.push(segment);
    }
    Some(relative)
}

/// Returns the size and the entity tag of the file.
fn entity_tag(file: &File) -> Option<(u64, String)> {
    let metadata = file.metadata().ok()?;
    let seconds = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let length = metadata.len();
    Some((length, format!("W/\"{length:x}-{seconds:x}\"")))
}

/// Returns whether the header matches the entity tag.
fn matches_tag(header: &str, tag: &str) -> bool {
    header
        .split(',')
        .map(str::trim)
        .any(|candidate| candidate == "*" || candidate == tag)
}

/// The response for a request of `GET` or `HEAD` that names a file below
/// `root`, or `None` when it names none.
pub(crate) fn serve_file(root: &Path, index: &str, request: &Request) -> Option<Response> {
    if request.method != "GET" && request.method != "HEAD" {
        return None;
    }
    let relative = relative_path(&request.path)?;
    let canonical_root = fs::canonicalize(root).ok()?;
    let mut resolved = fs::canonicalize(canonical_root.join(&relative)).ok()?;
    if !resolved.starts_with(&canonical_root) {
        return None;
    }
    if resolved.is_dir() {
        if !request.path.ends_with('/') {
            let mut location = format!("{}/", request.path);
            if let Some((_, query)) = request.target.split_once('?') {
                location.push('?');
                location.push_str(query);
            }
            let mut response = Response::empty(301);
            response.set_header("Location", &location);
            return Some(response);
        }
        resolved = fs::canonicalize(resolved.join(index)).ok()?;
        if !resolved.starts_with(&canonical_root) {
            return None;
        }
    }
    let file = File::open(&resolved).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let (length, tag) = entity_tag(&file)?;
    let mut response = if request
        .header("if-none-match")
        .is_some_and(|header| matches_tag(header, &tag))
    {
        Response::empty(304)
    } else {
        let mut response = Response::empty(200);
        response.body = Body::File { file, length };
        response
    };
    response.set_header("Content-Type", content_type(&resolved));
    response.set_header("ETag", &tag);
    response.set_header("Accept-Ranges", "none");
    Some(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds the request for the tests.
    fn request(method: &str, target: &str, headers: &[(&str, &str)]) -> Request {
        let path = target.split('?').next().unwrap().to_owned();
        Request {
            method: method.to_owned(),
            target: target.to_owned(),
            path,
            query: Vec::new(),
            version: "HTTP/1.1".to_owned(),
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: Vec::new(),
        }
    }

    /// Creates the temporary site for the tests.
    fn site() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(root.join("index.html"), "<h1>home</h1>").unwrap();
        fs::write(root.join("docs/index.html"), "<h1>docs</h1>").unwrap();
        fs::write(root.join("docs/a.txt"), "alpha").unwrap();
        fs::write(root.join(".secret"), "hidden").unwrap();
        fs::write(dir.path().join("outside.txt"), "outside").unwrap();
        dir
    }

    /// Serves the request of the method and the target from the site.
    fn serve(dir: &tempfile::TempDir, method: &str, target: &str) -> Option<Response> {
        serve_file(
            &dir.path().join("site"),
            "index.html",
            &request(method, target, &[]),
        )
    }

    /// Covers the case: a file is served with its type and tag.
    #[test]
    fn a_file_is_served_with_its_type_and_tag() {
        let dir = site();
        let response = serve(&dir, "GET", "/docs/a.txt").unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.body.len(), 5);
        let header = |name: &str| {
            response
                .headers
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            header("Content-Type").as_deref(),
            Some("text/plain; charset=utf-8")
        );
        assert!(header("ETag").unwrap().starts_with("W/\""));
    }

    /// Covers the case: a directory is answered with its index or a redirect.
    #[test]
    fn a_directory_is_answered_with_its_index_or_a_redirect() {
        let dir = site();
        assert_eq!(serve(&dir, "GET", "/").unwrap().body.len(), 13);
        assert_eq!(serve(&dir, "GET", "/docs/").unwrap().body.len(), 13);
        let redirect = serve(&dir, "GET", "/docs?x=1").unwrap();
        assert_eq!(redirect.status, 301);
        assert!(
            redirect
                .headers
                .contains(&("Location".to_owned(), "/docs/?x=1".to_owned()))
        );
        fs::create_dir_all(dir.path().join("site/empty")).unwrap();
        assert!(serve(&dir, "GET", "/empty/").is_none());
    }

    /// Covers the case: paths that leave the root or name hidden files are not served.
    #[test]
    fn paths_that_leave_the_root_or_name_hidden_files_are_not_served() {
        let dir = site();
        for target in [
            "/../outside.txt",
            "/docs/../../outside.txt",
            "/.secret",
            "/docs/.%2e/x",
            "/a\\b",
            "/c:/x",
            "/missing.txt",
        ] {
            assert!(serve(&dir, "GET", target).is_none(), "{target}");
        }
    }

    /// Covers the case: only get and head serve files.
    #[test]
    fn only_get_and_head_serve_files() {
        let dir = site();
        assert!(serve(&dir, "POST", "/docs/a.txt").is_none());
        assert!(serve(&dir, "HEAD", "/docs/a.txt").is_some());
    }

    /// Covers the case: a link that leaves the root is not served.
    #[cfg(unix)]
    #[test]
    fn a_link_that_leaves_the_root_is_not_served() {
        let dir = site();
        std::os::unix::fs::symlink(
            dir.path().join("outside.txt"),
            dir.path().join("site/link.txt"),
        )
        .unwrap();
        assert!(serve(&dir, "GET", "/link.txt").is_none());
    }

    /// Covers the case: a matching tag gives not modified.
    #[test]
    fn a_matching_tag_gives_not_modified() {
        let dir = site();
        let root = dir.path().join("site");
        let first = serve_file(&root, "index.html", &request("GET", "/docs/a.txt", &[])).unwrap();
        let tag = first
            .headers
            .iter()
            .find(|(name, _)| name == "ETag")
            .map(|(_, value)| value.clone())
            .unwrap();
        let again = serve_file(
            &root,
            "index.html",
            &request("GET", "/docs/a.txt", &[("if-none-match", &tag)]),
        )
        .unwrap();
        assert_eq!(again.status, 304);
        let other = serve_file(
            &root,
            "index.html",
            &request("GET", "/docs/a.txt", &[("if-none-match", "W/\"0-0\"")]),
        )
        .unwrap();
        assert_eq!(other.status, 200);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
