// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/platform.rs
// Responsibility:   Path conventions of Linux, macOS and Windows, independent of the host.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Path conventions of the three supported platforms.
//!
//! The resolution algorithms of Node.js depend on the path syntax of the
//! platform: the separators, the drive letters and UNC roots of Windows, and
//! the case folding of the file systems of Windows and macOS.
//! [`PathStyle`] carries these conventions as a value, so that one build
//! resolves paths of any platform and the tests exercise Windows rules on
//! every host.
//!
//! All functions work on strings and never touch the file system. Paths that
//! the functions return are normalized: no `.` segments, no `..` segments
//! after a root, no repeated or trailing separators (a root keeps its
//! separator), and on Windows every separator is a backslash.

/// Path conventions of one platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PathStyle {
    windows: bool,
    case_insensitive: bool,
}

impl PathStyle {
    /// Linux and other Unix systems: `/` separator, case-sensitive names.
    pub const POSIX: PathStyle = PathStyle {
        windows: false,
        case_insensitive: false,
    };

    /// macOS: `/` separator, case-insensitive names.
    pub const MACOS: PathStyle = PathStyle {
        windows: false,
        case_insensitive: true,
    };

    /// Windows: drive letters, UNC roots, `\` and `/` separators,
    /// case-insensitive names.
    pub const WINDOWS: PathStyle = PathStyle {
        windows: true,
        case_insensitive: true,
    };

    /// Conventions of the platform that runs the program.
    pub const fn host() -> PathStyle {
        if cfg!(windows) {
            PathStyle::WINDOWS
        } else if cfg!(target_os = "macos") {
            PathStyle::MACOS
        } else {
            PathStyle::POSIX
        }
    }

    /// `true` for the Windows conventions.
    pub const fn is_windows(self) -> bool {
        self.windows
    }

    /// `true` when the file system folds the case of names (Windows, macOS).
    pub const fn is_case_insensitive(self) -> bool {
        self.case_insensitive
    }

    /// Preferred separator of the platform.
    pub const fn separator(self) -> char {
        if self.windows { '\\' } else { '/' }
    }

    /// Separator of the lists in `NODE_PATH` and `PATH`.
    pub const fn delimiter(self) -> char {
        if self.windows { ';' } else { ':' }
    }

    /// Value of `process.platform` that corresponds to the conventions.
    pub const fn platform_name(self) -> &'static str {
        if self.windows {
            "win32"
        } else if self.case_insensitive {
            "darwin"
        } else {
            "linux"
        }
    }

    /// `true` when `c` separates path segments on the platform.
    pub const fn is_separator(self, c: char) -> bool {
        c == '/' || (self.windows && c == '\\')
    }

    /// Splits a path into its root and the remaining segments text.
    ///
    /// The root of a POSIX path is `/`. On Windows it is `C:\` (drive with a
    /// separator), `C:` (drive-relative), `\\server\share\` (UNC) or `\`
    /// (rooted without a drive). A relative path has the empty root. The
    /// returned remainder has no leading separators.
    pub fn split_root(self, path: &str) -> (String, &str) {
        let bytes = path.as_bytes();
        let is_sep = |c: char| c == '/' || c == '\\';
        if !self.windows {
            let rest = path.trim_start_matches('/');
            if rest.len() < path.len() {
                return ("/".to_string(), rest);
            }
            return (String::new(), path);
        }
        if let [first, second, third, ..] = bytes
            && is_sep(char::from(*first))
            && is_sep(char::from(*second))
            && !is_sep(char::from(*third))
        {
            let after = &path[2..];
            if let Some(server_end) = after.find(is_sep) {
                let server = &after[..server_end];
                let after_server = &after[server_end + 1..];
                let share_end = after_server.find(is_sep).unwrap_or(after_server.len());
                let share = &after_server[..share_end];
                if !share.is_empty() {
                    let rest_start = (share_end + 1).min(after_server.len());
                    let rest = after_server[rest_start..].trim_start_matches(is_sep);
                    return (format!("\\\\{server}\\{share}\\"), rest);
                }
            }
        }
        if let [drive, b':', ..] = bytes
            && drive.is_ascii_alphabetic()
        {
            if bytes.get(2).is_some_and(|third| is_sep(char::from(*third))) {
                let rest = path[3..].trim_start_matches(is_sep);
                return (format!("{}:\\", &path[..1]), rest);
            }
            return (format!("{}:", &path[..1]), &path[2..]);
        }
        if bytes
            .first()
            .is_some_and(|first| is_sep(char::from(*first)))
        {
            return ("\\".to_string(), path.trim_start_matches(is_sep));
        }
        (String::new(), path)
    }

    /// `true` when the path is absolute. On Windows a path rooted without a
    /// drive (`\dir`) counts as absolute, as in Node.js.
    pub fn is_absolute(self, path: &str) -> bool {
        let (root, _) = self.split_root(path);
        !root.is_empty() && !root.ends_with(':')
    }

    /// Normalizes a path lexically: removes `.` and empty segments, resolves
    /// `..` and uses the separator of the platform. An empty result becomes
    /// `.`.
    pub fn normalize(self, path: &str) -> String {
        let (root, rest) = self.split_root(path);
        let rooted = !root.is_empty() && !root.ends_with(':');
        let mut segments: Vec<&str> = Vec::new();
        for segment in rest.split(|c| self.is_separator(c)) {
            match segment {
                "" | "." => {}
                ".." => {
                    if matches!(segments.last(), Some(last) if *last != "..") {
                        segments.pop();
                    } else if !rooted {
                        segments.push("..");
                    }
                }
                other => segments.push(other),
            }
        }
        let separator = self.separator().to_string();
        let body = segments.join(separator.as_str());
        if root.is_empty() && body.is_empty() {
            return ".".to_string();
        }
        format!("{root}{body}")
    }

    /// Resolves `relative` against the absolute directory `base`, as
    /// `path.resolve(base, relative)` does. An absolute `relative` replaces
    /// `base`.
    pub fn resolve(self, base: &str, relative: &str) -> String {
        if relative.is_empty() {
            return self.normalize(base);
        }
        let sep = self.separator();
        if self.windows {
            let (root, rest) = self.split_root(relative);
            if root == "\\" {
                let (base_root, _) = self.split_root(base);
                if base_root.as_bytes().get(1) == Some(&b':') {
                    return self.normalize(&format!("{}{relative}", &base_root[..2]));
                }
                return self.normalize(relative);
            }
            if root.len() == 2 && root.ends_with(':') {
                let (base_root, _) = self.split_root(base);
                if base_root
                    .to_ascii_lowercase()
                    .starts_with(&root.to_ascii_lowercase())
                {
                    return self.normalize(&format!("{base}{sep}{rest}"));
                }
                return self.normalize(&format!("{root}\\{rest}"));
            }
        }
        if self.is_absolute(relative) {
            return self.normalize(relative);
        }
        self.normalize(&format!("{base}{sep}{relative}"))
    }

    /// Appends one segment to a normalized directory path.
    pub fn join_segment(self, directory: &str, segment: &str) -> String {
        if directory.is_empty() {
            return segment.to_string();
        }
        match directory.chars().next_back() {
            Some(last) if self.is_separator(last) || (self.windows && last == ':') => {
                format!("{directory}{segment}")
            }
            _ => format!("{directory}{}{segment}", self.separator()),
        }
    }

    /// Directory part of a path, as `path.dirname` returns it. The directory
    /// of a root is the root.
    pub fn dirname(self, path: &str) -> String {
        let normalized = self.normalize(path);
        let (root, rest) = self.split_root(&normalized);
        match rest.rfind(|c| self.is_separator(c)) {
            Some(index) => format!("{root}{}", &rest[..index]),
            None if root.is_empty() => ".".to_string(),
            None => root,
        }
    }

    /// Last segment of a path without trailing separators.
    pub fn basename(self, path: &str) -> &str {
        let trimmed = path.trim_end_matches(|c| self.is_separator(c));
        match trimmed.rfind(|c| self.is_separator(c)) {
            Some(index) => &trimmed[index + 1..],
            None => trimmed,
        }
    }

    /// Extension of the last segment, with the dot, as `path.extname` returns
    /// it. A leading dot does not start an extension.
    pub fn extname(self, path: &str) -> &str {
        let base = self.basename(path);
        if base == ".." {
            return "";
        }
        match base.rfind('.') {
            Some(index) if index > 0 => &base[index..],
            _ => "",
        }
    }

    /// Removes the trailing separators of a path that has more than a root.
    pub fn strip_trailing_separators(self, path: &str) -> String {
        let (root, rest) = self.split_root(path);
        let trimmed = rest.trim_end_matches(|c| self.is_separator(c));
        if trimmed.is_empty() {
            return if root.is_empty() {
                path.to_string()
            } else {
                root
            };
        }
        format!("{root}{trimmed}")
    }

    /// `true` when the path ends with a separator.
    pub fn has_trailing_separator(self, path: &str) -> bool {
        path.chars()
            .next_back()
            .is_some_and(|c| self.is_separator(c))
    }

    /// The `node_modules` directories that a module in `from` searches, from
    /// the nearest to the root, as `Module._nodeModulePaths` returns them. A
    /// directory that is itself named `node_modules` does not get a nested
    /// `node_modules`.
    pub fn node_modules_paths(self, from: &str) -> Vec<String> {
        let normalized = self.normalize(from);
        let (root, rest) = self.split_root(&normalized);
        let segments: Vec<&str> = rest
            .split(|c| self.is_separator(c))
            .filter(|s| !s.is_empty())
            .collect();
        let sep = self.separator().to_string();
        let mut paths = Vec::with_capacity(segments.len() + 1);
        for count in (0..=segments.len()).rev() {
            if count > 0 && segments.get(count - 1) == Some(&"node_modules") {
                continue;
            }
            if count == 0 {
                paths.push(format!("{root}node_modules"));
            } else {
                paths.push(format!(
                    "{root}{}{sep}node_modules",
                    segments.get(..count).unwrap_or_default().join(sep.as_str())
                ));
            }
        }
        paths
    }

    /// Key under which a path is stored in a cache: lower case on platforms
    /// whose file system folds case, unchanged elsewhere.
    pub fn cache_key(self, path: &str) -> String {
        if self.case_insensitive {
            path.to_lowercase()
        } else {
            path.to_string()
        }
    }

    /// Splits `NODE_PATH` style lists and drops the empty entries.
    pub fn split_list(self, list: &str) -> Vec<String> {
        list.split(self.delimiter())
            .filter(|entry| !entry.is_empty())
            .map(str::to_string)
            .collect()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
