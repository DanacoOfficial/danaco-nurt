// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::exec::redirect
// Responsibility:   Redirections of descriptors around commands.
// Dependencies:     expand, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Redirections of descriptors around commands.

use std::fs::OpenOptions;
use std::io;
use std::os::fd::{IntoRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;

use crate::ast::{RedirFd, RedirKind, Redirect, Word};
use crate::expand::{assign_scalar, expand_argument, expand_word};
use crate::flow::Flow;
use crate::runtime::shell::Shell;
use crate::runtime::sys;

/// The lowest descriptor that holds the saved copy of a redirected descriptor.
const SAVE_MINIMUM: RawFd = 200;

/// The lowest descriptor that `{name}` redirections allocate.
const VARIABLE_MINIMUM: RawFd = 10;

/// The largest here-document that is passed through a pipe.
const PIPE_LIMIT: usize = 60_000;

/// A descriptor that a redirection replaced, and the copy that restores it.
#[derive(Debug)]
pub(crate) struct Saved {
    fd: RawFd,
    backup: Option<RawFd>,
}

/// Returns the message of an operating system error without the code.
pub(crate) fn os_message(error: &io::Error) -> String {
    let text = error.to_string();
    match text.find(" (os error") {
        Some(index) => text[..index].to_owned(),
        None => text,
    }
}

impl Shell {
    /// Applies redirections. The replaced descriptors are recorded in `undo`.
    ///
    /// Returns `Ok(false)` after printing a message when a redirection fails;
    /// the caller restores `undo` and does not run the command.
    pub(crate) fn apply_redirects(
        &mut self,
        redirects: &[Redirect],
        undo: &mut Vec<Saved>,
    ) -> Flow<bool> {
        for redirect in redirects {
            if !self.apply_redirect(redirect, undo)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Puts the descriptors back as they were before the redirections.
    pub(crate) fn restore_redirects(&mut self, undo: Vec<Saved>) {
        for saved in undo.into_iter().rev() {
            match saved.backup {
                Some(backup) => {
                    sys::dup2(backup, saved.fd).ok();
                    sys::close(backup);
                }
                None => sys::close(saved.fd),
            }
        }
    }

    /// Makes the redirections permanent: closes the saved copies.
    pub(crate) fn keep_redirects(&mut self, undo: Vec<Saved>) {
        for saved in undo {
            if let Some(backup) = saved.backup {
                sys::close(backup);
            }
        }
    }

    /// Expands the word of the redirection to the single target.
    fn redirect_target(&mut self, word: &Word) -> Flow<Option<String>> {
        let fields = expand_argument(self, word)?;
        if fields.len() == 1 {
            Ok(fields.into_iter().next())
        } else {
            self.error(&format!("{}: ambiguous redirect", word.source_text()));
            Ok(None)
        }
    }

    /// Installs the descriptor in the place of the target.
    fn install(
        &mut self,
        target: RedirFd,
        default: RawFd,
        source: RawFd,
        undo: &mut Vec<Saved>,
    ) -> Flow<bool> {
        match target {
            RedirFd::Variable(name) => {
                let moved = match sys::dup_cloexec(source, VARIABLE_MINIMUM) {
                    Ok(fd) => fd,
                    Err(error) => {
                        self.error(&format!("{name}: {}", os_message(&error)));
                        sys::close(source);
                        return Ok(false);
                    }
                };
                sys::close(source);
                sys::set_cloexec(moved, false).ok();
                assign_scalar(self, &name, moved.to_string(), false)?;
                Ok(true)
            }
            other => {
                let fd = match other {
                    RedirFd::Number(number) => number,
                    _ => default,
                };
                if fd == source {
                    return Ok(true);
                }
                let backup = if sys::is_open(fd) {
                    sys::dup_cloexec(fd, SAVE_MINIMUM).ok()
                } else {
                    None
                };
                undo.push(Saved { fd, backup });
                if let Err(error) = sys::dup2(source, fd) {
                    self.error(&format!("{fd}: {}", os_message(&error)));
                    sys::close(source);
                    return Ok(false);
                }
                sys::close(source);
                Ok(true)
            }
        }
    }

    /// Opens the file for the kind of the redirection.
    fn open_file(&mut self, path: &str, kind: &RedirKind) -> Result<RawFd, io::Error> {
        if let Some(rest) = path
            .strip_prefix("/dev/tcp/")
            .or_else(|| path.strip_prefix("/dev/udp/"))
        {
            return connect_socket(rest, path.starts_with("/dev/tcp/"));
        }
        let mut options = OpenOptions::new();
        match kind {
            RedirKind::Input(_) => {
                options.read(true);
            }
            RedirKind::Output(_) | RedirKind::OutputAndError(_) => {
                options.write(true).create(true);
                if self.state.options.noclobber && is_regular_file(path) {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "cannot overwrite existing file",
                    ));
                }
                options.truncate(true);
            }
            RedirKind::Clobber(_) => {
                options.write(true).create(true).truncate(true);
            }
            RedirKind::Append(_) | RedirKind::AppendOutputAndError(_) => {
                options.append(true).create(true);
            }
            RedirKind::ReadWrite(_) => {
                options.read(true).write(true).create(true);
            }
            _ => {}
        }
        options.mode(0o666).custom_flags(libc::O_CLOEXEC);
        options.open(path).map(IntoRawFd::into_raw_fd)
    }

    /// Applies the redirection and records how to undo it.
    fn apply_redirect(&mut self, redirect: &Redirect, undo: &mut Vec<Saved>) -> Flow<bool> {
        let fd = redirect.fd.clone();
        match &redirect.kind {
            RedirKind::Input(word)
            | RedirKind::Output(word)
            | RedirKind::Clobber(word)
            | RedirKind::Append(word)
            | RedirKind::ReadWrite(word) => {
                let default = match &redirect.kind {
                    RedirKind::Input(_) | RedirKind::ReadWrite(_) => 0,
                    _ => 1,
                };
                let Some(path) = self.redirect_target(word)? else {
                    return Ok(false);
                };
                if self.state.options.restricted && !matches!(redirect.kind, RedirKind::Input(_)) {
                    self.error(&format!("{path}: restricted: cannot redirect output"));
                    return Ok(false);
                }
                match self.open_file(&path, &redirect.kind) {
                    Ok(source) => self.install(fd, default, source, undo),
                    Err(error) => {
                        if path.starts_with("/dev/tcp/") || path.starts_with("/dev/udp/") {
                            let name = self
                                .state
                                .source_name
                                .clone()
                                .unwrap_or_else(|| self.state.arg0.clone());
                            self.err_text(&format!("{name}: connect: {}\n", os_message(&error)));
                        }
                        self.error(&format!("{path}: {}", os_message(&error)));
                        Ok(false)
                    }
                }
            }
            RedirKind::OutputAndError(word) | RedirKind::AppendOutputAndError(word) => {
                let Some(path) = self.redirect_target(word)? else {
                    return Ok(false);
                };
                if self.state.options.restricted {
                    self.error(&format!("{path}: restricted: cannot redirect output"));
                    return Ok(false);
                }
                self.both_to_file(&path, &redirect.kind, undo)
            }
            RedirKind::DupInput(word) | RedirKind::DupOutput(word) => {
                let default = i32::from(matches!(redirect.kind, RedirKind::DupOutput(_)));
                self.apply_dup(
                    fd,
                    default,
                    word,
                    matches!(redirect.kind, RedirKind::DupOutput(_)),
                    undo,
                )
            }
            RedirKind::HereDoc(doc) => {
                let body = doc.body.borrow().clone();
                let text = expand_word(self, &body)?;
                self.here_text(fd, &text, undo)
            }
            RedirKind::HereString(word) => {
                let mut text = expand_word(self, word)?;
                text.push('\n');
                self.here_text(fd, &text, undo)
            }
        }
    }

    /// Redirects both output streams to the file.
    fn both_to_file(&mut self, path: &str, kind: &RedirKind, undo: &mut Vec<Saved>) -> Flow<bool> {
        let source = match self.open_file(path, kind) {
            Ok(source) => source,
            Err(error) => {
                self.error(&format!("{path}: {}", os_message(&error)));
                return Ok(false);
            }
        };
        let copy = sys::dup_cloexec(source, SAVE_MINIMUM).unwrap_or(source);
        if !self.install(RedirFd::Number(1), 1, source, undo)? {
            sys::close(copy);
            return Ok(false);
        }
        if copy == source {
            return Ok(true);
        }
        self.install(RedirFd::Number(2), 2, copy, undo)
    }

    /// Duplicates or closes the descriptor.
    fn apply_dup(
        &mut self,
        fd: RedirFd,
        default: RawFd,
        word: &Word,
        output: bool,
        undo: &mut Vec<Saved>,
    ) -> Flow<bool> {
        let Some(text) = self.redirect_target(word)? else {
            return Ok(false);
        };
        let numeric = text.trim_end_matches('-');
        let moves = text.ends_with('-') && !numeric.is_empty();
        if text == "-" {
            let target = match &fd {
                RedirFd::Number(number) => *number,
                RedirFd::Variable(name) => self
                    .state
                    .vars
                    .get_scalar(name)
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(default),
                RedirFd::Default => default,
            };
            let backup = if sys::is_open(target) {
                sys::dup_cloexec(target, SAVE_MINIMUM).ok()
            } else {
                None
            };
            undo.push(Saved { fd: target, backup });
            sys::close(target);
            return Ok(true);
        }
        if let Ok(source) = numeric.parse::<RawFd>() {
            if !sys::is_open(source) {
                self.error(&format!("{source}: Bad file descriptor"));
                return Ok(false);
            }
            let copy = match sys::dup_cloexec(source, SAVE_MINIMUM) {
                Ok(copy) => copy,
                Err(error) => {
                    self.error(&format!("{source}: {}", os_message(&error)));
                    return Ok(false);
                }
            };
            let installed = self.install(fd, default, copy, undo)?;
            if installed && moves {
                sys::close(source);
            }
            return Ok(installed);
        }
        if output && matches!(fd, RedirFd::Default) {
            return self.both_to_file(&text, &RedirKind::Output(word.clone()), undo);
        }
        self.error(&format!("{text}: ambiguous redirect"));
        Ok(false)
    }

    /// Feeds the here document text to the descriptor.
    fn here_text(&mut self, fd: RedirFd, text: &str, undo: &mut Vec<Saved>) -> Flow<bool> {
        let source = if text.len() <= PIPE_LIMIT {
            match sys::pipe() {
                Ok((read_end, write_end)) => {
                    sys::write_all_fd(write_end, text.as_bytes()).ok();
                    sys::close(write_end);
                    read_end
                }
                Err(error) => {
                    self.error(&format!("here-document: {}", os_message(&error)));
                    return Ok(false);
                }
            }
        } else {
            match temporary_file(text.as_bytes()) {
                Ok(fd) => fd,
                Err(error) => {
                    self.error(&format!("here-document: {}", os_message(&error)));
                    return Ok(false);
                }
            }
        };
        self.install(fd, 0, source, undo)
    }
}

/// Returns whether the path is a regular file.
fn is_regular_file(path: &str) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// Writes `data` to an anonymous file and returns a descriptor at its start.
pub(crate) fn temporary_file(data: &[u8]) -> io::Result<RawFd> {
    let directory = std::env::temp_dir();
    let name = format!(
        "nurt-heredoc-{}-{}",
        std::process::id(),
        crate::runtime::unique_number()
    );
    let path = directory.join(name);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_CLOEXEC)
        .open(&path)?;
    std::fs::remove_file(&path).ok();
    let fd = file.into_raw_fd();
    sys::write_all_fd(fd, data)?;
    sys::seek(fd, 0, libc::SEEK_SET)?;
    Ok(fd)
}

/// Connects the socket for the network redirection.
fn connect_socket(rest: &str, tcp: bool) -> io::Result<RawFd> {
    let mut parts = rest.splitn(2, '/');
    let host = parts.next().unwrap_or_default();
    let port = parts.next().unwrap_or_default();
    let address = format!("{host}:{port}");
    if tcp {
        let stream = std::net::TcpStream::connect(address)?;
        let fd = stream.into_raw_fd();
        sys::set_cloexec(fd, true)?;
        Ok(fd)
    } else {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0")?;
        socket.connect(address)?;
        let fd = socket.into_raw_fd();
        sys::set_cloexec(fd, true)?;
        Ok(fd)
    }
}

#[cfg(test)]
mod tests {
    use super::os_message;
    use std::io;

    /// Covers the case: strips the error code from system messages.
    #[test]
    fn strips_the_error_code_from_system_messages() {
        let error = io::Error::from_raw_os_error(2);
        assert_eq!(os_message(&error), "No such file or directory");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
