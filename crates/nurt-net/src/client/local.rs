// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::client::local
// Responsibility:   Approval of connections to local addresses.
// Dependencies:     nurt_contracts, check
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Approval of connections to local addresses.
//!
//! A connection to a loopback, private (RFC 1918, unique local `fc00::/7`),
//! link-local (`169.254.0.0/16`, `fe80::/10`, which holds the metadata address
//! of cloud hosts) or unspecified address needs an approval, like an effect
//! in the zone that needs approval. The check runs on the addresses the
//! client is about to connect to, after name resolution, on every redirect
//! step and every retry, so a name that resolves to a local address (DNS
//! rebinding) is judged by the address that is used and not by the name.

use std::net::IpAddr;

use nurt_contracts::approval::policy_of;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::ExecCtx;
use serde_json::json;

use crate::check::classify;

const LOCAL_CLASSES: &[&str] = &[
    "private",
    "loopback",
    "link_local",
    "unique_local",
    "unspecified",
];

/// Whether `ip` is a local address: its own class or the class of the IPv4
/// address it carries is loopback, private, link-local, unique local or
/// unspecified.
#[must_use]
pub(super) fn is_local(ip: IpAddr) -> bool {
    let class = classify(ip);
    LOCAL_CLASSES.contains(&class.class)
        || class
            .embedded
            .is_some_and(|(_, embedded)| LOCAL_CLASSES.contains(&embedded))
}

/// Refuses the connection with `E_APPROVAL_REQUIRED` when an address it will
/// use is local and the call is not approved.
///
/// `checked` are the addresses of the target; with a proxy the caller passes
/// only the target when it is an IP address, because the proxy resolves the
/// name.
///
/// # Errors
///
/// `E_APPROVAL_REQUIRED` with the reason `local address`.
pub(super) fn check(ctx: &ExecCtx, host: &str, checked: &[IpAddr]) -> Result<()> {
    let Some(local) = checked.iter().copied().find(|ip| is_local(*ip)) else {
        return Ok(());
    };
    if policy_of(ctx).is_granted() {
        return Ok(());
    }
    let command = ctx.frame().command.clone();
    let class = classify(local).class;
    Err(Error::new(
        ErrorCode::ApprovalRequired,
        format!(
            "`{command}` needs approval (zone: approval): local address `{local}` ({class}) of `{host}`; nothing was requested; repeat the same program with the call option approve: true (a field of the request or the argument `approve` of the MCP tool; command line: --approve; not a parameter written inside the program)",
        ),
    )
    .with_problem("approval_required")
    .with_detail("command", json!(command))
    .with_detail("zone", json!("approval"))
    .with_detail("reason", json!("local address"))
    .with_detail("host", json!(host))
    .with_detail("address", json!(local.to_string()))
    .with_detail("address_class", json!(class))
    .with_detail("approve", json!({ "option": { "approve": true } })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn local_ranges_are_recognised() {
        for text in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "0.0.0.0",
        ] {
            assert!(is_local(ip(text)), "{text}");
        }
        for text in ["8.8.8.8", "203.0.113.7", "2606:4700::1111", "100.64.0.1"] {
            assert!(!is_local(ip(text)), "{text}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
