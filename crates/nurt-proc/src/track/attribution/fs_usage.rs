// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::attribution::fs_usage
// Responsibility:   Reading of the lines of `fs_usage` of macOS.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading of the lines of `fs_usage` of macOS.
//!
//! `fs_usage -w -f filesys` writes one line for each call that touches the
//! file system: the time, the name of the call, its arguments (with the paths
//! of the files), the duration, optionally the letter `W` (the call waited)
//! and, last, the process as `name.pid`. A path may hold spaces, so a path
//! runs from a word that begins with `/` to the word before the next such
//! word or before the duration.

use std::path::PathBuf;

/// The process and the paths of a line; `None` for a line that does not end
/// with the process or has no path.
pub(super) fn parse_line(line: &str) -> Option<(u32, Vec<PathBuf>)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let process = words.last()?;
    let pid: u32 = process.rsplit_once('.')?.1.parse().ok()?;
    // The duration is the last word that is a decimal number; the words after
    // it (the letter `W`, the name of the process) are not paths.
    let duration = words
        .iter()
        .rposition(|word| word.contains('.') && word.parse::<f64>().is_ok())?;
    let mut paths: Vec<String> = Vec::new();
    for word in words.iter().take(duration).copied() {
        if word.starts_with('/') && !word.starts_with("/dev/") {
            paths.push(word.to_owned());
        } else if let Some(last) = paths.last_mut() {
            if word.starts_with("/dev/") {
                continue;
            }
            last.push(' ');
            last.push_str(word);
        }
    }
    (!paths.is_empty()).then(|| (pid, paths.into_iter().map(PathBuf::from).collect()))
}

/// The parent of each process from the text of `ps -axo pid=,ppid=`.
pub(super) fn parse_parents(text: &str) -> std::collections::HashMap<u32, u32> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?.parse().ok()?;
            let parent = fields.next()?.parse().ok()?;
            Some((pid, parent))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The process is the last word, and the path of an open is read.
    #[test]
    fn the_path_of_an_open_is_read_with_its_process() {
        let line = "10:22:41.123456  open              F=4    (R_____)  /Users/me/proj/a.txt                                  0.000041   cat.1234";
        assert_eq!(
            parse_line(line),
            Some((1234, vec![PathBuf::from("/Users/me/proj/a.txt")]))
        );
    }

    /// A path with spaces is one path, the device of a write is not a path
    /// of a file, and the letter that follows the duration is skipped.
    #[test]
    fn a_path_with_spaces_is_one_path_and_a_device_is_not_a_path() {
        let line = "10:22:41.123900  WrData[A]       D=0x0003f2a0  B=0x1000   /dev/disk3s5  /Users/me/My Docs/a b.txt   0.000095 W  Google Chrome H.987";
        assert_eq!(
            parse_line(line),
            Some((987, vec![PathBuf::from("/Users/me/My Docs/a b.txt")]))
        );
    }

    /// A rename names two paths.
    #[test]
    fn a_rename_names_both_paths() {
        let line =
            "10:22:42.000100  rename   /Users/me/a.tmp   /Users/me/a.txt   0.000100   mv.4321";
        assert_eq!(
            parse_line(line),
            Some((
                4321,
                vec![
                    PathBuf::from("/Users/me/a.tmp"),
                    PathBuf::from("/Users/me/a.txt")
                ]
            ))
        );
    }

    /// A line without a path, or without the process, gives nothing.
    #[test]
    fn a_line_without_a_path_or_a_process_gives_nothing() {
        assert_eq!(
            parse_line("10:22:41.1  stat   F=3   0.000010   ls.55"),
            None
        );
        assert_eq!(parse_line("fs_usage: starting"), None);
        assert_eq!(parse_line(""), None);
    }

    /// The parents are read from the lines of `ps`.
    #[test]
    fn the_parents_are_read_from_the_lines_of_ps() {
        let parents = parse_parents("  1     0\n 501   1\nx y\n 777 501\n");
        assert_eq!(parents.get(&777), Some(&501));
        assert_eq!(parents.get(&501), Some(&1));
        assert_eq!(parents.len(), 3);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
