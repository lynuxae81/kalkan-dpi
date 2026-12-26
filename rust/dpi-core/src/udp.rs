//! Optional UDP desync: decoy datagrams sent ahead of a flow's first real one.
//!
//! The decoys share the flow's addresses and ports but carry a low TTL, so they are meant to pass
//! the DPI box and expire before the server. A DPI that classifies a flow by its first packets
//! then sees meaningless data. Real datagrams are never modified.

use crate::config::UdpFake;
use socket2::SockRef;
use std::io;
use std::net::IpAddr;
use tokio::net::UdpSocket;

/// Decoy payload: zeros match no known protocol signature.
const DECOY: [u8; 64] = [0; 64];
const MAX_COUNT: u8 = 20;

/// Decoys only make sense towards the internet. On local networks they would not expire on the way.
pub fn is_eligible(ip: IpAddr) -> bool {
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

fn hop_limit(sock: &UdpSocket, v6: bool) -> io::Result<u32> {
    if v6 {
        SockRef::from(sock).unicast_hops_v6()
    } else {
        sock.ttl()
    }
}

fn set_hop_limit(sock: &UdpSocket, v6: bool, ttl: u32) -> io::Result<()> {
    if v6 {
        SockRef::from(sock).set_unicast_hops_v6(ttl)
    } else {
        sock.set_ttl(ttl)
    }
}

/// Sends the decoys on a connected socket and returns how many left. The original TTL is always
/// restored; an error means it could not be, and the socket must not be used any more.
pub async fn send_decoys(sock: &UdpSocket, fake: &UdpFake) -> io::Result<usize> {
    let v6 = sock.peer_addr()?.is_ipv6();
    let original = hop_limit(sock, v6)?;
    set_hop_limit(sock, v6, fake.ttl.max(1) as u32)?;
    let mut sent = 0;
    for _ in 0..fake.count.min(MAX_COUNT) {
        // Best effort: a lost decoy must not break the real flow.
        if sock.send(&DECOY).await.is_err() {
            break;
        }
        sent += 1;
    }
    set_hop_limit(sock, v6, original)?;
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_are_eligible() {
        for ip in ["1.1.1.1", "66.22.196.1", "2606:4700::1111"] {
            assert!(is_eligible(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["192.168.1.1", "10.0.0.1", "127.0.0.1", "169.254.1.1", "224.0.0.251", "255.255.255.255", "::1", "fd00::1", "fe80::1", "ff02::fb"] {
            assert!(!is_eligible(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn decoys_restore_ttl() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        sock.connect(server.local_addr().unwrap()).await.unwrap();
        let before = sock.ttl().unwrap();
        let fake = UdpFake { enabled: true, count: 3, ttl: 2 };
        assert_ne!(before, 2);
        assert_eq!(send_decoys(&sock, &fake).await.unwrap(), 3);
        assert_eq!(sock.ttl().unwrap(), before);
    }
}
