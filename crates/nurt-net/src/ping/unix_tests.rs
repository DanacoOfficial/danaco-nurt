// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/src/ping/unix_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (unix_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn echo(address: &str) -> DatagramEcho {
    let address: IpAddr = address.parse().unwrap();
    DatagramEcho {
        socket: UdpSocket::bind("127.0.0.1:0").unwrap(),
        address,
        destination: SocketAddr::new(address, 0),
        token: *b"nurttest",
    }
}

/// An IPv4 echo socket whose requests go to a UDP socket on the loopback
/// interface, which plays the remote host.
fn echo_with_peer() -> (DatagramEcho, UdpSocket) {
    let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
    let mut echo = echo("127.0.0.1");
    echo.destination = peer.local_addr().unwrap();
    (echo, peer)
}

fn no_check() -> Result<()> {
    Ok(())
}

#[test]
fn echo_returns_round_trip_of_matching_reply() {
    let (mut echo, peer) = echo_with_peer();
    let answer = std::thread::spawn(move || {
        let mut buffer = [0_u8; REPLY_BUFFER];
        let (length, from) = peer.recv_from(&mut buffer).unwrap();
        let mut stray = buffer[..length].to_vec();
        stray[6] ^= 0xff;
        peer.send_to(&stray, from).unwrap();
        let mut packet = buffer[..length].to_vec();
        packet[0] = ICMP_ECHO_REPLY;
        peer.send_to(&packet, from).unwrap();
    });
    let rtt = echo.echo(9, Duration::from_secs(5), &no_check).unwrap();
    answer.join().unwrap();
    assert!(rtt.is_some_and(|rtt| rtt < Duration::from_secs(5)));
}

#[test]
fn echo_without_reply_ends_after_timeout() {
    let (mut echo, _peer) = echo_with_peer();
    let started = Instant::now();
    let rtt = echo.echo(1, Duration::from_millis(150), &no_check).unwrap();
    assert_eq!(rtt, None);
    assert!(started.elapsed() >= Duration::from_millis(150));
}

#[test]
fn echo_wait_ends_with_error_of_check() {
    let (mut echo, _peer) = echo_with_peer();
    let cancelled = || Err(Error::new(ErrorCode::Cancelled, "cancelled"));
    let error = echo
        .echo(1, Duration::from_secs(5), &cancelled)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Cancelled);
}

#[test]
fn unreachable_errors_are_recognised() {
    assert!(is_unreachable(&io::Error::from_raw_os_error(
        libc::EHOSTUNREACH
    )));
    assert!(!is_unreachable(&io::Error::from_raw_os_error(libc::EINVAL)));
    let echo = echo("192.0.2.1");
    let error = echo.network_error(&io::Error::from_raw_os_error(libc::EINVAL));
    assert_eq!(error.problem.as_deref(), Some("icmp"));
    assert_eq!(error.details["address"], "192.0.2.1");
}

#[test]
fn tokens_differ_between_sockets() {
    assert_ne!(token(), token());
}

fn reply(echo: &DatagramEcho, reply_type: u8, sequence: u16) -> Vec<u8> {
    let mut packet = echo.request(sequence);
    packet[0] = reply_type;
    packet
}

#[test]
fn ipv4_request_carries_valid_checksum() {
    let echo = echo("192.0.2.1");
    let packet = echo.request(7);
    assert_eq!(packet[0], ICMP_ECHO_REQUEST);
    assert_eq!(&packet[6..8], &[0, 7]);
    assert_eq!(checksum(&packet), 0);
}

#[test]
fn replies_match_sequence_and_token() {
    let echo = echo("192.0.2.1");
    assert!(echo.is_reply(&reply(&echo, ICMP_ECHO_REPLY, 3), 3));
    assert!(!echo.is_reply(&reply(&echo, ICMP_ECHO_REPLY, 3), 4));
    assert!(!echo.is_reply(&reply(&echo, ICMP_ECHO_REQUEST, 3), 3));
    let mut foreign = reply(&echo, ICMP_ECHO_REPLY, 3);
    foreign[HEADER_LEN] ^= 0xff;
    assert!(!echo.is_reply(&foreign, 3));
}

#[test]
fn ipv4_header_before_reply_is_skipped() {
    let echo = echo("192.0.2.1");
    let mut datagram = vec![0x45];
    datagram.extend_from_slice(&[0; 19]);
    datagram.extend_from_slice(&reply(&echo, ICMP_ECHO_REPLY, 1));
    assert!(echo.is_reply(&datagram, 1));
}

#[test]
fn ipv6_replies_use_icmpv6_type() {
    let echo = echo("::1");
    assert_eq!(echo.request(1)[0], ICMPV6_ECHO_REQUEST);
    assert!(echo.is_reply(&reply(&echo, ICMPV6_ECHO_REPLY, 1), 1));
}

#[cfg(target_os = "linux")]
#[test]
fn ping_privilege_error_fix() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("proc/sys/net/ipv4");
    std::fs::create_dir_all(&file).unwrap();
    std::fs::write(file.join("ping_group_range"), "1\t0\n").unwrap();
    let error = open_error(
        &io::Error::from_raw_os_error(libc::EACCES),
        &SysRoot::new(dir.path()),
    );
    assert_eq!(error.code(), ErrorCode::Privilege);
    assert_eq!(
        error.fix,
        vec![format!(
            "write \"{PING_GROUP_RANGE_FILE}\" \"{ALL_GROUPS}\""
        )]
    );
    assert_eq!(error.details["range"], "1 0");
    assert_eq!(error.details["setting"], PING_GROUP_RANGE);
    assert!(error.message.contains("current range: 1 0"));
}

#[test]
fn other_socket_errors_are_network_errors() {
    let error = open_error(
        &io::Error::from_raw_os_error(libc::EAFNOSUPPORT),
        &SysRoot::host(),
    );
    assert_eq!(error.code(), ErrorCode::Network);
    assert_eq!(error.problem.as_deref(), Some("icmp"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
