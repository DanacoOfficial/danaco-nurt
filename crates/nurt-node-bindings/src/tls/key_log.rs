// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/key_log.rs
// Responsibility:   The key log of a TLS session in the NSS key log format, for the keylog event of Node.
// Dependencies:     rustls
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The key log of a TLS session.
//!
//! Node emits the event `keylog` of a TLS socket with one line of the NSS key
//! log format (`LABEL <client random> <secret>` in hexadecimal, ended by a
//! line feed) for every secret of the handshake, when the socket has a
//! listener of the event. A [`LineLog`] receives the secrets from rustls and
//! keeps the lines until the owner of the session takes them.

use std::fmt::Write as _;
use std::sync::Mutex;

use rustls::KeyLog;

/// The lines of the key log of one session, in the order of the handshake.
#[derive(Debug, Default)]
pub(crate) struct LineLog {
    lines: Mutex<Vec<Vec<u8>>>,
}

impl LineLog {
    /// Takes the lines logged since the last call.
    pub(crate) fn take(&self) -> Vec<Vec<u8>> {
        self.lines
            .lock()
            .map(|mut lines| std::mem::take(&mut *lines))
            .unwrap_or_default()
    }
}

impl KeyLog for LineLog {
    /// Keeps the line of the NSS key log format of one secret.
    fn log(&self, label: &str, client_random: &[u8], secret: &[u8]) {
        let line = format!("{label} {} {}\n", hex(client_random), hex(secret));
        if let Ok(mut lines) = self.lines.lock() {
            lines.push(line.into_bytes());
        }
    }

    /// Asks rustls for every secret.
    fn will_log(&self, _label: &str) -> bool {
        true
    }
}

/// The bytes in lower-case hexadecimal.
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

#[cfg(test)]
mod tests {
    use super::{KeyLog, LineLog};

    /// Checks that a secret is kept as one line and that `take` empties the log.
    #[test]
    fn a_secret_is_one_line_of_the_nss_key_log_format() {
        let log = LineLog::default();
        log.log("CLIENT_RANDOM", &[0x01, 0xab], &[0xff]);
        assert_eq!(log.take(), [b"CLIENT_RANDOM 01ab ff\n".to_vec()]);
        assert!(log.take().is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
