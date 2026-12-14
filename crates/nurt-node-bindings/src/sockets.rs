// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/sockets.rs
// Responsibility:   Unix socket calls shared by the UDP and the pipe bindings: socket creation with options, socket addresses and descriptor options.
// Dependencies:     libc, std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Unix socket calls that the standard library does not offer.
//!
//! `std` creates sockets in one call (`UdpSocket::bind`), so a program cannot
//! set `SO_REUSEADDR`, `SO_REUSEPORT` or `IPV6_V6ONLY` before the bind, bind a
//! Unix socket to an abstract name, or choose the backlog of a listener. The
//! functions here create the descriptors with `libc` and hand them to `std`.
//! Every unsafe block passes a descriptor that this module owns or borrows for
//! the call, and pointers to structures that live on the stack of the caller.

#![allow(
    unsafe_code,
    reason = "thin wrappers over socket system calls that std does not expose"
)]

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

/// `flags` of a UDP bind: the socket accepts IPv6 traffic only.
pub(crate) const UDP_IPV6ONLY: u32 = 1;
/// `flags` of a UDP bind: another socket may bind the same address.
pub(crate) const UDP_REUSEADDR: u32 = 4;
/// `flags` of a UDP bind: sockets of one user may share the address and port.
pub(crate) const UDP_REUSEPORT: u32 = 8;

/// Returns the last error of the operating system.
fn last_error() -> io::Error {
    io::Error::last_os_error()
}

/// A socket address in the layout that the system calls take.
pub(crate) struct RawAddress {
    storage: libc::sockaddr_storage,
    length: libc::socklen_t,
}

impl RawAddress {
    /// The address of an IPv4 or IPv6 socket address, with the scope of an IPv6
    /// address.
    pub(crate) fn of(address: &SocketAddr) -> RawAddress {
        // SAFETY: an all-zero sockaddr_storage is a valid value of the type.
        let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
        let length = match address {
            SocketAddr::V4(v4) => {
                let target = std::ptr::addr_of_mut!(storage).cast::<libc::sockaddr_in>();
                // SAFETY: sockaddr_storage is large enough and aligned for sockaddr_in.
                unsafe {
                    (*target).sin_family =
                        num_traits::AsPrimitive::<libc::sa_family_t>::as_(libc::AF_INET);
                    (*target).sin_port = v4.port().to_be();
                    (*target).sin_addr = libc::in_addr {
                        s_addr: u32::from_ne_bytes(v4.ip().octets()),
                    };
                }
                std::mem::size_of::<libc::sockaddr_in>()
            }
            SocketAddr::V6(v6) => {
                let target = std::ptr::addr_of_mut!(storage).cast::<libc::sockaddr_in6>();
                // SAFETY: sockaddr_storage is large enough and aligned for sockaddr_in6.
                unsafe {
                    (*target).sin6_family =
                        num_traits::AsPrimitive::<libc::sa_family_t>::as_(libc::AF_INET6);
                    (*target).sin6_port = v6.port().to_be();
                    (*target).sin6_flowinfo = v6.flowinfo();
                    (*target).sin6_addr = libc::in6_addr {
                        s6_addr: v6.ip().octets(),
                    };
                    (*target).sin6_scope_id = v6.scope_id();
                }
                std::mem::size_of::<libc::sockaddr_in6>()
            }
        };
        RawAddress {
            storage,
            length: num_traits::AsPrimitive::<libc::socklen_t>::as_(length),
        }
    }

    /// Pointer and length for a system call.
    pub(crate) fn as_raw(&self) -> (*const libc::sockaddr, libc::socklen_t) {
        (
            std::ptr::addr_of!(self.storage).cast::<libc::sockaddr>(),
            self.length,
        )
    }
}

/// An IP address and, for IPv6, its scope: the text may end in `%` with a
/// number or the name of an interface.
pub(crate) fn parse_address(text: &str) -> Option<(IpAddr, u32)> {
    let (address, zone) = match text.split_once('%') {
        Some((address, zone)) => (address, Some(zone)),
        None => (text, None),
    };
    let ip: IpAddr = address.parse().ok()?;
    let scope = match (zone, ip) {
        (Some(zone), IpAddr::V6(_)) => {
            zone.parse::<u32>().ok().or_else(|| interface_index(zone))?
        }
        (Some(_), IpAddr::V4(_)) => return None,
        (None, _) => 0,
    };
    Some((ip, scope))
}

/// The index of the network interface `name`.
pub(crate) fn interface_index(name: &str) -> Option<u32> {
    let name = std::ffi::CString::new(name).ok()?;
    // SAFETY: the pointer is a valid NUL-terminated string for the call.
    let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
    (index != 0).then_some(index)
}

/// Sets the close-on-exec flag of a descriptor.
pub(crate) fn set_cloexec(fd: RawFd) {
    // SAFETY: F_SETFD with FD_CLOEXEC reads and writes no memory; an invalid
    // descriptor makes the call fail, which is ignored.
    unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
}

/// Sets an option with an integer value.
pub(crate) fn set_int_option(
    fd: RawFd,
    level: libc::c_int,
    name: libc::c_int,
    value: libc::c_int,
) -> io::Result<()> {
    // SAFETY: the pointer and length describe the integer on the stack.
    let status = unsafe {
        libc::setsockopt(
            fd,
            level,
            name,
            std::ptr::addr_of!(value).cast::<libc::c_void>(),
            num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<libc::c_int>()),
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

/// Reads an option with an integer value.
pub(crate) fn int_option(
    fd: RawFd,
    level: libc::c_int,
    name: libc::c_int,
) -> io::Result<libc::c_int> {
    let mut value: libc::c_int = 0;
    let mut length =
        num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<libc::c_int>());
    // SAFETY: the pointers describe the integer and its length on the stack.
    let status = unsafe {
        libc::getsockopt(
            fd,
            level,
            name,
            std::ptr::addr_of_mut!(value).cast::<libc::c_void>(),
            &mut length,
        )
    };
    if status == 0 {
        Ok(value)
    } else {
        Err(last_error())
    }
}

/// Sets an option whose value is an address of the system layout (the
/// interface of outgoing multicast datagrams, for example).
pub(crate) fn set_ipv4_option(
    fd: RawFd,
    level: libc::c_int,
    name: libc::c_int,
    value: Ipv4Addr,
) -> io::Result<()> {
    let value = libc::in_addr {
        s_addr: u32::from_ne_bytes(value.octets()),
    };
    // SAFETY: the pointer and length describe the in_addr on the stack.
    let status = unsafe {
        libc::setsockopt(
            fd,
            level,
            name,
            std::ptr::addr_of!(value).cast::<libc::c_void>(),
            num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<libc::in_addr>()),
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

/// Joins or leaves the IPv4 multicast group `group` for datagrams from `source`
/// only, on the interface with the address `interface` (`ip_mreq_source`).
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn source_membership(
    fd: RawFd,
    join: bool,
    source: Ipv4Addr,
    group: Ipv4Addr,
    interface: Ipv4Addr,
) -> io::Result<()> {
    let request = libc::ip_mreq_source {
        imr_multiaddr: libc::in_addr {
            s_addr: u32::from_ne_bytes(group.octets()),
        },
        imr_interface: libc::in_addr {
            s_addr: u32::from_ne_bytes(interface.octets()),
        },
        imr_sourceaddr: libc::in_addr {
            s_addr: u32::from_ne_bytes(source.octets()),
        },
    };
    let name = if join {
        libc::IP_ADD_SOURCE_MEMBERSHIP
    } else {
        libc::IP_DROP_SOURCE_MEMBERSHIP
    };
    // SAFETY: the pointer and length describe the request on the stack.
    let status = unsafe {
        libc::setsockopt(
            fd,
            libc::IPPROTO_IP,
            name,
            std::ptr::addr_of!(request).cast::<libc::c_void>(),
            num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<
                libc::ip_mreq_source,
            >()),
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

/// Source-specific membership exists on Linux only in this build.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub(crate) fn source_membership(
    _fd: RawFd,
    _join: bool,
    _source: Ipv4Addr,
    _group: Ipv4Addr,
    _interface: Ipv4Addr,
) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::ENOTSUP))
}

/// Creates a nonblocking UDP socket of the family of `address`, applies the
/// `UDP_*` flags and binds it.
pub(crate) fn udp_socket(address: &SocketAddr, flags: u32) -> io::Result<std::net::UdpSocket> {
    let domain = if address.is_ipv4() {
        libc::AF_INET
    } else {
        libc::AF_INET6
    };
    // SAFETY: socket takes no pointers.
    let fd = unsafe { libc::socket(domain, libc::SOCK_DGRAM, 0) };
    if fd < 0 {
        return Err(last_error());
    }
    // SAFETY: fd is a new descriptor that nothing else owns.
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    set_cloexec(fd);
    if flags & UDP_REUSEADDR != 0 {
        set_int_option(fd, libc::SOL_SOCKET, libc::SO_REUSEADDR, 1)?;
    }
    if flags & UDP_REUSEPORT != 0 {
        #[cfg(any(
            target_os = "linux",
            target_os = "android",
            target_vendor = "apple",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd"
        ))]
        set_int_option(fd, libc::SOL_SOCKET, libc::SO_REUSEPORT, 1)?;
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_vendor = "apple",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd"
        )))]
        return Err(io::Error::from_raw_os_error(libc::ENOTSUP));
    }
    if address.is_ipv6() {
        set_int_option(
            fd,
            libc::IPPROTO_IPV6,
            libc::IPV6_V6ONLY,
            i32::from(flags & UDP_IPV6ONLY != 0),
        )?;
    }
    let raw = RawAddress::of(address);
    let (pointer, length) = raw.as_raw();
    // SAFETY: the pointer and length describe the address that `raw` owns.
    if unsafe { libc::bind(fd, pointer, length) } != 0 {
        return Err(last_error());
    }
    let socket = std::net::UdpSocket::from(owned);
    socket.set_nonblocking(true)?;
    Ok(socket)
}

/// Dissolves the association of a connected datagram socket.
pub(crate) fn udp_disconnect(fd: RawFd) -> io::Result<()> {
    // SAFETY: a zeroed sockaddr is a valid value of the type.
    let mut unspecified: libc::sockaddr = unsafe { std::mem::zeroed() };
    unspecified.sa_family = num_traits::AsPrimitive::<libc::sa_family_t>::as_(libc::AF_UNSPEC);
    // SAFETY: the pointer and length describe the sockaddr on the stack.
    let status = unsafe {
        libc::connect(
            fd,
            &unspecified,
            num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<libc::sockaddr>()),
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

/// A Unix domain socket address for `path`; a path that starts with a NUL
/// byte is an abstract name of Linux, whose length is the length of the text.
pub(crate) fn unix_address(path: &str) -> io::Result<(libc::sockaddr_un, libc::socklen_t)> {
    // SAFETY: an all-zero sockaddr_un is a valid value of the type.
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    address.sun_family = num_traits::AsPrimitive::<libc::sa_family_t>::as_(libc::AF_UNIX);
    let bytes = path.as_bytes();
    let capacity = std::mem::size_of_val(&address.sun_path);
    let abstract_name = bytes.first() == Some(&0);
    let needed = if abstract_name {
        bytes.len()
    } else {
        bytes.len() + 1
    };
    if bytes.is_empty() || needed > capacity {
        return Err(io::Error::from_raw_os_error(if bytes.is_empty() {
            libc::EINVAL
        } else {
            libc::ENAMETOOLONG
        }));
    }
    for (slot, byte) in address.sun_path.iter_mut().zip(bytes) {
        *slot = num_traits::AsPrimitive::<libc::c_char>::as_(*byte);
    }
    let length = std::mem::offset_of!(libc::sockaddr_un, sun_path) + needed;
    Ok((
        address,
        num_traits::AsPrimitive::<libc::socklen_t>::as_(length),
    ))
}

/// A new Unix stream socket.
pub(crate) fn unix_socket() -> io::Result<OwnedFd> {
    // SAFETY: socket takes no pointers.
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
    if fd < 0 {
        return Err(last_error());
    }
    set_cloexec(fd);
    // SAFETY: fd is a new descriptor that nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Binds a Unix socket to `path`.
pub(crate) fn unix_bind(fd: RawFd, path: &str) -> io::Result<()> {
    let (address, length) = unix_address(path)?;
    // SAFETY: the pointer and length describe the address on the stack.
    let status = unsafe {
        libc::bind(
            fd,
            std::ptr::addr_of!(address).cast::<libc::sockaddr>(),
            length,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

/// Starts listening with `backlog` pending connections.
pub(crate) fn unix_listen(fd: RawFd, backlog: i32) -> io::Result<()> {
    // SAFETY: listen takes no pointers.
    if unsafe { libc::listen(fd, backlog) } == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

/// Connects a Unix socket to `path`, restarting after a signal.
pub(crate) fn unix_connect(fd: RawFd, path: &str) -> io::Result<()> {
    let (address, length) = unix_address(path)?;
    loop {
        // SAFETY: the pointer and length describe the address on the stack.
        let status = unsafe {
            libc::connect(
                fd,
                std::ptr::addr_of!(address).cast::<libc::sockaddr>(),
                length,
            )
        };
        if status == 0 {
            return Ok(());
        }
        let error = last_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Waits until `fd` is readable or `milliseconds` pass; `true` when readable.
pub(crate) fn wait_readable(fd: &impl AsRawFd, milliseconds: i32) -> io::Result<bool> {
    let mut poll = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: the pointer describes one pollfd on the stack.
    let status = unsafe { libc::poll(&mut poll, 1, milliseconds) };
    if status < 0 {
        let error = last_error();
        return if error.kind() == io::ErrorKind::Interrupted {
            Ok(false)
        } else {
            Err(error)
        };
    }
    Ok(status > 0)
}

/// `true` when `path` is an abstract name of Linux (it starts with a NUL byte),
/// which has no entry in the file system.
pub(crate) fn is_abstract(path: &str) -> bool {
    path.as_bytes().first() == Some(&0)
}

/// Takes over the datagram socket `fd`, as `uv_udp_open` does.
pub(crate) fn adopt_udp(fd: RawFd) -> io::Result<std::net::UdpSocket> {
    let kind = int_option(fd, libc::SOL_SOCKET, libc::SO_TYPE)?;
    if kind != libc::SOCK_DGRAM {
        return Err(io::Error::from_raw_os_error(libc::EINVAL));
    }
    set_cloexec(fd);
    // SAFETY: the caller hands the descriptor over, and the type check above shows
    // that it is an open socket.
    let socket = std::net::UdpSocket::from(unsafe { OwnedFd::from_raw_fd(fd) });
    socket.set_nonblocking(true)?;
    Ok(socket)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: unix address of a path counts the terminator.
    #[test]
    fn unix_address_of_a_path_counts_the_terminator() {
        let (address, length) = unix_address("/tmp/a.sock").unwrap();
        assert_eq!(address.sun_family as i32, libc::AF_UNIX);
        assert_eq!(
            length as usize,
            std::mem::offset_of!(libc::sockaddr_un, sun_path) + 12
        );
    }

    /// Covers the case: unix address of an abstract name has no terminator.
    #[test]
    fn unix_address_of_an_abstract_name_has_no_terminator() {
        let (_, length) = unix_address("\0abc").unwrap();
        assert_eq!(
            length as usize,
            std::mem::offset_of!(libc::sockaddr_un, sun_path) + 4
        );
        assert!(unix_address(&"x".repeat(4096)).is_err());
        assert!(unix_address("").is_err());
    }

    /// Covers the case: addresses with zones parse.
    #[test]
    fn addresses_with_zones_parse() {
        assert_eq!(
            parse_address("127.0.0.1"),
            Some(("127.0.0.1".parse().unwrap(), 0))
        );
        assert_eq!(
            parse_address("fe80::1%3"),
            Some(("fe80::1".parse().unwrap(), 3))
        );
        assert_eq!(parse_address("127.0.0.1%3"), None);
        assert_eq!(parse_address("nonsense"), None);
    }

    /// Covers the case: udp socket binds with reuse.
    #[test]
    fn udp_socket_binds_with_reuse() {
        let first = udp_socket(&"127.0.0.1:0".parse().unwrap(), UDP_REUSEADDR).unwrap();
        let address = first.local_addr().unwrap();
        assert!(address.port() != 0);
        let _second = udp_socket(&address, UDP_REUSEADDR);
    }

    /// Covers the case: source membership joins and leaves on loopback.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn source_membership_joins_and_leaves_on_loopback() {
        let socket = udp_socket(&"0.0.0.0:0".parse().unwrap(), UDP_REUSEADDR).unwrap();
        let fd = socket.as_raw_fd();
        let (source, group, interface) = (
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::new(239, 255, 43, 22),
            Ipv4Addr::LOCALHOST,
        );
        source_membership(fd, true, source, group, interface).unwrap();
        source_membership(fd, false, source, group, interface).unwrap();
        assert!(source_membership(fd, false, source, group, interface).is_err());
    }

    /// Covers the case: unix sockets listen and accept.
    #[test]
    fn unix_sockets_listen_and_accept() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory
            .path()
            .join("s.sock")
            .to_string_lossy()
            .into_owned();
        let server = unix_socket().unwrap();
        unix_bind(server.as_raw_fd(), &path).unwrap();
        unix_listen(server.as_raw_fd(), 4).unwrap();
        let client = unix_socket().unwrap();
        unix_connect(client.as_raw_fd(), &path).unwrap();
        assert!(wait_readable(&server, 1000).unwrap());
        let listener = std::os::unix::net::UnixListener::from(server);
        assert!(listener.accept().is_ok());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
