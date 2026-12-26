//! Outbound sockets that bypass the VPN tunnel.

use socket2::{Domain, Protocol, Socket, Type};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpSocket, TcpStream, UdpSocket};

/// Excludes a socket from the VPN (Android: `VpnService.protect(fd)`).
/// On iOS the network extension's own sockets are already excluded, so `NoProtect` is used.
pub trait SocketProtector: Send + Sync {
    fn protect(&self, fd: i32) -> bool;
}

/// Protector that does nothing (tests, iOS, or when the app itself is excluded from the VPN).
pub struct NoProtect;

impl SocketProtector for NoProtect {
    fn protect(&self, _fd: i32) -> bool {
        true
    }
}

pub type Protector = Arc<dyn SocketProtector>;

fn raw_fd(sock: &Socket) -> i32 {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        sock.as_raw_fd()
    }
    #[cfg(not(unix))]
    {
        let _ = sock;
        -1
    }
}

fn new_socket(addr: &SocketAddr, ty: Type, proto: Protocol, protector: &dyn SocketProtector) -> io::Result<Socket> {
    let sock = Socket::new(Domain::for_address(*addr), ty, Some(proto))?;
    if !protector.protect(raw_fd(&sock)) {
        return Err(io::Error::other("VpnService.protect() failed"));
    }
    sock.set_nonblocking(true)?;
    Ok(sock)
}

/// False for local addresses. Low-TTL decoys are only sent to public ones: on a local network they
/// would not expire on the way.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !(v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_multicast() || v4.is_broadcast() || v4.is_unspecified())
        }
        IpAddr::V6(v6) => {
            let local = matches!(v6.segments()[0], 0xfc00..=0xfdff | 0xfe80..=0xfebf);
            !(local || v6.is_loopback() || v6.is_multicast() || v6.is_unspecified())
        }
    }
}

/// Opens a protected, TCP_NODELAY connection.
pub async fn connect_tcp(addr: SocketAddr, protector: &dyn SocketProtector, timeout: Duration) -> io::Result<TcpStream> {
    let sock = new_socket(&addr, Type::STREAM, Protocol::TCP, protector)?;
    let std_stream: std::net::TcpStream = sock.into();
    let tsock = TcpSocket::from_std_stream(std_stream);
    let stream = tokio::time::timeout(timeout, tsock.connect(addr))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, format!("connect {addr} timed out")))??;
    stream.set_nodelay(true)?;
    Ok(stream)
}

/// Opens a protected UDP socket connected to `addr`.
pub async fn connect_udp(addr: SocketAddr, protector: &dyn SocketProtector) -> io::Result<UdpSocket> {
    let sock = new_socket(&addr, Type::DGRAM, Protocol::UDP, protector)?;
    let bind: SocketAddr = if addr.is_ipv4() { "0.0.0.0:0".parse().unwrap() } else { "[::]:0".parse().unwrap() };
    sock.bind(&bind.into())?;
    let std_sock: std::net::UdpSocket = sock.into();
    let udp = UdpSocket::from_std(std_sock)?;
    udp.connect(addr).await?;
    Ok(udp)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_addresses() {
        for ip in ["1.1.1.1", "66.22.196.1", "2606:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["192.168.1.1", "10.0.0.1", "127.0.0.1", "169.254.1.1", "224.0.0.251", "255.255.255.255", "::1", "fd00::1", "fe80::1", "ff02::fb"] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
    }
}

