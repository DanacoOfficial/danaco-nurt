// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/src/tests/ping.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (ping).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::stage::ArgValue;
use nurt_contracts::value::Duration as ValueDuration;

use super::*;

#[test]
fn statistics_without_replies_reports_full_loss() {
    let result = statistics("host", "192.0.2.1".parse().unwrap(), 4, &[]);
    assert!(result.loss.total_cmp(&100.0).is_eq());
    assert_eq!(result.received, 0);
    assert_eq!(result.rtt_min, None);
    assert_eq!(result.rtt_stddev, None);
}

#[test]
fn statistics_compute_population_deviation() {
    let result = statistics("host", "::1".parse().unwrap(), 2, &[1.0, 3.0]);
    assert!(result.loss.total_cmp(&0.0).is_eq());
    assert_eq!(result.rtt_min, Some(1.0));
    assert_eq!(result.rtt_max, Some(3.0));
    assert_eq!(result.rtt_avg, Some(2.0));
    assert_eq!(result.rtt_stddev, Some(1.0));
    assert_eq!(result.address, "::1");
}

#[test]
fn statistics_round_times_to_a_tenth_of_a_millisecond() {
    let result = statistics("host", "::1".parse().unwrap(), 2, &[1.234, 1.296]);
    assert_eq!(result.rtt_min, Some(1.2));
    assert_eq!(result.rtt_max, Some(1.3));
    assert_eq!(result.rtt_avg, Some(1.3));
    assert_eq!(result.rtt_stddev, Some(0.0));
}

#[test]
fn checksum_matches_rfc_1071_example() {
    let bytes = [0x00, 0x01, 0xf2, 0x03, 0xf4, 0xf5, 0xf6, 0xf7];
    assert_eq!(checksum(&bytes), !0xddf2);
    let odd = [0x08, 0x00, 0x00, 0x00, 0x12, 0x34, 0x00, 0x01, 0xab];
    let sum = checksum(&odd);
    let mut with_sum = odd.to_vec();
    with_sum[2..4].copy_from_slice(&sum.to_be_bytes());
    assert_eq!(checksum(&with_sum), 0);
}

fn args(count: Option<i64>, timeout: Option<i64>) -> BoundArgs {
    let mut args = BoundArgs::new(COMMAND).with(
        PARAM_HOST,
        ArgValue::Value(Value::Text("127.0.0.1".to_owned())),
        false,
    );
    if let Some(count) = count {
        args.insert(PARAM_COUNT, ArgValue::Value(Value::Int(count)), false);
    }
    if let Some(millis) = timeout {
        let value = Value::Duration(ValueDuration::from_millis(millis));
        args.insert(PARAM_TIMEOUT, ArgValue::Value(value), false);
    }
    args
}

#[test]
fn parameters_take_catalog_defaults() {
    let args = args(None, None);
    assert_eq!(count(&args).unwrap(), DEFAULT_COUNT);
    assert_eq!(timeout(&args).unwrap(), DEFAULT_TIMEOUT);
    assert_eq!(host(&args).unwrap(), "127.0.0.1");
}

/// Echo socket that answers from a list: a round-trip time, no reply, or
/// an error of the check.
struct ScriptedEcho {
    replies: Vec<Option<Duration>>,
    sequences: Vec<u16>,
}

impl Echo for ScriptedEcho {
    fn echo(
        &mut self,
        sequence: u16,
        _timeout: Duration,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Option<Duration>> {
        check()?;
        self.sequences.push(sequence);
        Ok(self.replies.remove(0))
    }
}

#[test]
fn series_counts_replies_and_reports_progress() {
    let context = nurt_testkit::ctx::TestContext::new();
    let ctx = context.ctx();
    let mut socket = ScriptedEcho {
        replies: vec![
            Some(Duration::from_millis(10)),
            None,
            Some(Duration::from_millis(30)),
        ],
        sequences: Vec::new(),
    };
    let address = "192.0.2.1".parse().unwrap();
    let result = series(&mut socket, "host", address, 3, DEFAULT_TIMEOUT, &ctx).unwrap();
    assert_eq!(socket.sequences, [1, 2, 3]);
    assert_eq!(result.sent, 3);
    assert_eq!(result.received, 2);
    assert_eq!(result.rtt_avg, Some(20.0));
    let progress = context.events().events().len();
    assert_eq!(progress, 3);
}

#[test]
fn series_stops_when_cancelled() {
    let context = nurt_testkit::ctx::TestContext::new();
    let cancel = nurt_contracts::stage::CancelToken::new();
    let ctx = context.builder().cancel(cancel.clone()).build();
    cancel.cancel(nurt_contracts::stage::CancelReason::Requested);
    let mut socket = ScriptedEcho {
        replies: vec![Some(Duration::from_millis(1))],
        sequences: Vec::new(),
    };
    let address = "192.0.2.1".parse().unwrap();
    let error = series(&mut socket, "host", address, 1, DEFAULT_TIMEOUT, &ctx).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert!(socket.sequences.is_empty());
}

#[test]
fn timeout_of_another_type_is_a_type_error() {
    let mut args = args(None, None);
    args.insert(PARAM_TIMEOUT, ArgValue::Value(Value::Int(2)), false);
    assert_eq!(timeout(&args).unwrap_err().code(), ErrorCode::Type);
}

#[test]
fn zero_count_and_zero_timeout_are_invalid() {
    let error = count(&args(Some(0), None)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    let error = timeout(&args(None, Some(0))).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
