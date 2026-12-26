//! Optional UDP desync: decoy datagrams sent ahead of a flow's first real one.
//!
//! The decoys share the flow's addresses and ports but carry a low TTL, so they are meant to pass
//! the DPI box and expire before the server. A DPI that classifies a flow by its first packets
//! then sees meaningless data, or a QUIC connection to the fake SNI when one is set. Real datagrams are never modified.

use crate::config::UdpFake;
use crate::{bypass, fake};
use socket2::SockRef;
use std::io;
use tokio::net::UdpSocket;

const MAX_COUNT: u8 = 20;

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

/// Decoy content: a QUIC Initial for `sni` when set, else zeros, which match no known protocol.
pub fn decoy_payload(sni: Option<&str>) -> Vec<u8> {
    sni.and_then(bypass::normalize).and_then(|h| fake::quic_initial(&h)).unwrap_or_else(|| vec![0; 64])
}

/// Sends the decoys on a connected socket and returns how many left. The original TTL is always
/// restored; an error means it could not be, and the socket must not be used any more.
pub async fn send_decoys(sock: &UdpSocket, fake: &UdpFake, payload: &[u8]) -> io::Result<usize> {
    let v6 = sock.peer_addr()?.is_ipv6();
    let original = hop_limit(sock, v6)?;
    set_hop_limit(sock, v6, fake.ttl.max(1) as u32)?;
    let mut sent = 0;
    for _ in 0..fake.count.min(MAX_COUNT) {
        // Best effort: a lost decoy must not break the real flow.
        if sock.send(payload).await.is_err() {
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

    #[tokio::test]
    async fn decoys_restore_ttl() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        sock.connect(server.local_addr().unwrap()).await.unwrap();
        let before = sock.ttl().unwrap();
        let fake = UdpFake { enabled: true, count: 3, ttl: 2 };
        assert_ne!(before, 2);
        assert_eq!(send_decoys(&sock, &fake, &decoy_payload(None)).await.unwrap(), 3);
        assert_eq!(sock.ttl().unwrap(), before);
    }
}
