//! Outbound sockets that bypass the VPN tunnel.

use socket2::{Domain, Protocol, Socket, Type};
use std::io;
use std::net::SocketAddr;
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
