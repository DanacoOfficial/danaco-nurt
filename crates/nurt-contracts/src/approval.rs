// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::approval
// Responsibility:   The approval that a call carries: policy, variable and the decision of a call.
// Dependencies:     stage
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The approval that a call carries.
//!
//! The executor reads it to release an effect that needs an approval; a
//! command that reaches the network reads it to release a connection to a
//! local address. One decision serves both, so a program cannot be approved
//! for one and refused for the other.

use crate::stage::ExecCtx;

/// Name of the host variable that approves a large change for the call: `1`,
/// `true` or `yes` approves, `0`, `false` or `no` does not.
pub const APPROVAL_ENV: &str = "NURT_APPROVE";

/// Whether a change that needs an approval is applied.
///
/// A host sets it as an extension of the execution environment; without one,
/// the variable [`APPROVAL_ENV`] decides, and without the variable the
/// approval is required.
///
/// # Examples
///
/// ```
/// use nurt_contracts::approval::ApprovalPolicy;
///
/// assert_eq!(ApprovalPolicy::default(), ApprovalPolicy::Required);
/// assert_eq!(ApprovalPolicy::parse(" Yes "), Some(ApprovalPolicy::Granted));
/// assert_eq!(ApprovalPolicy::parse("0"), Some(ApprovalPolicy::Required));
/// assert_eq!(ApprovalPolicy::parse("maybe"), None);
/// assert!(ApprovalPolicy::Granted.is_granted());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ApprovalPolicy {
    /// A change that needs an approval is not applied; the plan is returned.
    #[default]
    Required,
    /// A change that needs an approval is applied like any other.
    Granted,
}

impl ApprovalPolicy {
    /// Reads the value of the variable [`APPROVAL_ENV`]; `None` for a value
    /// that is neither true nor false.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" => Some(Self::Granted),
            "0" | "false" | "no" => Some(Self::Required),
            _ => None,
        }
    }

    /// Whether a change that needs an approval is applied.
    #[must_use]
    pub fn is_granted(self) -> bool {
        self == Self::Granted
    }
}

/// Policy of the call: the extension of the execution context when the host
/// set one, otherwise the request option `approve`, otherwise the variable
/// [`APPROVAL_ENV`], and [`ApprovalPolicy::Required`] when none is set.
#[must_use]
pub fn policy_of(ctx: &ExecCtx) -> ApprovalPolicy {
    if let Some(policy) = ctx.extensions().get::<ApprovalPolicy>() {
        return *policy;
    }
    if let Some(approve) = ctx.options().approve {
        return if approve {
            ApprovalPolicy::Granted
        } else {
            ApprovalPolicy::Required
        };
    }
    ctx.host()
        .env_var(APPROVAL_ENV)
        .and_then(|value| value.to_str().and_then(ApprovalPolicy::parse))
        .unwrap_or_default()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
