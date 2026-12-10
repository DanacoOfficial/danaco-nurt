// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::where_cmd
// Responsibility:   Native replacement of the Windows program where.exe.
// Dependencies:     glob, text, jiff
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacement of the Windows program `where.exe`.
//!
//! `where [/R dir] [/Q] [/F] [/T] pattern...` lists the files that match each
//! pattern. Without `/R` the search covers the current directory and then the
//! directories of the `PATH` variable; `$env:pattern` searches the directories
//! of the variable `env` and `path:pattern` the listed directories. The
//! extensions of `PATHEXT` are appended to every pattern. The exit code is 0
//! when every pattern matched, 1 when a pattern matched nothing and 2 on an
//! error.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{NativeContext, NativeIo, glob, text};

const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC";

const HELP: &str = "
WHERE [/R dir] [/Q] [/F] [/T] pattern...

Description:
    Displays the location of files that match the search pattern.
    By default, the search is done along the current directory and
    in the paths specified by the PATH environment variable.

Parameter List:
    /R       Recursively searches and displays the files that match the
             given pattern starting from the specified directory.

    /Q       Returns only the exit code, without displaying the list
             of matched files. (Quiet mode)

    /F       Displays the matched filename in double quotes.

    /T       Displays the file size, last modified date and time for all
             matched files.

    pattern  Specifies the search pattern for the files to match.
             Wildcards * and ? can be used in the pattern. The
             \"$env:pattern\" and \"path:pattern\" formats can also be
             specified, where \"env\" is an environment variable and
             the search is done in the specified paths of the \"env\"
             environment variable. These formats should not be used
             with /R. The search is also done by appending the
             extensions of the PATHEXT variable to the pattern.

    /?       Displays this help message.

    NOTE: The tool returns an error level of 0 if the search is
          successful, of 1 if the search is unsuccessful
          and of 2 for failures or errors.

Examples:
    WHERE /?
    WHERE myfilename1 myfilename2
    WHERE c:\\windows*:*.exe
    WHERE /R c:\\windows *.exe *.dll *.bat
    WHERE /Q ??.???
    WHERE \"c:\\windows;c:\\windows\\system32:*.dll\"
    WHERE /F /T *.dll
";

const NOT_FOUND: &str = "INFO: Could not find files for the given pattern(s).\r\n";

struct Options {
    quiet: bool,
    quote: bool,
    times: bool,
    recurse: Option<String>,
    patterns: Vec<String>,
}

enum Parsed {
    Help,
    Search(Options),
}

/// Builds the message of a usage error with the headline.
fn usage_error(headline: &str) -> String {
    format!("ERROR: {headline}\r\nType \"WHERE /?\" for usage.\r\n")
}

/// Parses the arguments of the where command.
fn parse(args: &[String]) -> Result<Parsed, String> {
    let mut options = Options {
        quiet: false,
        quote: false,
        times: false,
        recurse: None,
        patterns: Vec::new(),
    };
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        index += 1;
        match argument.to_ascii_uppercase().as_str() {
            "/?" => return Ok(Parsed::Help),
            "/Q" => options.quiet = true,
            "/F" => options.quote = true,
            "/T" => options.times = true,
            "/R" => match args.get(index) {
                Some(directory) => {
                    options.recurse = Some(directory.clone());
                    index += 1;
                }
                None => return Err(usage_error("Invalid syntax.")),
            },
            _ if argument.starts_with('/') && argument.chars().count() == 2 => {
                return Err(usage_error(&format!(
                    "Invalid argument or option - '{argument}'"
                )));
            }
            _ => options.patterns.push(argument.clone()),
        }
    }
    if options.patterns.is_empty() {
        return Err(usage_error("Invalid syntax."));
    }
    Ok(Parsed::Search(options))
}

/// Returns the executable extensions of the environment.
fn extensions(ctx: &NativeContext<'_>) -> Vec<String> {
    let raw = (ctx.env)("PATHEXT").unwrap_or_else(|| DEFAULT_PATHEXT.to_owned());
    raw.split(';')
        .map(str::trim)
        .filter(|extension| !extension.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Returns the directories listed in the value.
fn directory_list(value: &str, cwd: &Path) -> Vec<PathBuf> {
    value
        .split(';')
        .map(|entry| entry.trim().trim_matches('"'))
        .filter(|entry| !entry.is_empty())
        .map(|entry| glob::resolve(cwd, entry))
        .collect()
}

/// Splits `scope:pattern` and `$env:pattern` at the last colon; plain
/// patterns, including drive-letter paths, yield `None`.
fn split_scope(pattern: &str) -> Option<(&str, &str)> {
    let index = pattern.rfind(':')?;
    let scope = &pattern[..index];
    let rest = &pattern[index + 1..];
    if rest.is_empty() || rest.contains(glob::SEPARATORS) {
        return None;
    }
    if scope.starts_with('$') || scope.chars().count() > 1 {
        Some((scope, rest))
    } else {
        None
    }
}

/// Directories to search and the file pattern for one command-line pattern.
fn plan(
    pattern: &str,
    options: &Options,
    ctx: &NativeContext<'_>,
) -> Result<(Vec<PathBuf>, String), String> {
    if let Some((scope, rest)) = split_scope(pattern) {
        if options.recurse.is_some() {
            return Err(usage_error(
                "Invalid syntax. The \"$env:pattern\" and \"path:pattern\" formats cannot be used with /R.",
            ));
        }
        if let Some(name) = scope.strip_prefix('$') {
            if name.is_empty() {
                return Err(
                    "ERROR: Invalid pattern is specified in \"$env:pattern\" format.\r\n"
                        .to_owned(),
                );
            }
            return match (ctx.env)(name) {
                Some(value) => Ok((directory_list(&value, ctx.cwd), rest.to_owned())),
                None => Err(format!(
                    "ERROR: Environment variable \"{name}\" is not defined.\r\n"
                )),
            };
        }
        return Ok((directory_list(scope, ctx.cwd), rest.to_owned()));
    }
    let (directory_part, file_part) = glob::split_path(pattern);
    if let Some(root) = &options.recurse {
        let start = glob::resolve(ctx.cwd, root);
        if !start.is_dir() {
            return Err(format!(
                "ERROR: The system cannot find the path specified.\r\n\"{root}\"\r\n"
            ));
        }
        return Ok((vec![start], pattern.to_owned()));
    }
    if !directory_part.is_empty() {
        return Ok((
            vec![glob::resolve(ctx.cwd, directory_part)],
            file_part.to_owned(),
        ));
    }
    let mut directories = vec![ctx.cwd.to_path_buf()];
    if let Some(value) = (ctx.env)("PATH") {
        directories.extend(directory_list(&value, ctx.cwd));
    }
    Ok((directories, file_part.to_owned()))
}

/// Collects the matches in the directory.
fn match_directory(dir: &Path, candidates: &[String], found: &mut Vec<PathBuf>) {
    let files = glob::list_files(dir);
    let mut seen: HashSet<&str> = HashSet::new();
    for candidate in candidates {
        for name in &files {
            if glob::wildcard_match(candidate, name) && seen.insert(name.as_str()) {
                found.push(dir.join(name));
            }
        }
    }
}

/// Collects the matches in the directory and below it.
fn match_tree(dir: &Path, candidates: &[String], found: &mut Vec<PathBuf>) {
    match_directory(dir, candidates, found);
    for sub in glob::list_dirs(dir) {
        match_tree(&dir.join(sub), candidates, found);
    }
}

/// Searches for the pattern and returns the matching paths.
fn search(
    pattern: &str,
    options: &Options,
    extensions: &[String],
    ctx: &NativeContext<'_>,
) -> Result<Vec<PathBuf>, String> {
    let (directories, file_pattern) = plan(pattern, options, ctx)?;
    let mut candidates = vec![file_pattern.clone()];
    candidates.extend(
        extensions
            .iter()
            .map(|extension| format!("{file_pattern}{extension}")),
    );
    let mut found = Vec::new();
    for directory in &directories {
        if options.recurse.is_some() {
            match_tree(directory, &candidates, &mut found);
        } else {
            match_directory(directory, &candidates, &mut found);
        }
    }
    let mut seen = HashSet::new();
    found.retain(|path| seen.insert(path.to_string_lossy().to_lowercase()));
    Ok(found)
}

/// Formats the time as text.
fn timestamp(time: SystemTime) -> String {
    let Ok(instant) = jiff::Timestamp::try_from(time) else {
        return String::new();
    };
    let zoned = instant.to_zoned_datetime(jiff::tz::TimeZone::system());
    let hour = zoned.hour();
    let (twelve, suffix) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    format!(
        "{}/{}/{}  {}:{:02}:{:02} {}",
        zoned.month(),
        zoned.day(),
        zoned.year(),
        twelve,
        zoned.minute(),
        zoned.second(),
        suffix
    )
}

/// Formats the entry as a line of the output.
fn format_entry(path: &Path, options: &Options) -> String {
    let shown = path.display().to_string();
    let shown = if options.quote {
        format!("\"{shown}\"")
    } else {
        shown
    };
    if !options.times {
        return format!("{shown}\r\n");
    }
    match std::fs::metadata(path) {
        Ok(metadata) => {
            let when = metadata.modified().map(timestamp).unwrap_or_default();
            format!("{:>10}   {}   {}\r\n", metadata.len(), when, shown)
        }
        Err(_) => format!("{shown}\r\n"),
    }
}

/// Runs `where` with `args`.
pub(crate) fn run(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32 {
    let codepage = ctx.codepage;
    let options = match parse(args) {
        Ok(Parsed::Help) => {
            io.write_text(&text::crlf(HELP), codepage);
            return 0;
        }
        Ok(Parsed::Search(options)) => options,
        Err(message) => {
            io.write_error(&message, codepage);
            return 2;
        }
    };
    let extensions = extensions(ctx);
    let mut unmatched = false;
    let mut output = String::new();
    for pattern in &options.patterns {
        match search(pattern, &options, &extensions, ctx) {
            Ok(found) if found.is_empty() => unmatched = true,
            Ok(found) => {
                if !options.quiet {
                    for path in &found {
                        output.push_str(&format_entry(path, &options));
                    }
                }
            }
            Err(message) => {
                io.write_error(&message, codepage);
                return 2;
            }
        }
    }
    io.write_text(&output, codepage);
    if unmatched {
        if !options.quiet {
            io.write_error(NOT_FOUND, codepage);
        }
        return 1;
    }
    0
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
#[path = "tests/where_cmd.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
